/** What the buttons and shortcuts do. */
import { copiedFiles } from "./backend";
import { editor, withMedia } from "./editor.svelte";
import { player } from "./player.svelte";
import * as timeline from "./timeline";
import type { Clip, Media, Project } from "./timeline";

/** A place on the timeline that something can be dropped. */
export type Target =
  { kind: "video"; index: number; at: number } | { kind: "audio"; track: number; at: number };

let copied: Clip | null = null;

/** Adds files to the library, and to the timeline if there is a `target` for them. */
export async function addFiles(paths: string[], target?: Target | "end") {
  add(await editor.read(paths), target);
}

export function add(media: Media[], target?: Target | "end") {
  let project = withMedia(editor.project, media);
  if (target) {
    for (const item of media) {
      const clip = timeline.newClip(item);
      if (target === "end") {
        project = place(project, clip, endFor(project, item));
      } else if (target.kind === "video" && !item.video) {
        // Sound dropped along with videos goes under them.
        project = place(project, clip, { kind: "audio", track: 0, at: target.at });
      } else {
        project = place(project, clip, target);
        if (target.kind === "video") target = { ...target, index: target.index + 1 };
      }
      editor.selected = clip.id;
    }
  }
  editor.edit(project);
}

function place(project: Project, clip: Clip, target: Target): Project {
  return target.kind === "video"
    ? timeline.insertVideo(project, clip, target.index)
    : timeline.insertAudio(project, clip, target.at, target.track);
}

/** Video goes after the last clip and sound goes under the playhead. */
function endFor(project: Project, media: Media): Target {
  return media.video
    ? { kind: "video", index: project.video.clips.length, at: 0 }
    : { kind: "audio", track: 0, at: player.time };
}

/** The selected clip if the playhead is on it, or else the video there. */
export function clipToSplit() {
  const over = ({ clip, at }: { clip: Clip; at: number }) =>
    player.time > at && player.time < at + timeline.length(clip);
  const { selection } = editor;
  if (selection && over(selection)) return selection.clip;
  return timeline.placed(editor.project).find(over)?.clip;
}

export function split() {
  const clip = clipToSplit();
  if (!clip) return;
  const second = crypto.randomUUID();
  editor.edit(timeline.split(editor.project, clip.id, player.time, second));
  if (timeline.find(editor.project, second)) editor.selected = second;
}

export function remove() {
  if (!editor.selection) return;
  editor.edit(timeline.remove(editor.project, editor.selection.clip.id));
  editor.selected = null;
}

export function toggleMute() {
  const clip = editor.selection?.clip;
  if (clip) editor.edit(timeline.change(editor.project, clip.id, { muted: !clip.muted }));
}

export function detach() {
  if (editor.selection?.kind !== "video") return;
  const sound = crypto.randomUUID();
  editor.edit(timeline.detach(editor.project, editor.selection.clip.id, sound));
  editor.selected = sound;
}

/** Starts again with an empty timeline. The library stays. */
export function clear() {
  editor.edit({ ...timeline.EMPTY, media: editor.project.media });
  editor.selected = null;
}

export function copy(event: ClipboardEvent) {
  const clip = editor.selection?.clip;
  if (!clip) return;
  copied = clip;
  // Replaces any files copied earlier, so the newest copy is what gets pasted.
  event.clipboardData?.setData("text/plain", "CleanCut clip");
  event.preventDefault();
}

export async function paste(event: ClipboardEvent) {
  if (event.clipboardData?.types.includes("Files")) {
    await addFiles(await copiedFiles(), "end");
  } else if (copied) {
    const clip = { ...copied, id: crypto.randomUUID() };
    const isSound = "at" in copied;
    const target = isSound
      ? { kind: "audio" as const, track: 0, at: player.time }
      : cutNear(player.time);
    editor.edit(place(editor.project, clip, target));
    editor.selected = clip.id;
  }
}

/** The start, end or cut between video clips that is closest to `time`. */
export function cutNear(time: number): Target {
  const spots = timeline.placed(editor.project);
  const index = spots.filter(({ clip, at }) => at + timeline.length(clip) / 2 < time).length;
  return { kind: "video", index, at: spots[index]?.at ?? editor.program.duration };
}
