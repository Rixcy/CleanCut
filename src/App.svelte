<script lang="ts">
  import Clapperboard from "@lucide/svelte/icons/clapperboard";
  import Upload from "@lucide/svelte/icons/upload";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWebview } from "@tauri-apps/api/webview";
  import { onMount, untrack } from "svelte";
  import ExportDialog from "./components/ExportDialog.svelte";
  import Library from "./components/Library.svelte";
  import Poster from "./components/Poster.svelte";
  import Preview from "./components/Preview.svelte";
  import Timeline from "./components/Timeline.svelte";
  import * as actions from "./lib/actions";
  import { openedFiles } from "./lib/backend";
  import { carried } from "./lib/drag.svelte";
  import { editor } from "./lib/editor.svelte";
  import { exports } from "./lib/exports.svelte";
  import { player } from "./lib/player.svelte";
  import { autosave } from "./lib/storage.svelte";

  const AUDIO_FILE = /\.(mp3|wav|m4a|aac|flac|ogg|opus|wma)$/i;

  let timeline = $state<Timeline>();
  let library = $state<HTMLElement>();
  let exporter = $state<ExportDialog>();

  autosave();
  $effect(() => {
    const { program } = editor;
    untrack(() => player.load(program));
  });

  onMount(() => {
    const addOpened = async () => actions.addFiles(await openedFiles(), "end");
    const opened = listen("opened", addOpened);
    // Collects the files that came before this was listening.
    void opened.then(addOpened);
    const listeners = [
      opened,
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
          const inLibrary = library!.contains(document.elementFromPoint(carried.x, carried.y));
          const target = inLibrary ? undefined : (timeline!.dropTarget() ?? "end");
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

  const canExport = $derived(editor.project.video.clips.length > 0);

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
    "ctrl+e": () => canExport && exporter?.show(),
  };

  /** Reload, find, print and other things the web view would do as a browser. */
  const BROWSER_SHORTCUT = /^(f3|f5|f7|ctrl\+(shift\+)?[fgjpru])$/;

  /** While the export window is open, the keyboard belongs to it. */
  const exporting = () => document.querySelector("dialog[open]") !== null;

  function onkeydown(event: KeyboardEvent) {
    const keys = [event.ctrlKey && "ctrl", event.shiftKey && "shift", event.key.toLowerCase()];
    const pressed = keys.filter(Boolean).join("+");
    if (BROWSER_SHORTCUT.test(pressed)) event.preventDefault();

    const typing = event.target instanceof HTMLElement && event.target.closest("input, select");
    const shortcut = SHORTCUTS[pressed];
    if (typing || exporting() || !shortcut) return;
    // Also stops Space from pressing whichever button was clicked last.
    event.preventDefault();
    shortcut();
  }
</script>

<svelte:window {onkeydown} oncontextmenu={(event) => event.preventDefault()} />
<svelte:document
  oncopy={(event) => exporting() || actions.copy(event)}
  onpaste={(event) => exporting() || actions.paste(event)}
/>

<main>
  <div class="library" bind:this={library}>
    <Library dropTarget={() => timeline?.dropTarget() ?? null} />
  </div>
  <Preview>
    {#snippet empty()}
      <div class="welcome">
        <Clapperboard size={34} strokeWidth={1.5} />
        <h1>Drop a video to start</h1>
        <p>Drag its edges to trim it, press S to split it, then export.</p>
      </div>
    {/snippet}
    {#snippet corner()}
      <button
        class="button primary export"
        title="Export (Ctrl+E)"
        disabled={!canExport}
        style:--done="{exports.busy ? exports.progress * 100 : 100}%"
        onclick={() => exporter?.show()}
      >
        <Upload size={16} />
        {exports.status}
        {#if exports.busy}{Math.floor(exports.progress * 100)}%{/if}
      </button>
    {/snippet}
  </Preview>
  <div class="timeline"><Timeline bind:this={timeline} /></div>
</main>

<ExportDialog bind:this={exporter} />

{#if carried.media}
  <div class="carried" style:transform="translate({carried.x}px, {carried.y}px)">
    {#if carried.media.video}<Poster media={carried.media} />{/if}
    <span>{carried.media.name}</span>
  </div>
{/if}

{#if editor.notice}
  <div class="notice" role="alert">{editor.notice}</div>
{/if}

<style>
  main {
    display: grid;
    grid-template: minmax(0, 1fr) auto / 264px minmax(0, 1fr);
    gap: 8px;
    height: 100vh;
    padding: 0 8px 8px;
  }
  .library,
  .timeline {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
  }
  .timeline {
    grid-column: 1 / -1;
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

  .export {
    height: 36px;
    padding: 0 16px;
    font-variant-numeric: tabular-nums;
  }

  .carried {
    position: fixed;
    inset: 0 auto auto 0;
    z-index: 10;
    display: grid;
    width: 132px;
    margin: -20px 0 0 -30px;
    overflow: hidden;
    border-radius: 8px;
    background: var(--raised);
    box-shadow:
      0 0 0 2px var(--accent),
      0 12px 32px rgb(0 0 0 / 0.5);
    pointer-events: none;
  }
  .carried span {
    padding: 4px 8px;
    overflow: hidden;
    font-size: 11px;
    text-overflow: ellipsis;
    white-space: nowrap;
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
