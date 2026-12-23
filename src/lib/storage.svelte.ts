/** Keeps the library, timeline and presets between sessions. */
import { reopenMedia } from "./backend";
import { editor } from "./editor.svelte";
import { exports } from "./exports.svelte";
import type { Project } from "./timeline";

const KEY = "cleancut";

export async function restore() {
  const saved = localStorage.getItem(KEY);
  if (!saved) return;
  const { project, presets, folder } = JSON.parse(saved);
  exports.presets = presets;
  exports.folder = folder;
  // The player may not touch the files before this is done.
  const missing = await reopenMedia((project as Project).media.map(({ path }) => path));
  for (const path of missing) editor.missing.add(path);
  editor.open(project);
}

/** Saves whenever something changes. Call from a component, which stops it when it goes away. */
export function autosave() {
  $effect(() => {
    const { presets, folder } = exports;
    const state = JSON.stringify({ project: editor.project, presets, folder });
    const timer = setTimeout(() => localStorage.setItem(KEY, state), 300);
    return () => clearTimeout(timer);
  });
}
