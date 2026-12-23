<script lang="ts">
  import Clapperboard from "@lucide/svelte/icons/clapperboard";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount, untrack } from "svelte";
  import Preview from "./components/Preview.svelte";
  import Timeline from "./components/Timeline.svelte";
  import * as actions from "./lib/actions";
  import { openedFiles } from "./lib/backend";
  import { carried } from "./lib/drag.svelte";
  import { editor } from "./lib/editor.svelte";
  import { player } from "./lib/player.svelte";

  const AUDIO_FILE = /\.(mp3|wav|m4a|aac|flac|ogg|opus|wma)$/i;

  let timeline = $state<Timeline>();

  $effect(() => {
    const { program } = editor;
    untrack(() => player.load(program));
  });

  onMount(() => {
    void openedFiles().then((paths) => actions.addFiles(paths, "end"));
    const listeners = [
      listen<string[]>("opened", ({ payload }) => actions.addFiles(payload, "end")),
      getCurrentWebview().onDragDropEvent(({ payload }) => {
        if (payload.type === "leave") {
          carried.kind = null;
          return;
        }
        if (payload.type === "enter") {
          carried.kind = payload.paths.every((path) => AUDIO_FILE.test(path)) ? "audio" : "video";
        }
        carried.x = payload.position.x / devicePixelRatio;
        carried.y = payload.position.y / devicePixelRatio;
        if (payload.type === "drop") {
          const target = timeline!.dropTarget() ?? "end";
          carried.kind = null;
          void actions.addFiles(payload.paths, target);
        }
      }),
    ];
    return () => listeners.forEach((stop) => void stop.then((stop) => stop()));
  });

  $effect(() => {
    if (!editor.notice) return;
    const timer = setTimeout(() => (editor.notice = null), 6000);
    return () => clearTimeout(timer);
  });

  const SHORTCUTS: Record<string, () => void> = {
    " ": () => player.toggle(),
    s: actions.split,
    m: actions.toggleMute,
    delete: actions.remove,
    backspace: actions.remove,
    escape: () => (editor.selected = null),
    arrowleft: () => player.step(-1),
    arrowright: () => player.step(1),
    "shift+arrowleft": () => player.seek(player.time - 1),
    "shift+arrowright": () => player.seek(player.time + 1),
    home: () => player.seek(0),
    end: () => player.seek(editor.program.duration),
    "ctrl+z": () => editor.undo(),
    "ctrl+y": () => editor.redo(),
    "ctrl+shift+z": () => editor.redo(),
  };

  /** Reload, find, print and other things the web view would do as a browser. */
  const BROWSER_SHORTCUT = /^(f3|f5|f7|ctrl\+(shift\+)?[fgjpru])$/;

  function onkeydown(event: KeyboardEvent) {
    const keys = [event.ctrlKey && "ctrl", event.shiftKey && "shift", event.key.toLowerCase()];
    const pressed = keys.filter(Boolean).join("+");
    if (BROWSER_SHORTCUT.test(pressed)) event.preventDefault();

    const typing =
      event.target instanceof HTMLElement && event.target.closest("input, select, dialog");
    const shortcut = SHORTCUTS[pressed];
    if (typing || !shortcut) return;
    // Also stops Space from pressing whichever button was clicked last.
    event.preventDefault();
    shortcut();
  }
</script>

<svelte:window {onkeydown} oncontextmenu={(event) => event.preventDefault()} />
<svelte:document oncopy={actions.copy} onpaste={actions.paste} />

<main>
  <Preview>
    {#snippet empty()}
      <div class="welcome">
        <Clapperboard size={34} strokeWidth={1.5} />
        <h1>Drop a video to start</h1>
      </div>
    {/snippet}
  </Preview>
  <div class="timeline"><Timeline bind:this={timeline} /></div>
</main>

{#if editor.notice}
  <div class="notice" role="alert">{editor.notice}</div>
{/if}

<style>
  main {
    display: grid;
    grid-template: minmax(0, 1fr) auto / minmax(0, 1fr);
    gap: 8px;
    height: 100vh;
    padding: 0 8px 8px;
  }
  .timeline {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
  }

  .welcome {
    display: grid;
    justify-items: center;
    gap: 6px;
    color: var(--muted);
    text-align: center;
  }
  h1 {
    margin-top: 8px;
    color: var(--text);
    font-size: 20px;
    font-weight: 600;
  }

  .notice {
    position: fixed;
    bottom: 24px;
    left: 50%;
    z-index: 20;
    max-width: 560px;
    padding: 10px 16px;
    translate: -50%;
    border-radius: 9px;
    background: var(--text);
    color: var(--bg);
    box-shadow: 0 8px 32px rgb(0 0 0 / 0.5);
  }
</style>
