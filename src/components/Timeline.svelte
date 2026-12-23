<script lang="ts">
  import Film from "@lucide/svelte/icons/film";
  import AudioLines from "@lucide/svelte/icons/audio-lines";
  import VolumeX from "@lucide/svelte/icons/volume-x";
  import { untrack } from "svelte";
  import { cutNear, type Target } from "../lib/actions";
  import { carried, follow } from "../lib/drag.svelte";
  import { editor } from "../lib/editor.svelte";
  import { clock } from "../lib/format";
  import { player } from "../lib/player.svelte";
  import * as timeline from "../lib/timeline";
  import type { Clip, Edge } from "../lib/timeline";
  import { view } from "../lib/view.svelte";
  import ClipView from "./ClipView.svelte";
  import Ruler from "./Ruler.svelte";
  import Toolbar from "./Toolbar.svelte";

  const VIDEO_HEIGHT = 78;
  const AUDIO_HEIGHT = 44;
  const GAP = 6;
  /** Holding an edge still for this many milliseconds zooms in on it. */
  const HOLD = 500;

  /** The part of a file that is on the timeline, and the time it starts at. */
  interface Place {
    at: number;
    start: number;
    end: number;
  }

  let surface = $state<HTMLElement>();
  let lanes = $state<HTMLElement>();
  /** The clip being trimmed, before the edit is made. */
  let trimming = $state<{ id: string; edge: Edge; to: number } | null>(null);
  /** The clip being dragged, and how far. */
  let lifted = $state<{ id: string; dx: number } | null>(null);
  let target = $state<Target | null>(null);

  const project = $derived(editor.project);
  const spots = $derived([
    ...timeline.placed(project).map((spot) => ({ ...spot, kind: "video" as const })),
    ...project.audio.flatMap((track) =>
      track.clips.map((clip) => ({ clip, at: clip.at, kind: "audio" as const })),
    ),
  ]);
  const tracks = $derived(
    Math.max(1, project.audio.length, target?.kind === "audio" ? target.track + 1 : 0),
  );

  /** Where each clip belongs. */
  const places = $derived(
    new Map(
      spots.map(({ clip, at }): [string, Place] => {
        const { start, end } = clip;
        if (trimming?.id !== clip.id) return [clip.id, { at, start, end }];
        const { edge, to } = trimming;
        if (edge === "end") return [clip.id, { at, start, end: to }];
        return [clip.id, { at: at + to - start, start: to, end }];
      }),
    ),
  );

  let before = $state.raw(new Map<string, Place>());
  let last = new Map<string, Place>();

  /** Where a clip is right now, which is part of the way there during a slide. */
  function shown(id: string): Place {
    const to = places.get(id)!;
    const from = before.get(id);
    if (view.slide === 1 || !from) return to;
    const mix = (a: number, b: number) => a + (b - a) * view.slide;
    return {
      at: mix(from.at, to.at),
      start: mix(from.start, to.start),
      end: mix(from.end, to.end),
    };
  }

  $effect(() => {
    last = new Map(spots.map(({ clip }) => [clip.id, shown(clip.id)]));
  });

  // Once clips have arrived, the next slide may only be a change of zoom.
  $effect(() => {
    if (view.slide === 1) before = new Map();
  });

  // After an edit, clips slide to their new places instead of jumping.
  $effect.pre(() => {
    void editor.project;
    untrack(() => {
      before = last;
      view.glide();
      if (view.fitted) view.fit();
      else view.scrollTo(view.scroll);
    });
  });

  $effect(() => {
    if (view.fitted) view.scale = view.fitScale;
  });

  // Keeps the playhead on screen when it moves. Scrolling away from it is fine.
  $effect(() => {
    const { time } = player;
    untrack(() => {
      const x = view.x(time);
      if (x < 0 || x > view.width) view.scrollTo(view.scroll + x - 60);
    });
  });

  function scrub(press: PointerEvent) {
    const resume = player.playing;
    player.pause();
    seekTo(press);
    follow(press, { move: seekTo, end: () => resume && player.play() }, 0);
  }

  /** Moves the playhead to the pointer, on a whole frame so that a split there is exact. */
  function seekTo(event: PointerEvent) {
    const { left } = surface!.getBoundingClientRect();
    const time = view.time(Math.min(view.width, Math.max(0, event.clientX - left)));
    const spot = timeline.placed(project).findLast(({ at }) => at <= time);
    if (!spot) return player.seek(time);
    const inFile = spot.clip.start + time - spot.at;
    const frame = timeline.toFrame(timeline.mediaFor(project, spot.clip), inFile);
    player.seek(time + frame - inFile);
  }

  function pressClip(press: PointerEvent, clip: Clip) {
    if (press.button !== 0) return;
    press.stopPropagation();
    editor.selected = clip.id;
    const found = timeline.find(project, clip.id)!;
    /** How far into the clip it is held, in seconds. */
    const grabbed = view.time(press.clientX - surface!.getBoundingClientRect().left) - found.at;

    follow(press, {
      move: (event, dx) => {
        lifted = { id: clip.id, dx };
        target = targetAt(event.clientX, event.clientY, found.kind, clip, grabbed);
      },
      drop: () => {
        if (target?.kind === "video") {
          editor.edit(timeline.moveVideo(project, clip.id, target.index));
        } else if (target) {
          editor.edit(timeline.moveAudio(project, clip.id, target.at, target.track));
        }
      },
      click: seekTo,
      end: () => (lifted = target = null),
    });
  }

  function pressEdge(press: PointerEvent, clip: Clip, edge: Edge) {
    if (press.button !== 0) return;
    press.stopPropagation();
    editor.selected = clip.id;
    const { at, kind } = timeline.find(project, clip.id)!;
    const media = timeline.mediaFor(project, clip);
    const limits = timeline.trimLimits(project, clip.id, edge);
    /** A pointer position and the time it stands for. */
    let grip = { x: press.clientX, time: at + clip[edge] - clip.start };
    let hold: ReturnType<typeof setTimeout>;
    let zoomOut: (() => void) | undefined;

    follow(
      press,
      {
        move: ({ clientX }) => {
          const time = view.snap(grip.time + (clientX - grip.x) / view.scale, clip.id);
          const to = timeline.toFrame(media, clip.start + time - at);
          trimming = { id: clip.id, edge, to: Math.min(limits[1], Math.max(limits[0], to)) };
          // Shows the first or last frame that would be kept.
          if (kind === "video") {
            player.peek(media, edge === "start" ? trimming.to : trimming.to - 1 / media.video!.fps);
          }
          clearTimeout(hold);
          hold = setTimeout(() => {
            grip = { x: clientX, time: at + trimming!.to - clip.start };
            zoomOut ??= view.closeUp(grip.time, clientX - surface!.getBoundingClientRect().left);
          }, HOLD);
        },
        drop: () => {
          const { to } = trimming!;
          editor.edit(timeline.trim(project, clip.id, edge, to));
          const { at, clip: trimmed } = timeline.find(editor.project, clip.id)!;
          if (kind === "video") {
            player.time =
              edge === "start" ? at : at + timeline.length(trimmed) - 1 / media.video!.fps;
          }
        },
        end: () => {
          clearTimeout(hold);
          zoomOut?.();
          trimming = null;
          player.seek(player.time);
        },
      },
      1,
    );
  }

  /** Where something held at these window coordinates would land. */
  function targetAt(
    clientX: number,
    clientY: number,
    kind: "video" | "audio",
    clip?: Clip,
    grabbed = 0,
  ): Target | null {
    const bounds = surface!.getBoundingClientRect();
    if (clientY < bounds.top - 40 || clientX < bounds.left - 60) return null;
    const x = clientX - bounds.left;
    if (kind === "video") return cutNear(view.time(x));

    const start = view.time(x) - grabbed;
    const span = clip ? timeline.length(clip) : 0;
    // Either end of the clip can snap into place.
    const bySide = [view.snap(start, clip?.id), view.snap(start + span, clip?.id) - span];
    const at = bySide.find((time) => time !== start) ?? start;
    const y = clientY - lanes!.getBoundingClientRect().top - VIDEO_HEIGHT - GAP;
    const track = Math.floor(y / (AUDIO_HEIGHT + GAP));
    return { kind, at: Math.max(0, at), track: Math.min(project.audio.length, Math.max(0, track)) };
  }

  // Library items and files from Explorer land wherever they are held.
  $effect(() => {
    if (!carried.kind) return;
    const { x, y, kind } = carried;
    target = targetAt(x, y, kind);
    return () => (target = null);
  });

  /** Called when something is let go. Returns where it was held, if that was on the timeline. */
  export function dropTarget(): Target | null {
    return target;
  }

  function wheel(event: WheelEvent) {
    // With more tracks than fit, the wheel moves between them and Shift makes it go sideways.
    const { scrollHeight, clientHeight } = surface!.parentElement!;
    if (scrollHeight > clientHeight && !event.ctrlKey && !event.deltaX) return;
    event.preventDefault();
    const x = event.clientX - surface!.getBoundingClientRect().left;
    if (event.ctrlKey) view.zoom(view.scale * Math.exp(-event.deltaY * 0.0022), x);
    else view.scrollTo(view.scroll + event.deltaX + event.deltaY);
  }

  let scrollbar = $state<HTMLElement>();
  $effect(() => {
    if (scrollbar) scrollbar.scrollLeft = view.scroll;
  });

  const isAudible = (clip: Clip, muted: boolean) => !muted && !clip.muted && clip.volume > 0;
