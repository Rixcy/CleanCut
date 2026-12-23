<script lang="ts">
  import Music from "@lucide/svelte/icons/music";
  import Plus from "@lucide/svelte/icons/plus";
  import Unlink from "@lucide/svelte/icons/unlink";
  import X from "@lucide/svelte/icons/x";
  import { open } from "@tauri-apps/plugin-dialog";
  import * as actions from "../lib/actions";
  import type { Target } from "../lib/actions";
  import { copies } from "../lib/copies.svelte";
  import { carried, follow } from "../lib/drag.svelte";
  import { editor } from "../lib/editor.svelte";
  import { clock } from "../lib/format";
  import { removeMedia, type Media } from "../lib/timeline";
  import Poster from "./Poster.svelte";

  let { dropTarget }: { dropTarget: () => Target | null } = $props();

  const EXTENSIONS =
    "mp4 mov mkv webm avi wmv flv m4v ts mts m2ts mpg mpeg 3gp mp3 wav m4a aac flac ogg opus wma";

  async function choose() {
    const paths = await open({
      multiple: true,
      filters: [{ name: "Video and audio", extensions: EXTENSIONS.split(" ") }],
    });
    if (paths) await actions.addFiles(paths);
  }

  function lift(press: PointerEvent, media: Media) {
    follow(press, {
      move: ({ clientX, clientY }) => {
        carried.media = media;
        carried.kind = media.video ? "video" : "audio";
        carried.x = clientX;
        carried.y = clientY;
      },
      drop: () => {
        const target = dropTarget();
        if (target) actions.add([media], target);
      },
      end: () => (carried.media = carried.kind = null),
    });
  }
</script>

<section class="panel" aria-label="Library">
  <header>
    <h2>Library</h2>
    <button class="button" onclick={choose}><Plus size={16} /> Import</button>
  </header>
  {#if editor.project.media.length}
    <ul>
      {#each editor.project.media as media (media.path)}
        {const missing = $derived(editor.missing.has(media.path))}
        {const progress = $derived(copies.progress.get(media.path))}
        <li class={{ missing }} title={media.path}>
          <button
            class="card"
            aria-label="Add {media.name} to the timeline"
            disabled={missing}
            onpointerdown={(event) => lift(event, media)}
            ondblclick={() => actions.add([media], "end")}
            onkeydown={(event) => event.key === "Enter" && actions.add([media], "end")}
          >
            <span class={["picture", !media.video && "sound"]}>
              {#if missing}
                <Unlink size={20} />
              {:else if media.video}
                <Poster {media} />
              {:else}
                <Music size={22} />
              {/if}
              {#if progress !== undefined}
                <span class="progress" style:--done="{progress * 100}%">Preparing</span>
              {:else}
                <span class="duration">{missing ? "Missing" : clock(media.duration, false)}</span>
              {/if}
            </span>
            <span class="name">{media.name}</span>
          </button>
          <button
            class="remove"
            title="Remove from library"
            onclick={() => editor.edit(removeMedia(editor.project, media.path))}
          >
            <X size={14} />
          </button>
          {#if !missing}
            <button class="add" title="Add to timeline" onclick={() => actions.add([media], "end")}>
              <Plus size={15} />
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  {:else}
    <p>Drop videos and sounds here to keep them handy, then drag them onto the timeline.</p>
  {/if}
</section>

<style>
  section {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 10px 8px 14px;
  }
  h2 {
    font-size: 13px;
    font-weight: 600;
  }
  p {
    margin: auto 24px;
    padding-bottom: 40px;
    color: var(--muted);
    text-align: center;
    text-wrap: balance;
  }

  ul {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
    align-content: start;
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 2px 10px 12px;
    overflow: hidden auto;
    list-style: none;
  }
  li {
    position: relative;
    min-width: 0;
  }
  .card {
    display: grid;
    gap: 5px;
    width: 100%;
    text-align: left;
    cursor: grab;
  }
  .picture {
    position: relative;
    display: grid;
    place-items: center;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: 7px;
    background: #000;
    color: var(--faint);
  }
  .picture.sound {
    background: var(--audio-dark);
    color: var(--audio);
  }
  .card:hover .picture {
    box-shadow: 0 0 0 2px rgb(255 255 255 / 0.3);
  }
  .card:focus-visible .picture {
    box-shadow: 0 0 0 2px var(--accent);
  }
  .duration,
  .progress {
    position: absolute;
    right: 5px;
    bottom: 5px;
    padding: 0 5px;
    border-radius: 4px;
    background: rgb(0 0 0 / 0.7);
    color: #fff;
    font-size: 11px;
    line-height: 17px;
    font-variant-numeric: tabular-nums;
  }
  .progress {
    left: 5px;
    background: linear-gradient(90deg, var(--accent) var(--done), rgb(0 0 0 / 0.7) var(--done));
    color: #fff;
    mix-blend-mode: normal;
    text-align: center;
    text-shadow: 0 0 3px #000;
  }
  .name {
    overflow: hidden;
    color: var(--muted);
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .missing .name {
    text-decoration: line-through;
  }

  .add,
  .remove {
    position: absolute;
    top: 5px;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 6px;
    background: rgb(0 0 0 / 0.7);
    color: #fff;
    opacity: 0;
  }
  .add {
    right: 5px;
    background: var(--accent);
    color: var(--on-accent);
  }
  .remove {
    left: 5px;
  }
  li:hover :is(.add, .remove),
  :is(.add, .remove):focus-visible {
    opacity: 1;
  }
  .remove:hover {
    background: var(--danger);
  }
</style>
