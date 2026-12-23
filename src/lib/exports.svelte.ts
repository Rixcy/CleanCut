import { listen } from "@tauri-apps/api/event";
import { join, videoDir } from "@tauri-apps/api/path";
import { cancelExport, exportVideo, type Exported, type Preset } from "./backend";
import type { Program } from "./timeline";

const RUNS_AT_ONCE = 2;
/** Windows does not allow these in file names. */
const FORBIDDEN = /[<>:"/\\|?*]/g;
export const CANCELLED = "Cancelled";

/** Discord's limits as of December 2026: 20 MB free, 50 MB with Nitro Basic. */
export const PRESETS: Preset[] = [
  {
    id: "youtube",
    name: "YouTube",
    height: 1080,
    fps: 60,
    quality: "high",
    maxMegabytes: null,
    favourite: true,
  },
  {
    id: "discord",
    name: "Discord",
    height: 1080,
    fps: null,
    quality: "high",
    maxMegabytes: 20,
    favourite: true,
  },
  {
    id: "discord-basic",
    name: "Discord Nitro Basic",
    height: 1080,
    fps: null,
    quality: "high",
    maxMegabytes: 50,
    favourite: false,
  },
  {
    id: "original",
    name: "Original",
    height: null,
    fps: null,
    quality: "high",
    maxMegabytes: null,
    favourite: false,
  },
];

/** One file being made from one preset. */
class Run {
  readonly id = crypto.randomUUID();
  readonly preset: Preset;
  progress = $state(0);
  result = $state.raw<Exported | null>(null);
  error = $state<string | null>(null);

  finished = $derived(this.result !== null || this.error !== null);

  constructor(preset: Preset) {
    this.preset = preset;
  }

  cancel() {
    this.error ??= CANCELLED;
    void cancelExport(this.id);
  }
}

class Exports {
  presets = $state<Preset[]>(PRESETS);
  folder = $state("");
  runs = $state.raw<Run[]>([]);

  busy = $derived(this.runs.some((run) => !run.finished));
  /** Labels the export button and dialog. */
  status = $derived.by(() => {
    if (!this.runs.length) return "Export";
    if (this.busy) return "Exporting";
    return this.runs.some((run) => run.result) ? "Exported" : "Not exported";
  });
  progress = $derived(
    this.runs.reduce((sum, run) => sum + (run.finished ? 1 : run.progress), 0) / this.runs.length,
  );

  constructor() {
    void listen<[string, number]>("exporting", ({ payload: [id, progress] }) => {
      const run = this.runs.find((run) => run.id === id);
      if (run) run.progress = progress;
    });
  }

  /** Makes one file for each preset, a couple at a time. */
  async start(program: Program, presets: Preset[], name: string) {
    this.runs = presets.map((preset) => new Run($state.snapshot(preset)));
    const waiting = [...this.runs];
    const work = async () => {
      for (let run = waiting.shift(); run; run = waiting.shift()) {
        if (!run.finished) await this.#make(run, program, name);
      }
    };
    await Promise.all(Array.from({ length: RUNS_AT_ONCE }, work));
  }

  async #make(run: Run, { video, audio }: Program, name: string) {
    try {
      const file = `${name} - ${run.preset.name}`.replace(FORBIDDEN, "").trim();
      const output = await join(this.folder || (await defaultFolder()), `${file}.mp4`);
      run.result = await exportVideo({ id: run.id, video, audio, preset: run.preset, output });
    } catch (error) {
      run.error ??= String(error);
    }
  }
}

export const defaultFolder = async () => join(await videoDir(), "CleanCut");

export const exports = new Exports();
