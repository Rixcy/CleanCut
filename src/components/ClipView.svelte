<script lang="ts">
  import AudioLines from "@lucide/svelte/icons/audio-lines";
  import Unlink from "@lucide/svelte/icons/unlink";
  import VolumeX from "@lucide/svelte/icons/volume-x";
  import { editor } from "../lib/editor.svelte";
  import { filmstrip, PEAKS_PER_SECOND, waveform } from "../lib/pictures.svelte";
  import { mediaFor, type Clip, type Edge } from "../lib/timeline";
  import { view, whole } from "../lib/view.svelte";

  interface Props {
    clip: Clip;
    kind: "video" | "audio";
    /** Where to draw the clip and which part of the file to show. Trimming moves these first. */
    at: number;
    start: number;
    end: number;
    height: number;
    /** Whether the clip's own sound can be heard. */
    sound: boolean;
    lifted: boolean;
    onpress: (event: PointerEvent) => void;
    ontrim: (event: PointerEvent, edge: Edge) => void;
  }

  let { clip, kind, at, start, end, height, sound, lifted, onpress, ontrim }: Props = $props();

  const WAVEFORM_SHARE = 0.36;
  const BAR = 3;

  const media = $derived(mediaFor(editor.project, clip));
  const missing = $derived(editor.missing.has(clip.path));
  const selected = $derived(editor.selected === clip.id);
  const hasSound = $derived(
    kind === "audio" || (media.audio && !("detached" in clip && clip.detached)),
  );
  const scale = $derived(view.shown.scale);
  const x = $derived(view.x(at));
  const width = $derived(view.x(at + end - start) - x);
  /** Where the file would begin, in pixels from the left edge of the clip. */
  const origin = $derived(view.x(at - start) - x);
  /** The part of the clip on screen, in pixels from its left edge. */
  const from = $derived(Math.max(0, -x));
  const to = $derived(Math.min(width, view.width - x));
  const room = $derived(to - from);

  let canvas = $state<HTMLCanvasElement>();
  const frames = $derived(filmstrip(media));

  $effect(() => {
    if (!canvas || room <= 0) return;
    const context = canvas.getContext("2d")!;
    const ratio = devicePixelRatio;
    canvas.width = Math.round(room * ratio);
    canvas.height = Math.round(height * ratio);
    context.setTransform(ratio, 0, 0, ratio, -from * ratio, 0);

    const waves = hasSound ? (kind === "video" ? Math.round(height * WAVEFORM_SHARE) : height) : 0;
    if (kind === "video") drawFrames(context, height - waves);
    if (waves) drawWaves(context, height - waves, waves);
  });

  function drawFrames(context: CanvasRenderingContext2D, height: number) {
    const tile = whole(height * (media.video!.width / media.video!.height));
    // Whole powers of two, so zooming reuses frames that are already loaded.
    let step = 2 ** Math.floor(Math.log2(tile / scale));
    // Only frames inside the clip, so a cut between two scenes never shows the wrong one.
    while (Math.ceil(start / step) * step >= end) step /= 2;
    const first = Math.ceil(start / step) * step;
    const last = (Math.ceil(end / step) - 1) * step;
    // Tiles are fixed to the file, so trimming uncovers them instead of sliding them along.
    for (let i = Math.floor((from - origin) / tile); i * tile + origin < to; i++) {
      const time = Math.floor(((i + 0.5) * tile) / scale / step) * step;
      const frame = frames.at(Math.min(last, Math.max(first, time)));
      if (frame) context.drawImage(frame, i * tile + origin, 0, tile, height);
    }
  }

  function drawWaves(context: CanvasRenderingContext2D, top: number, height: number) {
    const style = getComputedStyle(canvas!);
    context.fillStyle = style.getPropertyValue(kind === "video" ? "--video-dark" : "--audio-dark");
    context.fillRect(from, top, room, height);
    const peaks = waveform(media);
    if (!peaks) return;

    context.fillStyle = sound ? style.color : style.getPropertyValue("--faint");
    const volume = sound ? Math.max(0.15, clip.volume) : 1;
    const middle = top + height / 2;
    const bar = whole(BAR);
    const each = (bar / scale) * PEAKS_PER_SECOND;
    for (let i = Math.floor((from - origin) / bar); i * bar + origin < to; i++) {
      let peak = 0;
      const end = Math.max(Math.floor(i * each) + 1, (i + 1) * each);
      for (let p = Math.max(0, Math.floor(i * each)); p < end; p++) peak = Math.max(peak, peaks[p]);
      // Quiet sounds matter when cutting, so they are drawn taller than they are.
      const loud = Math.min(1, Math.sqrt(peak / 255) * volume);
      const tall = Math.max(1.5, loud * (height - 8));
      context.fillRect(i * bar + origin, middle - tall / 2, whole(BAR - 1), tall);
    }
  }
