<script lang="ts">
  import Check from "@lucide/svelte/icons/check";
  import Copy from "@lucide/svelte/icons/copy";
  import FolderOpen from "@lucide/svelte/icons/folder-open";
  import Pencil from "@lucide/svelte/icons/pencil";
  import Plus from "@lucide/svelte/icons/plus";
  import Star from "@lucide/svelte/icons/star";
  import X from "@lucide/svelte/icons/x";
  import { open as chooseFolder } from "@tauri-apps/plugin-dialog";
  import { revealItemInDir } from "@tauri-apps/plugin-opener";
  import { tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { copyFile, type Preset } from "../lib/backend";
  import { editor } from "../lib/editor.svelte";
  import { CANCELLED, defaultFolder, exports } from "../lib/exports.svelte";
  import { clock, megabytes } from "../lib/format";
  import { player } from "../lib/player.svelte";
  import { mediaFor } from "../lib/timeline";

  const HEIGHTS = [2160, 1440, 1080, 720, 480];
  const RATES = [120, 60, 30, 24];

  let dialog = $state<HTMLDialogElement>();
  let name = $state("");
  let editing = $state<string | null>(null);
  let copied = $state<string | null>(null);
  const chosen = new SvelteSet<string>();

  /** Favourites first, each group in the order it was made. */
  const presets = $derived(
    exports.presets.toSorted((a, b) => Number(b.favourite) - Number(a.favourite)),
  );
  /** The end of the path, since the start is the same for most folders. */
  const shortPath = $derived(exports.folder.split(/[\\/]/).filter(Boolean).slice(-2).join(" › "));
  const picked = $derived(presets.filter((preset) => chosen.has(preset.id)));

  export async function show() {
    if (dialog?.open) return;
    player.pause();
    // Exports that are running, or that finished in the background, come first.
    if (!exports.runs.length) {
      const [first] = editor.project.video.clips;
      name = mediaFor(editor.project, first).name.replace(/\.[^.]+$/, "");
      chosen.clear();
      for (const preset of exports.presets) if (preset.favourite) chosen.add(preset.id);
    }
    editing = null;
    // Focus goes to the export button, which has to be there first.
    await tick();
    dialog?.showModal();
    exports.folder ||= await defaultFolder();
  }

  function describe({ height, fps, quality, maxMegabytes }: Preset) {
    const size = height ? `${height}p` : "Source size";
    const rate = fps ? `${fps} fps` : "source frame rate";
    if (maxMegabytes) return `Under ${maxMegabytes} MB, up to ${size.toLowerCase()}`;
    return `${size}, ${rate}, ${quality} quality`;
  }

  function addPreset() {
    const preset: Preset = {
      id: crypto.randomUUID(),
      name: "My preset",
      height: 1080,
      fps: 60,
      quality: "high",
      maxMegabytes: null,
      favourite: false,
    };
    exports.presets.push(preset);
    chosen.add(preset.id);
    editing = preset.id;
  }

  function edit(input: HTMLInputElement) {
    input.focus();
    input.select();
  }

  function deletePreset(id: string) {
    exports.presets = exports.presets.filter((preset) => preset.id !== id);
    chosen.delete(id);
    editing = null;
  }

  function setQuality(preset: Preset, value: string) {
    if (value === "limit") {
      preset.maxMegabytes = 20;
    } else {
      preset.maxMegabytes = null;
      preset.quality = value as Preset["quality"];
    }
  }

  /** Takes a new size limit, or puts the old one back if there is none. */
  function setLimit(preset: Preset, input: HTMLInputElement) {
    if (input.validity.valid) preset.maxMegabytes = input.valueAsNumber;
    else input.value = `${preset.maxMegabytes}`;
  }

  async function changeFolder() {
    const folder = await chooseFolder({ directory: true, defaultPath: exports.folder });
    if (folder) exports.folder = folder;
  }

  async function copy(path: string) {
    await copyFile(path);
    copied = path;
  }

  function start(event: SubmitEvent) {
    event.preventDefault();
    // Enter in a field of a preset finishes that preset. Once more exports.
    if (document.activeElement?.closest(".fields")) {
      editing = null;
      event.submitter?.focus();
    } else {
      void exports.start(editor.program, picked, name);
    }
  }
</script>

<dialog
  bind:this={dialog}
  aria-label="Export"
  onclose={() => {
    if (!exports.busy) exports.runs = [];
  }}
>
  <header>
    <h2>{exports.status}</h2>
    <button class="icon" title="Close" onclick={() => dialog?.close()}><X size={18} /></button>
  </header>

  {#if exports.runs.length}
    <ul>
      {#each exports.runs as run (run.id)}
        <li class="run">
          <div class="about">
            <strong>{run.preset.name}</strong>
            {#if run.result}
              <span>
                {run.result.height}p, {Math.round(run.result.fps)} fps, {megabytes(
                  run.result.bytes,
                )}
              </span>
            {:else if run.error}
              <span class={{ error: run.error !== CANCELLED }}>{run.error}</span>
            {:else}
              <span>{run.progress ? `${Math.floor(run.progress * 100)}%` : "Waiting"}</span>
            {/if}
          </div>
          {#if run.result}
            {const { path } = $derived(run.result)}
            <button class="button" title="Copy the file, ready to paste" onclick={() => copy(path)}>
              {#if copied === path}<Check size={15} /> Copied{:else}<Copy size={15} /> Copy{/if}
            </button>
            <button class="button" onclick={() => revealItemInDir(path)}>
              <FolderOpen size={15} /> Show
            </button>
          {:else if !run.error}
            <button class="button" onclick={() => run.cancel()}>Cancel</button>
            <progress value={run.progress} aria-label="{run.preset.name} progress"></progress>
          {/if}
        </li>
      {/each}
    </ul>
    <footer>
      <button class="button" disabled={exports.busy} onclick={() => (exports.runs = [])}>
        Export again
      </button>
      <button class="button primary" onclick={() => dialog?.close()}>
        {exports.busy ? "Keep editing" : "Done"}
      </button>
    </footer>
  {:else}
    <form onsubmit={start}>
      <ul>
        {#each presets as preset (preset.id)}
          <li>
            <div class="row">
              <label>
                <input
                  type="checkbox"
                  checked={chosen.has(preset.id)}
                  onchange={({ currentTarget }) =>
                    currentTarget.checked ? chosen.add(preset.id) : chosen.delete(preset.id)}
                />
                <span class="about">
                  <strong>{preset.name}</strong>
                  <span>{describe(preset)}</span>
                </span>
              </label>
              <button
                type="button"
                class="icon"
                title="Edit preset"
                aria-expanded={editing === preset.id}
                onclick={() => (editing = editing === preset.id ? null : preset.id)}
              >
                <Pencil size={15} />
              </button>
              <button
                type="button"
                class="icon star"
                title={preset.favourite ? "Remove from favourites" : "Add to favourites"}
                aria-pressed={preset.favourite}
                onclick={() => (preset.favourite = !preset.favourite)}
              >
                <Star size={16} fill={preset.favourite ? "currentColor" : "none"} />
              </button>
            </div>
            {#if editing === preset.id}
              <div class="fields">
                <label>
                  Name <input bind:value={preset.name} required maxlength="40" {@attach edit} />
                </label>
                <label>
                  Size
                  <select bind:value={preset.height}>
                    <option value={null}>Same as source</option>
                    {#each HEIGHTS as height (height)}<option value={height}>
                        {height}p
                      </option>{/each}
                  </select>
                </label>
                <label>
                  Frame rate
                  <select bind:value={preset.fps}>
                    <option value={null}>Same as source</option>
                    {#each RATES as rate (rate)}<option value={rate}>{rate} fps</option>{/each}
                  </select>
                </label>
                <label>
                  Quality
                  <select
                    value={preset.maxMegabytes ? "limit" : preset.quality}
                    onchange={(event) => setQuality(preset, event.currentTarget.value)}
                  >
                    <option value="high">High</option>
                    <option value="medium">Medium</option>
                    <option value="low">Low, for a small file</option>
                    <option value="limit">Stay under a file size</option>
                  </select>
                </label>
                {#if preset.maxMegabytes !== null}
                  <label>
                    Largest file, in MB
                    <input
                      type="number"
                      min="1"
                      max="10000"
                      step="any"
                      required
                      value={preset.maxMegabytes}
                      onchange={({ currentTarget }) => setLimit(preset, currentTarget)}
                    />
                  </label>
                {/if}
                <button type="button" class="button danger" onclick={() => deletePreset(preset.id)}>
                  Delete preset
                </button>
              </div>
            {/if}
          </li>
        {/each}
      </ul>
      <button type="button" class="button new" onclick={addPreset}>
        <Plus size={15} /> New preset
      </button>

      <div class="place">
        <label>File name <input bind:value={name} required maxlength="120" /></label>
        <label>
          Folder
          <button type="button" class="folder" title={exports.folder} onclick={changeFolder}>
            <FolderOpen size={15} /> <span>{shortPath}</span>
          </button>
        </label>
      </div>
      <footer>
        <span>{clock(editor.program.duration)}</span>
        <!-- svelte-ignore a11y_autofocus -->
        <button class="button primary" autofocus disabled={!picked.length}>
          Export {picked.length > 1 ? `${picked.length} videos` : "video"}
        </button>
      </footer>
    </form>
  {/if}
</dialog>

<style>
  dialog {
    width: 500px;
    max-height: min(720px, 92vh);
    margin: auto;
    padding: 0;
    overflow: hidden;
    border: 1px solid var(--line);
    border-radius: 14px;
    background: var(--panel);
    color: var(--text);
    box-shadow: 0 24px 80px rgb(0 0 0 / 0.6);
  }
  dialog::backdrop {
    background: rgb(0 0 0 / 0.6);
  }
  dialog[open],
  form {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }
  dialog[open],
  dialog[open]::backdrop {
    animation: appear 0.14s ease-out;
  }
  @keyframes appear {
    from {
      opacity: 0;
    }
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 14px 12px 6px 18px;
  }
  h2 {
    font-size: 16px;
    font-weight: 600;
  }
  ul {
    display: grid;
    gap: 2px;
    margin: 0;
    padding: 4px 8px;
    overflow: hidden auto;
    list-style: none;
  }
  .row {
    display: flex;
    align-items: center;
    border-radius: 9px;
  }
  .row:hover {
    background: var(--raised);
  }
  .row label {
    display: flex;
    align-items: center;
    gap: 12px;
    flex: 1;
    min-width: 0;
    padding: 9px 10px;
    cursor: pointer;
  }
  .about {
    display: grid;
    flex: 1;
    min-width: 0;
  }
  .about strong {
    font-weight: 600;
  }
  .about span {
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .about .error {
    color: var(--danger);
  }
  .icon {
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 7px;
    color: var(--muted);
  }
  .icon:hover {
    background: var(--line);
    color: var(--text);
  }
  .row .icon {
    margin-right: 4px;
  }
  .star[aria-pressed="true"] {
    color: var(--accent);
  }

  .fields,
  .place {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px 12px;
    padding: 6px 10px 14px 42px;
  }
  .fields .danger {
    align-self: end;
    justify-self: start;
  }
  .place {
    margin-top: 8px;
    padding: 14px 18px;
    border-top: 1px solid var(--line);
  }
  .fields label,
  .place label {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 4px;
    color: var(--muted);
    font-size: 12px;
  }
  .new {
    flex: none;
    align-self: start;
    margin: 4px 0 0 16px;
  }
  .folder {
    display: flex;
    align-items: center;
    gap: 7px;
    height: 32px;
    padding: 0 9px;
    border: 1px solid var(--line);
    border-radius: 7px;
    background: var(--bg);
    font-size: 13px;
  }
  .folder :global(svg) {
    flex: none;
  }
  .folder:hover {
    border-color: var(--faint);
  }
  .folder span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 18px 16px;
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }

  .run {
    display: grid;
    grid-template-columns: 1fr auto auto;
    align-items: center;
    gap: 8px;
    padding: 10px;
  }
  progress {
    grid-column: 1 / -1;
    width: 100%;
    height: 5px;
    appearance: none;
  }
  progress::-webkit-progress-bar {
    border-radius: 3px;
    background: var(--line);
  }
  progress::-webkit-progress-value {
    border-radius: 3px;
    background: var(--accent);
  }
</style>
