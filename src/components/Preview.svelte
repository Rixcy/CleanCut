<script lang="ts">
  import Pause from "@lucide/svelte/icons/pause";
  import Play from "@lucide/svelte/icons/play";
  import StepBack from "@lucide/svelte/icons/step-back";
  import StepForward from "@lucide/svelte/icons/step-forward";
  import type { Snippet } from "svelte";
  import { copies } from "../lib/copies.svelte";
  import { editor } from "../lib/editor.svelte";
  import { clock } from "../lib/format";
  import { player } from "../lib/player.svelte";
  import { mediaFor } from "../lib/timeline";

  let { empty, corner }: { empty: Snippet; corner: Snippet } = $props();

  const first = $derived(editor.project.video.clips[0]);
  const video = $derived(first && mediaFor(editor.project, first).video);
  const shape = $derived(video ? video.width / video.height : 16 / 9);

  function mount(stage: HTMLElement) {
    stage.append(...player.screens.map(({ element }) => element));
  }
</script>

<section class="panel" aria-label="Preview">
  <div class="stage">
    <div
      class="screen"
      style:--shape={shape}
      hidden={!editor.program.duration}
      {@attach mount}
    ></div>
    {#if !editor.program.duration}
      {@render empty()}
    {:else if player.waiting}
      <p>
        {#if editor.missing.has(player.waiting.path)}
          {player.waiting.name} has been moved or deleted
        {:else}
          Getting {player.waiting.name} ready to play,
          {Math.floor((copies.progress.get(player.waiting.path) ?? 0) * 100)}%
        {/if}
      </p>
    {/if}
  </div>
  <div class="controls">
    <time>{clock(player.time)} <span>/ {clock(editor.program.duration)}</span></time>
    <div class="transport">
      <button title="Back one frame (←)" onclick={() => player.step(-1)}>
        <StepBack size={18} />
      </button>
      <button
        class="play"
        title={player.playing ? "Pause (Space)" : "Play (Space)"}
        disabled={!editor.program.duration}
        onclick={() => player.toggle()}
      >
        {#if player.playing}
          <Pause size={18} fill="currentColor" strokeWidth={0} />
        {:else}
          <Play size={18} fill="currentColor" strokeWidth={0} />
        {/if}
      </button>
      <button title="Forward one frame (→)" onclick={() => player.step(1)}>
        <StepForward size={18} />
      </button>
    </div>
    <div class="corner">{@render corner()}</div>
  </div>
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }
  .stage {
    position: relative;
    container-type: size;
    display: grid;
    place-items: center;
    flex: 1;
    min-height: 0;
    margin: 10px 10px 0;
    border-radius: 7px;
    background: #000;
    overflow: hidden;
  }
  .screen {
    position: relative;
    width: min(100cqw, 100cqh * var(--shape));
    aspect-ratio: var(--shape);
  }
  .screen :global(video) {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    background: #000;
    object-fit: contain;
  }

  .stage p {
    position: absolute;
    inset: 0;
    z-index: 2;
    display: grid;
    place-items: center;
    background: #000;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .controls {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    padding: 8px 12px;
  }
  time {
    font-variant-numeric: tabular-nums;
    font-weight: 600;
  }
  time span {
    color: var(--muted);
    font-weight: 400;
  }
  .transport {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .transport button {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 50%;
    color: var(--muted);
  }
  .transport button:hover:not(:disabled) {
    background: var(--raised);
    color: var(--text);
  }
  .transport .play {
    width: 40px;
    height: 40px;
    background: var(--text);
    color: var(--bg);
  }
  .transport .play:hover:not(:disabled) {
    background: #fff;
    color: var(--bg);
  }
  .play:disabled {
    opacity: 0.3;
  }
  .corner {
    justify-self: end;
  }
</style>
