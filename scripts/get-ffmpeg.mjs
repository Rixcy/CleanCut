// Downloads the FFmpeg tools that ship with CleanCut. Run with `npm run ffmpeg`.
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const NAME = "ffmpeg-9.1-essentials_build";
const URL = `https://github.com/GyanD/codexffmpeg/releases/download/9.1/${NAME}.zip`;
const SHA256 = "b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd";

const folder = join(import.meta.dirname, "../src-tauri/binaries");
const stamp = join(folder, "version.txt");

if (existsSync(stamp) && readFileSync(stamp, "utf8") === SHA256) {
  console.log("FFmpeg is already here");
  process.exit();
}

console.log(`Downloading ${NAME}, about 120 MB`);
const response = await fetch(URL);
if (!response.ok) throw new Error(`The download failed with status ${response.status}`);
const zip = Buffer.from(await response.arrayBuffer());
const sha256 = createHash("sha256").update(zip).digest("hex");
if (sha256 !== SHA256) throw new Error(`The download has checksum ${sha256}, not ${SHA256}`);

mkdirSync(folder, { recursive: true });
const archive = join(folder, "ffmpeg.zip");
writeFileSync(archive, zip);
const files = {
  [`${NAME}/bin/ffmpeg.exe`]: "ffmpeg-x86_64-pc-windows-msvc.exe",
  [`${NAME}/bin/ffprobe.exe`]: "ffprobe-x86_64-pc-windows-msvc.exe",
  [`${NAME}/LICENSE`]: "FFmpeg license.txt",
};
if (process.platform === "win32") {
  // The full path, because Git Bash has another tar that cannot open zip files.
  const tar = join(process.env.SystemRoot, "System32/tar.exe");
  execFileSync(tar, ["-xf", archive, "-C", folder, ...Object.keys(files)]);
} else {
  execFileSync("unzip", ["-qo", archive, ...Object.keys(files), "-d", folder]);
}
for (const [from, to] of Object.entries(files)) renameSync(join(folder, from), join(folder, to));
rmSync(join(folder, NAME), { recursive: true });
rmSync(archive);
writeFileSync(stamp, SHA256);
console.log("FFmpeg is ready");
