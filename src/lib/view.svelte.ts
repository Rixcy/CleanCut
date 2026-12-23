import { editor } from "./editor.svelte";
import { player } from "./player.svelte";
import { length, placed } from "./timeline";

/** Space before the start of the timeline, wide enough for a trim handle. */
const MARGIN = 20;
/** Enough to see single frames at 60 fps. */
const MOST_ZOOM = 900;
/** Close enough to pick out single frames while dragging. */
const CLOSE_UP = 240;
const SLIDE_MS = 180;

const mix = (from: number, to: number, amount: number) => from + (to - from) * amount;

/** Rounds to whole screen pixels, which keeps edges, pictures and text sharp. */
export const whole = (px: number) => Math.round(px * devicePixelRatio) / devicePixelRatio;

/** Which part of the timeline is on screen, and where a time falls on it. */
class View {
  width = $state(0);
  /** Pixels for each second. */
  scale = $state(40);
  /** Pixels hidden past the left edge. */
  scroll = $state(0);
  /** Keeps the whole timeline in view as it changes, until someone zooms. */
  fitted = $state(true);

  #from = $state.raw({ scale: 40, scroll: 0 });
  #glides = 0;
  /** How far through a slide from the last layout to this one, from 0 to 1. */
  slide = $state(1);

  shown = $derived({
    scale: mix(this.#from.scale, this.scale, this.slide),
    scroll: mix(this.#from.scroll, this.scroll, this.slide),
  });
  fitScale = $derived(
    Math.min(MOST_ZOOM, (this.width - MARGIN * 2) / (editor.program.duration || 30)),
  );
  /** Room for everything, including sound that outlasts the video. */
  contentWidth = $derived.by(() => {
    const sounds = editor.project.audio.flatMap((track) => track.clips);
    const end = Math.max(editor.program.duration, ...sounds.map((clip) => clip.at + length(clip)));
    return end * this.scale + MARGIN * 2;
  });

  x(time: number) {
    return whole(MARGIN + time * this.shown.scale - this.shown.scroll);
  }

  time(x: number) {
    return Math.max(0, (x - MARGIN + this.shown.scroll) / this.shown.scale);
  }

  fit() {
    this.fitted = true;
    this.scale = this.fitScale;
    this.scroll = 0;
  }

  /** Changes the zoom while the time under `x` stays where it is. */
  zoom(scale: number, x: number) {
    const time = this.time(x);
    this.#glides += 1;
    this.slide = 1;
    this.scale = Math.min(MOST_ZOOM, Math.max(this.fitScale / 2, scale));
    this.fitted = false;
    this.scrollTo(MARGIN + time * this.scale - x);
  }

  /** Glides in to pick out single frames, with `time` staying at `x`. Returns how to go back. */
  closeUp(time: number, x: number): (() => void) | undefined {
    if (this.scale >= CLOSE_UP) return;
    const { scale, scroll, fitted } = this;
    this.glide();
    this.scale = CLOSE_UP;
    this.fitted = false;
    this.scrollTo(MARGIN + time * this.scale - x);
    return () => {
      this.glide();
      Object.assign(this, { scale, scroll, fitted });
    };
  }

  /** The zoom as a slider position, from 0 for everything to 1 for single frames. */
  get level() {
    return Math.log(this.scale / this.fitScale) / Math.log(MOST_ZOOM / this.fitScale) || 0;
  }

  set level(level: number) {
    const scale = this.fitScale * (MOST_ZOOM / this.fitScale) ** level;
    this.zoom(scale, Math.min(this.width, Math.max(0, this.x(player.time))));
  }

  scrollTo(scroll: number) {
    this.scroll = Math.min(Math.max(0, scroll), Math.max(0, this.contentWidth - this.width));
  }

  /** Starts gliding from what is on screen to a new layout. */
  glide() {
    this.#from = this.shown;
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;
    this.slide = 0;
    const glide = ++this.#glides;
    const began = performance.now();
    const step = (now: number) => {
      if (glide !== this.#glides) return;
      const passed = Math.min(1, Math.max(0, now - began) / SLIDE_MS);
      this.slide = 1 - (1 - passed) ** 3;
      if (passed < 1) requestAnimationFrame(step);
    };
    requestAnimationFrame(step);
  }

  /** Pulls `time` onto a nearby cut or the playhead. */
  snap(time: number, ignore?: string): number {
    const sounds = editor.project.audio.flatMap((track) => track.clips);
    const spots = [...placed(editor.project), ...sounds.map((clip) => ({ clip, at: clip.at }))];
    const edges = spots
      .filter(({ clip }) => clip.id !== ignore)
      .flatMap(({ clip, at }) => [at, at + length(clip)]);
    const near = [0, player.time, ...edges].filter((t) => Math.abs(t - time) * this.scale < 8);
    return near.sort((a, b) => Math.abs(a - time) - Math.abs(b - time))[0] ?? time;
  }
}

export const view = new View();