</script>

<div
  class={["clip", kind, { selected, lifted }]}
  style:width="{width}px"
  style:height="{height}px"
  style:transform="translateX({x}px)"
>
  <button
    class="body"
    aria-label="{media.name}, {kind} clip"
    aria-pressed={selected}
    onpointerdown={onpress}
    onfocus={() => (editor.selected = clip.id)}
  >
    <canvas
      bind:this={canvas}
      style:left="{from}px"
      style:width="{room}px"
      style:height="{height}px"
    ></canvas>
    {#if room > 40 && (missing || kind === "audio" || (hasSound && !sound))}
      <span class="label" style:left="{from + 8}px" style:max-width="{room - 16}px">
        {#if missing}<Unlink size={12} />{:else if sound}<AudioLines size={12} />{:else}<VolumeX
            size={12}
          />{/if}
        {#if room > 64 && (missing || kind === "audio")}<span>{media.name}</span>{/if}
      </span>
    {/if}
  </button>
  {#each ["start", "end"] as const as edge (edge)}
    <div class="handle {edge}" role="presentation" onpointerdown={(event) => ontrim(event, edge)}>
      <svg viewBox="0 0 6 14" aria-hidden="true">
        <path d={edge === "start" ? "M4.5 2 1.5 7l3 5" : "M1.5 2l3 5-3 5"} />
      </svg>
    </div>
  {/each}
</div>

<style>
  .clip {
    position: absolute;
    top: 0;
    left: 0;
    border-radius: 7px;
    will-change: transform;
  }
  .clip.selected {
    z-index: 2;
  }
  .clip.lifted {
    z-index: 3;
    opacity: 0.8;
    filter: drop-shadow(0 8px 16px rgb(0 0 0 / 0.5));
    pointer-events: none;
  }

  .body {
    position: absolute;
    inset: 0;
    overflow: hidden;
    border-radius: inherit;
    background: var(--raised);
    /* Focus selects the clip, and its handles show that. */
    outline: none;
    cursor: grab;
  }
  .audio .body {
    background: var(--audio-dark);
  }
  .body::after {
    content: "";
    position: absolute;
    inset: 0;
    border-radius: inherit;
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.1);
  }
  .body:hover::after {
    box-shadow: inset 0 0 0 1px rgb(255 255 255 / 0.35);
  }
  .selected .body {
    border-radius: 0;
  }
  .selected .body::after {
    box-shadow:
      inset 0 2.5px var(--accent),
      inset 0 -2.5px var(--accent);
  }

  canvas {
    position: absolute;
    top: 0;
    color: rgb(255 255 255 / 0.62);
  }
  .audio canvas {
    color: var(--audio);
  }

  .label {
    position: absolute;
    top: 6px;
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 1px 6px;
    border-radius: 5px;
    background: rgb(0 0 0 / 0.55);
    color: #fff;
    font-size: 11px;
    line-height: 16px;
    white-space: nowrap;
    pointer-events: none;
  }
  .label span {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .label :global(svg) {
    flex: none;
  }

  .handle {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 10px;
    display: grid;
    place-items: center;
    cursor: ew-resize;
  }
  .handle svg {
    display: none;
    width: 6px;
    height: 14px;
    fill: none;
    stroke: var(--on-accent);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }
  .start {
    left: 0;
  }
  .end {
    right: 0;
  }

  /* The selected clip wears its handles outside, so they mark the cut without covering it. */
  .selected .handle {
    width: 14px;
    background: var(--accent);
  }
  .selected .handle svg {
    display: block;
  }
  .selected .start {
    left: -14px;
    border-radius: 7px 0 0 7px;
  }
  .selected .end {
    right: -14px;
    border-radius: 0 7px 7px 0;
  }
</style>
