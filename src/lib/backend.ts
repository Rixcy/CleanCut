/** Commands the desktop side provides. */
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import type { Media, Segment } from "./timeline";

export interface Preset {
  id: string;
  name: string;
  /** The shorter side in pixels, or null for the size of the source. */
  height: number | null;
  /** Null for the frame rate of the source. */
  fps: number | null;
  quality: "high" | "medium" | "low";
  /** Takes over from `quality` when set. */
  maxMegabytes: number | null;
  favourite: boolean;
}

export interface Exported {
  path: string;
  bytes: number;
  height: number;
  fps: number;
}

interface ExportJob {
  id: string;
  video: Segment[];
  audio: Segment[];
  preset: Preset;
  output: string;
}

export const fileUrl = (path: string) => convertFileSrc(path);

export const openMedia = (path: string) => invoke<Media>("open_media", { path });

/** Makes saved files playable again. Returns the ones that no longer exist. */
export const reopenMedia = (paths: string[]) => invoke<string[]>("reopen_media", { paths });

export const thumbnail = (path: string, time: number, hdr: boolean) =>
  invoke<ArrayBuffer>("thumbnail", { path, time, hdr });

export const waveform = (path: string) => invoke<ArrayBuffer>("waveform", { path });

/** Makes a light copy of a file that the webview is sure to play. */
export const lightCopy = (path: string) => invoke<string>("light_copy", { path });

export const exportVideo = (job: ExportJob) => invoke<Exported>("export", { job });

export const cancelExport = (id: string) => invoke("cancel_export", { id });

export const copyFile = (path: string) => invoke("copy_file", { path });

export const copiedFiles = () => invoke<string[]>("copied_files");

export const openedFiles = () => invoke<string[]>("opened_files");
