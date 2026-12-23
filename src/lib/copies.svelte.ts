import { listen } from "@tauri-apps/api/event";
import { SvelteMap } from "svelte/reactivity";
import { fileUrl, lightCopy } from "./backend";
import { editor } from "./editor.svelte";
import type { Media } from "./timeline";

/**
 * Chooses what the webview plays for each file: the file itself, or a light copy when the webview
 * cannot play the file or is slow to move around in it. Exports always use the file itself.
 */
class Copies {
  /** How far along each copy being made is, from 0 to 1. */
  progress = new SvelteMap<string, number>();
  /** Called when a copy is ready to play. */
  onready = () => {};
  #ready = new Map<string, string>();
  #asked = new Set<string>();
  #unplayable = new Set<string>();

  constructor() {
    void listen<[string, number]>("converting", ({ payload: [path, done] }) =>
      this.progress.set(path, done),
    );
  }

  /** What to play, or null if the file is gone or the only thing that will play is being made. */
  url(media: Media): string | null {
    if (editor.missing.has(media.path)) return null;
    const copy = this.#ready.get(media.path);
    if (copy) return copy;
    if (media.native && !this.#unplayable.has(media.path)) return fileUrl(media.path);
    void this.make(media);
    return null;
  }

  /** Notes that a file did not play after all. */
  reject(media: Media) {
    this.#unplayable.add(media.path);
    void this.make(media);
  }

  async make(media: Media) {
    if (this.#asked.has(media.path)) return;
    this.#asked.add(media.path);
    this.progress.set(media.path, 0);
    try {
      this.#ready.set(media.path, fileUrl(await lightCopy(media.path)));
      this.onready();
    } catch (error) {
      editor.notice = `Could not play ${media.name}: ${error}`;
    } finally {
      this.progress.delete(media.path);
    }
  }
}

export const copies = new Copies();
