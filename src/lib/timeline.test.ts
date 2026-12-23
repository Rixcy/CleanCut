import { describe, expect, test } from "vitest";
import {
  change,
  detach,
  EMPTY,
  insertAudio,
  insertVideo,
  moveAudio,
  moveVideo,
  muteTrack,
  newClip,
  program,
  remove,
  split,
  trim,
  type Media,
  type Project,
} from "./timeline";

const file = (name: string, duration: number, video = true): Media => ({
  path: name,
  name,
  duration,
  video: video ? { width: 1920, height: 1080, fps: 60, hdr: false } : null,
  audio: true,
  native: true,
});

const clip = (media: Media, id: string) => ({ ...newClip(media), id });

const game = file("game.mp4", 10);
const intro = file("intro.mp4", 4);
const music = file("music.mp3", 60, false);
const boom = file("boom.wav", 1, false);

/** `intro` then `game`, 14 seconds long. */
let project: Project = { ...EMPTY, media: [game, intro, music, boom] };
project = insertVideo(project, clip(game, "game"), 0);
project = insertVideo(project, clip(intro, "intro"), 0);

const layout = (project: Project) =>
  program(project).video.map(({ id, at, start, end }) => [id, at, start, end]);
const sounds = (project: Project) =>
  project.audio.map((track) => track.clips.map(({ id, at, start, end }) => [id, at, start, end]));

test("clips play back to back in the order they were placed", () => {
  expect(layout(project)).toEqual([
    ["intro", 0, 0, 4],
    ["game", 4, 0, 10],
  ]);
  expect(layout(moveVideo(project, "intro", 2))).toEqual([
    ["game", 0, 0, 10],
    ["intro", 10, 0, 4],
  ]);
});

describe("trimming", () => {
  test("closes the gap it leaves", () => {
    const trimmed = trim(trim(project, "intro", "start", 1), "intro", "end", 3);
    expect(layout(trimmed)).toEqual([
      ["intro", 0, 1, 3],
      ["game", 2, 0, 10],
    ]);
  });

  test("lands on a frame and stays inside the file", () => {
    const [, start] = layout(trim(project, "intro", "start", 1.01))[0].slice(1) as number[];
    expect(start).toBeCloseTo(61 / 60, 10);
    expect(layout(trim(project, "game", "end", 99))[1]).toEqual(["game", 4, 0, 10]);
    expect(layout(trim(project, "game", "start", 99))[1][2]).toBeCloseTo(9.9);
  });

  test("stops at the next sound on the track", () => {
    let mixed = insertAudio(project, clip(music, "music"), 2, 0);
    mixed = trim(mixed, "music", "end", 3);
    mixed = insertAudio(mixed, clip(boom, "boom"), 8, 0);
    expect(sounds(trim(mixed, "music", "end", 60))).toEqual([
      [
        ["music", 2, 0, 6],
        ["boom", 8, 0, 1],
      ],
    ]);
    // Its start moves with it, and cannot go back past the start of the file.
    expect(sounds(trim(mixed, "music", "start", 1))[0][0]).toEqual(["music", 3, 1, 3]);
    expect(sounds(trim(mixed, "music", "start", -5))[0][0]).toEqual(["music", 2, 0, 3]);
  });
});

test("splitting keeps every frame and lets each half change alone", () => {
  const halves = split(project, "game", 7, "rest");
  expect(layout(halves)).toEqual([
    ["intro", 0, 0, 4],
    ["game", 4, 0, 3],
    ["rest", 7, 3, 10],
  ]);
  expect(layout(remove(halves, "game"))).toEqual([
    ["intro", 0, 0, 4],
    ["rest", 4, 3, 10],
  ]);
  expect(split(project, "game", 4.01, "rest")).toBe(project);

  const music2 = split(insertAudio(project, clip(music, "music"), 2, 0), "music", 5, "rest");
  expect(sounds(music2)).toEqual([
    [
      ["music", 2, 0, 3],
      ["rest", 5, 3, 60],
    ],
  ]);
});

describe("sound", () => {
  test("moves to a track with room instead of overlapping", () => {
    let mixed = insertAudio(project, clip(music, "music"), 0, 0);
    mixed = insertAudio(mixed, clip(boom, "boom"), 5, 0);
    expect(sounds(mixed)).toEqual([[["music", 0, 0, 60]], [["boom", 5, 0, 1]]]);

    mixed = moveAudio(trim(mixed, "music", "end", 3), "boom", 6, 0);
    expect(sounds(mixed)).toEqual([
      [
        ["music", 0, 0, 3],
        ["boom", 6, 0, 1],
      ],
    ]);
  });

  test("follows the moment of video it was placed under", () => {
    const mixed = insertAudio(project, clip(boom, "boom"), 6, 0);
    expect(sounds(trim(mixed, "intro", "end", 3))).toEqual([[["boom", 5, 0, 1]]]);
    expect(sounds(trim(mixed, "game", "start", 1))).toEqual([[["boom", 5, 0, 1]]]);
    expect(sounds(moveVideo(mixed, "game", 0))).toEqual([[["boom", 2, 0, 1]]]);
  });

  test("placed at the start stays at the start", () => {
    const mixed = insertAudio(project, clip(music, "music"), 0, 0);
    expect(sounds(trim(mixed, "intro", "start", 2))).toEqual([[["music", 0, 0, 60]]]);
  });

  test("taken from a clip stays in sync with it", () => {
    const apart = detach(project, "intro", "voice");
    expect(program(apart).video[0].gain).toBe(0);
    expect(sounds(apart)).toEqual([[["voice", 0, 0, 4]]]);
    expect(sounds(trim(apart, "intro", "start", 1))).toEqual([[["voice", 0, 1, 4]]]);
    // Later in the timeline there is room for it to start before the picture does.
    const later = moveVideo(apart, "intro", 2);
    expect(sounds(trim(later, "intro", "start", 1))).toEqual([[["voice", 9, 0, 4]]]);
  });
});

test("the program applies volume and mutes, and ends with the picture", () => {
  let mixed = insertAudio(project, clip(music, "music"), 10, 0);
  mixed = change(mixed, "intro", { volume: 0.5 });
  mixed = change(mixed, "game", { muted: true });
  expect(program(mixed)).toEqual({
    duration: 14,
    video: [
      { id: "intro", path: "intro.mp4", at: 0, start: 0, end: 4, gain: 0.5 },
      { id: "game", path: "game.mp4", at: 4, start: 0, end: 10, gain: 0 },
    ],
    audio: [{ id: "music", path: "music.mp3", at: 10, start: 0, end: 4, gain: 1 }],
  });
  expect(program(muteTrack(mixed, 0)).audio).toEqual([]);
  expect(program(muteTrack(mixed, "video")).video.map(({ gain }) => gain)).toEqual([0, 0]);
});
