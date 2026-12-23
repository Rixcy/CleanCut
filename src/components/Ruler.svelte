<script lang="ts">
  import { editor } from "../lib/editor.svelte";
  import { clock } from "../lib/format";
  import { view } from "../lib/view.svelte";

  const HEIGHT = 28;
  const STEPS = [0.1, 0.2, 0.5, 1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 1800, 3600];

  let canvas = $state<HTMLCanvasElement>();

  $effect(() => {
    if (!canvas) return;
    const context = canvas.getContext("2d")!;
    const style = getComputedStyle(canvas);
    canvas.width = Math.round(view.width * devicePixelRatio);
    canvas.height = HEIGHT * devicePixelRatio;
    context.scale(devicePixelRatio, devicePixelRatio);
    context.font = `11px ${style.fontFamily}`;
    context.textBaseline = "middle";

    const step = STEPS.find((step) => step * view.shown.scale >= 76) ?? STEPS.at(-1)!;
    for (let i = Math.floor(view.time(0) / step); view.x(i * step) < view.width; i++) {
      const x = view.x(i * step);
      const past = i * step > editor.program.duration;
      const tenths = step < 1 ? `.${Math.round((i * step * 10) % 10)}` : "";
      const label = clock(i * step, false) + tenths;
      context.globalAlpha = past ? 0.4 : 1;
      context.fillStyle = style.getPropertyValue("--faint");
      const fits = x + 5 + context.measureText(label).width < view.width;
      if (fits) context.fillText(label, x + 5, 12);
      context.fillStyle = style.getPropertyValue("--line");
      context.fillRect(x, 6, 1, 13);
      for (let part = 1; part < 5; part++) {
        context.fillRect(view.x((i + part / 5) * step), 15, 1, 4);
      }
    }
  });
</script>

<canvas bind:this={canvas} style:height="{HEIGHT}px" aria-hidden="true"></canvas>

<style>
  canvas {
    display: block;
    width: 100%;
    cursor: pointer;
  }
</style>
