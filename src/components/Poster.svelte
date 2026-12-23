<script lang="ts">
  import { filmstrip } from "../lib/pictures.svelte";
  import type { Media } from "../lib/timeline";

  let { media }: { media: Media } = $props();

  let canvas = $state<HTMLCanvasElement>();
  const frames = $derived(filmstrip(media));

  $effect(() => {
    // The very first frame is often black.
    const frame = frames.at(media.duration * 0.1);
    if (!canvas || !frame) return;
    canvas.width = frame.width;
    canvas.height = frame.height;
    canvas.getContext("2d")!.drawImage(frame, 0, 0);
  });
</script>

<canvas bind:this={canvas}></canvas>

<style>
  canvas {
    display: block;
    width: 100%;
    height: 100%;
    min-height: 0;
    object-fit: contain;
  }
</style>