</script>

<section class="panel" aria-label="Timeline">
  <Toolbar />
  <div class="tracks">
    <div class="heads">
      <button
        class={["head", project.video.muted && "muted"]}
        style:height="{VIDEO_HEIGHT}px"
        aria-pressed={project.video.muted}
        title={project.video.muted ? "Unmute video track" : "Mute video track"}
        onclick={() => editor.edit(timeline.muteTrack(project, "video"))}
      >
        {#if project.video.muted}<VolumeX size={16} />{:else}<Film size={16} />{/if}
      </button>
      {#each { length: tracks }, index (index)}
        {const muted = $derived(project.audio[index]?.muted ?? false)}
        <button
          class={["head", { muted }]}
          style:height="{AUDIO_HEIGHT}px"
          aria-pressed={muted}
          title={muted ? "Unmute audio track" : "Mute audio track"}
          disabled={!project.audio[index]}
          onclick={() => editor.edit(timeline.muteTrack(project, index))}
        >
          {#if muted}<VolumeX size={16} />{:else}<AudioLines size={16} />{/if}
        </button>
      {/each}
    </div>

    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="surface"
      bind:this={surface}
      bind:clientWidth={view.width}
      onwheel={wheel}
      onpointerdown={(event) => {
        if (event.button !== 0) return;
        editor.selected = null;
        scrub(event);
      }}
    >
      <Ruler />
      <div class="lanes" bind:this={lanes} style:gap="{GAP}px">
        <div
          class={["lane", !project.video.clips.length && "empty"]}
          style:height="{VIDEO_HEIGHT}px"
        >
          {#if !project.video.clips.length}<span>Drop a video here</span>{/if}
        </div>
        {#each { length: tracks }, index (index)}
          <div class={["lane", !project.audio[index] && "empty"]} style:height="{AUDIO_HEIGHT}px">
            {#if !project.audio[index]}<span>Drop music or other sound here</span>{/if}
          </div>
        {/each}

        {#each timeline.placed(project) as { clip } (clip.id)}
          {const held = $derived(lifted?.id === clip.id ? lifted : null)}
          {const { at, start, end } = $derived(shown(clip.id))}
          <div class="row">
            <ClipView
              {clip}
              kind="video"
              at={at + (held?.dx ?? 0) / view.scale}
              {start}
              {end}
              height={VIDEO_HEIGHT}
              sound={isAudible(clip, project.video.muted)}
              lifted={!!held}
              onpress={(event) => pressClip(event, clip)}
              ontrim={(event, edge) => pressEdge(event, clip, edge)}
            />
          </div>
        {/each}
        {#each project.audio as track, index (index)}
          {#each track.clips as clip (clip.id)}
            {const held = $derived(
              lifted?.id === clip.id && target?.kind === "audio" ? target : null,
            )}
            {const { at, start, end } = $derived(shown(clip.id))}
            {const row = $derived(held ? held.track : index)}
            <div class="row" style:top="{VIDEO_HEIGHT + GAP + row * (AUDIO_HEIGHT + GAP)}px">
              <ClipView
                {clip}
                kind="audio"
                at={held?.at ?? at}
                {start}
                {end}
                height={AUDIO_HEIGHT}
                sound={isAudible(clip, track.muted)}
                lifted={!!held}
                onpress={(event) => pressClip(event, clip)}
                ontrim={(event, edge) => pressEdge(event, clip, edge)}
              />
            </div>
          {/each}
        {/each}

        {#if trimming}
          {const { at, start, end } = $derived(shown(trimming.id))}
          <output
            class="length"
            style:transform="translateX({view.x(
              trimming.edge === 'start' ? at : at + end - start,
            )}px)"
          >
            {clock(end - start)}
          </output>
        {/if}
        {#if target && !(target.kind === "audio" && lifted)}
          <div
            class="marker"
            style:transform="translateX({view.x(target.at)}px)"
            style:top="{target.kind === 'video'
              ? 0
              : VIDEO_HEIGHT + GAP + target.track * (AUDIO_HEIGHT + GAP)}px"
            style:height="{target.kind === 'video' ? VIDEO_HEIGHT : AUDIO_HEIGHT}px"
          ></div>
        {/if}
      </div>
      {#if editor.program.duration}
        <div class="playhead" style:transform="translateX({view.x(player.time)}px)"></div>
      {/if}
    </div>
  </div>
  <div
    class="scrollbar"
    bind:this={scrollbar}
    onscroll={() => view.scrollTo(scrollbar!.scrollLeft)}
  >
    <div style:width="{view.contentWidth}px"></div>
  </div>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    min-height: 0;
    max-height: 52vh;
  }

  .tracks {
    display: flex;
    align-items: start;
    overflow: hidden auto;
    scrollbar-width: none;
  }

  .heads {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 28px 0 0 10px;
  }
  .head {
    display: grid;
    place-items: center;
    width: 34px;
    flex: none;
    border-radius: 7px;
    color: var(--muted);
  }
  .head:hover:not(:disabled) {
    background: var(--raised);
    color: var(--text);
  }
  .head.muted {
    color: var(--danger);
  }

  .surface {
    position: relative;
    flex: 1;
    min-width: 0;
    overflow: hidden;
    touch-action: none;
  }

  .lanes {
    position: relative;
    display: flex;
    flex-direction: column;
  }
  .lane {
    margin: 0 12px 0 6px;
    border-radius: 7px;
    background: rgb(255 255 255 / 0.025);
  }
  .lane.empty {
    display: grid;
    place-items: center;
    border: 1px dashed var(--line);
    background: none;
    color: var(--faint);
    font-size: 12px;
  }
  .row {
    position: absolute;
    top: 0;
    left: 0;
  }

  .marker {
    position: absolute;
    left: -1.5px;
    z-index: 4;
    width: 3px;
    border-radius: 2px;
    background: var(--accent);
    box-shadow: 0 0 12px var(--accent);
  }

  .length {
    position: absolute;
    top: 50%;
    left: 0;
    z-index: 5;
    padding: 2px 8px;
    margin: -11px 0 0 20px;
    border-radius: 6px;
    background: var(--accent);
    color: var(--on-accent);
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    pointer-events: none;
  }

  .playhead {
    position: absolute;
    inset: 6px auto 0 -1px;
    z-index: 3;
    width: 2px;
    border-radius: 1px;
    background: #fff;
    box-shadow: 0 0 0 1px rgb(0 0 0 / 0.35);
    pointer-events: none;
  }
  .playhead::before {
    content: "";
    position: absolute;
    top: 0;
    left: -5px;
    width: 12px;
    height: 12px;
    border-radius: 3px 3px 6px 6px;
    background: #fff;
  }

  /* Always takes up its space, so nothing shifts when there is suddenly more to scroll. */
  .scrollbar {
    height: 12px;
    margin-left: 44px;
    overflow: auto hidden;
  }
  .scrollbar div {
    height: 1px;
  }
</style>
