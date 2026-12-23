//! Renders the timeline to an MP4.

use std::{
    collections::HashMap,
    ffi::OsString,
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use serde::{Deserialize, Serialize};

use crate::{
    ffmpeg::{self, Task},
    media::{self, HDR_TO_SDR, Media},
};

const SAMPLE_RATE: f64 = 48_000.0;
/// Seeks this many seconds early, so a rounded timestamp cannot skip the first frame.
const SEEK_MARGIN: f64 = 0.002;
/// Below these many kbit/s, picture and sound are too rough to be worth sharing.
const LOWEST_VIDEO_KBPS: f64 = 150.0;
const LOWEST_AUDIO_KBPS: f64 = 48.0;

#[derive(Deserialize)]
pub struct Job {
    pub id: String,
    /// Segments that play back to back.
    pub video: Vec<Segment>,
    /// Segments that play over the video, each from its own `at`.
    pub audio: Vec<Segment>,
    pub preset: Preset,
    pub output: PathBuf,
}

/// Part of a source file placed on the timeline. Times are in seconds.
#[derive(Deserialize)]
pub struct Segment {
    pub path: PathBuf,
    pub start: f64,
    pub end: f64,
    pub at: f64,
    /// 0 is silent and 1 leaves the sound as it is.
    pub gain: f64,
}

impl Segment {
    fn duration(&self) -> f64 {
        self.end - self.start
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    /// The shorter side in pixels. Nothing keeps the size of the source.
    pub height: Option<u32>,
    /// Nothing keeps the frame rate of the source.
    pub fps: Option<f64>,
    pub quality: Quality,
    /// Takes over from `quality` when set.
    pub max_megabytes: Option<f64>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Quality {
    High,
    Medium,
    Low,
}

#[derive(Debug, Serialize)]
pub struct Exported {
    pub path: PathBuf,
    pub bytes: u64,
    pub height: u32,
    pub fps: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Encoding {
    /// The shorter side in pixels.
    height: u32,
    fps: f64,
    rate: Rate,
    audio_kbps: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Rate {
    /// A fixed x264 quality, where lower is better.
    Quality(u32),
    /// A fixed quality that may not go over a bitrate in kbit/s.
    Capped(u32, f64),
    /// Two passes that spend an exact bitrate in kbit/s where it matters most.
    TwoPass(f64),
}

/// Renders `job`, keeping temporary files in `scratch`, which is deleted at the end.
pub fn export(
    job: &Job,
    task: &Task,
    scratch: &Path,
    on_progress: impl Fn(f64),
) -> Result<Exported, String> {
    let mut sources = HashMap::new();
    for segment in job.video.iter().chain(&job.audio) {
        if !sources.contains_key(&segment.path) {
            sources.insert(segment.path.clone(), media::probe(&segment.path)?);
        }
    }
    let videos = || {
        job.video
            .iter()
            .filter_map(|s| sources[&s.path].video.as_ref())
    };
    let Some(first) = videos().next() else {
        return Err("Add a video to the timeline first".into());
    };
    let shape = first.width as f64 / first.height as f64;
    let source_height = videos().map(|v| v.width.min(v.height)).max().unwrap();
    let source_fps = videos().map(|v| v.fps).fold(0.0, f64::max);

    let seconds: f64 = job.video.iter().map(Segment::duration).sum();
    let height = job.preset.height.unwrap_or(source_height);
    let fps = job.preset.fps.unwrap_or(source_fps);
    let limit = job.preset.max_megabytes.map(|megabytes| megabytes * 1e6);
    let mut encoding = match limit {
        // Pixels the source never had would only waste the limited space.
        Some(bytes) => fit(bytes, seconds, shape, height.min(source_height), fps)?,
        None => Encoding {
            height,
            fps,
            rate: Rate::Quality(match job.preset.quality {
                Quality::High => 18,
                Quality::Medium => 23,
                Quality::Low => 28,
            }),
            audio_kbps: 192.0,
        },
    };

    fs::create_dir_all(scratch).map_err(|e| e.to_string())?;
    let render = Render {
        job,
        sources: &sources,
        seconds,
        shape,
        task,
        scratch,
        output: reserve(&job.output)?,
    };
    let result = loop {
        if let Err(error) = render.encode(encoding, &on_progress) {
            break Err(error);
        }
        let bytes = fs::metadata(&render.output).map_or(0, |file| file.len());
        match limit {
            Some(limit) if bytes as f64 > limit => encoding.shrink(limit / bytes as f64),
            _ => {
                break Ok(Exported {
                    path: render.output.clone(),
                    bytes,
                    height: encoding.height,
                    fps: encoding.fps,
                });
            }
        }
    };
    if result.is_err() {
        let _ = fs::remove_file(&render.output);
    }
    let _ = fs::remove_dir_all(scratch);
    result
}

/// Picks the sharpest encoding that looks clean within `bytes`.
fn fit(bytes: f64, seconds: f64, shape: f64, height: u32, fps: f64) -> Result<Encoding, String> {
    let kilobits = bytes * 8.0 / 1000.0 * 0.98;
    // The MP4 index takes about 16 bytes for each frame and audio packet.
    let index_kbps = (fps + SAMPLE_RATE / 1024.0) * 16.0 * 8.0 / 1000.0;
    let kbps = kilobits / seconds - index_kbps;
    let audio_kbps = (kbps * 0.1).clamp(LOWEST_AUDIO_KBPS, 160.0);
    let video_kbps = kbps - audio_kbps;
    if video_kbps < LOWEST_VIDEO_KBPS {
        let longest = kilobits / (LOWEST_VIDEO_KBPS + LOWEST_AUDIO_KBPS + index_kbps);
        return Err(format!(
            "Too long for {} MB. Trim it to {} or raise the limit.",
            bytes / 1e6,
            match longest / 60.0 {
                minutes if minutes >= 2.0 => format!("{} minutes", minutes.floor()),
                _ => format!("{} seconds", longest.floor()),
            },
        ));
    }

    // Bitrate x264 needs to keep fast footage clean, scaled from 1080p at 30 fps.
    let needed = |height: u32, fps: f64| {
        let (w, h) = frame_size(shape, height);
        let pixels = w as f64 * h as f64 / (1920.0 * 1080.0);
        2200.0 * pixels.powf(0.8) * (fps / 30.0).powf(0.7)
    };
    let smaller = [1440, 1080, 720, 480, 360]
        .into_iter()
        .filter(|h| *h < height);
    let mut choices = std::iter::once(height).chain(smaller).flat_map(|height| {
        // Halving the frame rate beats dropping below 720p.
        let slower = (height <= 720 && fps > 30.0).then_some((height, 30.0));
        std::iter::once((height, fps)).chain(slower)
    });
    let (height, fps) = choices
        .find(|(height, fps)| video_kbps >= needed(*height, *fps))
        .unwrap_or((height.min(360), fps.min(30.0)));

    let rate = if video_kbps > needed(height, fps) * 2.5 {
        Rate::Capped(18, video_kbps * 0.9)
    } else {
        Rate::TwoPass(video_kbps)
    };
    Ok(Encoding {
        height,
        fps,
        rate,
        audio_kbps,
    })
}

impl Encoding {
    /// Lowers the bitrate after a file came out over its limit.
    fn shrink(&mut self, ratio: f64) {
        self.rate = match self.rate {
            Rate::Quality(_) => return,
            Rate::Capped(_, kbps) | Rate::TwoPass(kbps) => Rate::TwoPass(kbps * ratio * 0.98),
        };
    }
}

/// Width and height for a picture of this `shape` whose shorter side is `height`.
fn frame_size(shape: f64, height: u32) -> (u32, u32) {
    if shape >= 1.0 {
        (even(height as f64 * shape), even(height as f64))
    } else {
        (even(height as f64), even(height as f64 / shape))
    }
}

/// H.264 needs even dimensions.
fn even(pixels: f64) -> u32 {
    (pixels / 2.0).round() as u32 * 2
}

/// Creates an empty file at `path`, adding a number if the name is taken.
fn reserve(path: &Path) -> Result<PathBuf, String> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let stem = path.file_stem().unwrap_or_default().to_string_lossy();
    for number in 1.. {
        let candidate = match number {
            1 => path.to_owned(),
            _ => path.with_file_name(format!("{stem} ({number}).mp4")),
        };
        match fs::File::create_new(&candidate) {
            Ok(_) => return Ok(candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    unreachable!()
}

struct Render<'a> {
    job: &'a Job,
    sources: &'a HashMap<PathBuf, Media>,
    seconds: f64,
    shape: f64,
    task: &'a Task,
    scratch: &'a Path,
    output: PathBuf,
}

impl Render<'_> {
    fn encode(&self, encoding: Encoding, on_progress: &impl Fn(f64)) -> Result<(), String> {
        let x264 = |preset: &str, options: &[(&str, String)]| {
            let mut args = vec!["-c:v", "libx264", "-preset", preset, "-profile:v", "high"]
                .into_iter()
                .map(OsString::from)
                .collect::<Vec<_>>();
            for (name, value) in options {
                args.extend([OsString::from(name), OsString::from(value)]);
            }
            args
        };
        let passes = match encoding.rate {
            Rate::Quality(crf) => vec![x264("veryfast", &[("-crf", crf.to_string())])],
            Rate::Capped(crf, kbps) => vec![x264(
                "veryfast",
                &[
                    ("-crf", crf.to_string()),
                    ("-maxrate", format!("{kbps:.0}k")),
                    ("-bufsize", format!("{kbps:.0}k")),
                ],
            )],
            Rate::TwoPass(kbps) => ["1", "2"]
                .map(|pass| {
                    let mut args = x264(
                        "medium",
                        &[("-b:v", format!("{kbps:.0}k")), ("-pass", pass.into())],
                    );
                    args.extend(["-passlogfile".into(), self.scratch.join("pass").into()]);
                    args
                })
                .to_vec(),
        };

        for (index, video_args) in passes.iter().enumerate() {
            let last = index + 1 == passes.len();
            let mut command = self.inputs(encoding, last)?;
            command.args(["-map", "[v]"]).args(video_args);
            if last {
                if self.sounds().next().is_some() {
                    command.args(["-map", "[a]", "-c:a", "aac", "-b:a"]);
                    command.arg(format!("{:.0}k", encoding.audio_kbps));
                }
                command
                    .args(["-movflags", "+faststart", "-f", "mp4"])
                    .arg(&self.output);
            } else {
                command.args(["-f", "null", "-"]);
            }
            self.task.run(&mut command, |seconds| {
                let done = (seconds / self.seconds).clamp(0.0, 1.0);
                on_progress((index as f64 + done) / passes.len() as f64);
            })?;
        }
        Ok(())
    }

    /// An FFmpeg command that reads every segment and produces `[v]` and, with sound, `[a]`.
    fn inputs(&self, encoding: Encoding, sound: bool) -> Result<Command, String> {
        let mut command = ffmpeg::command("ffmpeg");
        command.args(["-v", "error", "-y"]);
        // Picture and sound are read apart. Mixing asks for the start of every sound at once, and
        // a shared reader would then hold the whole picture of every later clip in memory.
        let videos = self.job.video.iter().map(|segment| (segment, "-an"));
        let sounds = self.sounds().filter(|_| sound);
        for (segment, skip) in videos.chain(sounds.map(|segment| (segment, "-vn"))) {
            let start = (segment.start - SEEK_MARGIN).max(0.0);
            command.arg(skip);
            command.args(["-ss", &start.to_string()]);
            command.args(["-t", &(segment.duration() + 0.5).to_string()]);
            command.arg("-i").arg(&segment.path);
        }

        // A file, because a long timeline can outgrow the Windows command line.
        let graph = self.scratch.join("filters");
        fs::write(&graph, self.filters(encoding, sound)).map_err(|e| e.to_string())?;
        command.arg("-/filter_complex").arg(graph);
        Ok(command)
    }

    fn filters(&self, Encoding { height, fps, .. }: Encoding, sound: bool) -> String {
        let (width, height) = frame_size(self.shape, height);
        let mut graph = String::new();
        for (input, segment) in self.job.video.iter().enumerate() {
            let video = self.sources[&segment.path].video.as_ref();
            let (w, h) = video.map_or((width, height), |v| (v.width, v.height));
            let scale = (width as f64 / w as f64).min(height as f64 / h as f64);
            let (w, h) = (even(w as f64 * scale), even(h as f64 * scale));
            let (colours, tone) = match video {
                Some(video) if video.hdr => (String::new(), HDR_TO_SDR),
                Some(video) => (
                    format!(":in_color_matrix={}:out_color_matrix=bt709", video.matrix),
                    "",
                ),
                None => (String::new(), ""),
            };

            // Counting from the start of the timeline keeps rounding from adding up,
            // and the last frame repeats if the file runs out early.
            let frame = |time: f64| (time * fps).round() as u64;
            let frames = frame(segment.at + segment.duration()) - frame(segment.at);
            let _ = writeln!(
                graph,
                "[{input}:v:0]fps={fps}:start_time=0,scale={w}:{h}:flags=bicubic{colours},{tone}\
                 pad={width}:{height}:-1:-1,setsar=1,\
                 format=yuv420p:color_ranges=tv,tpad=stop=-1:stop_mode=clone,\
                 trim=end_frame={frames}[v{input}];"
            );
        }
        let videos = self.job.video.len();
        for input in 0..videos {
            let _ = write!(graph, "[v{input}]");
        }
        let _ = write!(
            graph,
            "concat=n={videos},\
             setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709[v]"
        );

        let sounds = self.sounds().count();
        if !sound || sounds == 0 {
            return graph;
        }
        for (input, segment) in (videos..).zip(self.sounds()) {
            // FFmpeg turns mono down when it spreads it over two speakers. Players do not.
            let spread = match self.sources[&segment.path].mono {
                true => "pan=stereo|c0=c0|c1=c0,",
                false => "",
            };
            let _ = write!(
                graph,
                ";\n[{input}:a:0]{spread}aresample={SAMPLE_RATE}:async=1:first_pts=0,\
                 aformat=sample_fmts=fltp:channel_layouts=stereo,\
                 atrim=end={},volume={},adelay={:.0}S:all=1[a{input}]",
                segment.duration(),
                segment.gain,
                segment.at * SAMPLE_RATE,
            );
        }
        // The mix keeps time by its first input and ends with it, so that is silence as long as the
        // picture. If it were a clip, the mix could lose track of time and never end.
        let _ = write!(
            graph,
            ";\nanullsrc=r={SAMPLE_RATE}:cl=stereo:d={}[silence];\n[silence]",
            self.seconds,
        );
        for input in videos..videos + sounds {
            let _ = write!(graph, "[a{input}]");
        }
        let _ = write!(
            graph,
            "amix=inputs={}:duration=first:normalize=0,alimiter=limit=0.98:level=0:latency=1[a]",
            sounds + 1,
        );
        graph
    }

    /// Every segment that can be heard.
    fn sounds(&self) -> impl Iterator<Item = &Segment> {
        let segments = self.job.video.iter().chain(&self.job.audio);
        segments.filter(|s| s.gain > 0.0 && self.sources[&s.path].audio)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{Arc, mpsc},
        thread,
        time::Duration,
    };

    use super::*;
    use crate::Tasks;

    /// A scratch folder that is removed when the test ends.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("cleancut-{name}-{}", std::process::id()));
            fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        /// Makes a file from FFmpeg's test sources.
        fn make(&self, name: &str, args: &[&str]) -> PathBuf {
            let path = self.0.join(name);
            ffmpeg::output(
                ffmpeg::command("ffmpeg")
                    .args(["-v", "error", "-y"])
                    .args(args)
                    .arg(&path),
            )
            .unwrap();
            path
        }

        /// Three seconds at 60 fps. The brightness of each frame is its number plus 20.
        fn counting_video(&self) -> PathBuf {
            let picture = "color=s=320x180:r=60:d=3,format=yuv420p,geq=lum='20+N':cb=128:cr=128";
            let sound = "sine=frequency=440:sample_rate=48000:duration=3";
            self.make(
                "counting.mp4",
                &[
                    "-f", "lavfi", "-i", picture, "-f", "lavfi", "-i", sound, "-crf", "4",
                ],
            )
        }

        fn export(
            &self,
            video: Vec<Segment>,
            audio: Vec<Segment>,
            preset: Preset,
        ) -> Result<Exported, String> {
            let job = Job {
                id: "test".into(),
                video,
                audio,
                preset,
                output: self.0.join("out.mp4"),
            };
            // An export that never ends should fail its test instead of blocking it.
            let task = Arc::new(Task::default());
            let watched = task.clone();
            thread::spawn(move || {
                thread::sleep(Duration::from_secs(60));
                watched.cancel();
            });
            export(&job, &task, &self.0.join("scratch"), |_| {})
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const SOURCE: Preset = Preset {
        height: None,
        fps: None,
        quality: Quality::High,
        max_megabytes: None,
    };

    fn segment(path: &Path, start: f64, end: f64, at: f64, gain: f64) -> Segment {
        Segment {
            path: path.to_owned(),
            start,
            end,
            at,
            gain,
        }
    }

    fn frame_numbers(path: &Path) -> Vec<i32> {
        let brightness = ffmpeg::output(
            ffmpeg::command("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(path)
                .args([
                    "-vf",
                    "scale=1:1,format=yuv420p,extractplanes=y",
                    "-f",
                    "rawvideo",
                    "pipe:1",
                ]),
        );
        brightness
            .unwrap()
            .into_iter()
            .map(|luma| luma as i32 - 20)
            .collect()
    }

    /// The loudest sample in the middle of each tenth of a second, where 1 is full scale.
    fn loudness(path: &Path) -> Vec<f64> {
        let samples = ffmpeg::output(
            ffmpeg::command("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(path)
                .args(["-ac", "1", "-ar", "8000", "-f", "s16le", "pipe:1"]),
        );
        let samples: Vec<_> = samples
            .unwrap()
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f64 / 32768.0)
            .collect();
        samples
            .as_chunks::<800>()
            .0
            .iter()
            .map(|tenth| tenth[200..600].iter().fold(0.0, |max, s| s.abs().max(max)))
            .collect()
    }

    #[test]
    fn keeps_exactly_the_chosen_frames_in_order() {
        let scratch = Scratch::new("frames");
        let source = scratch.counting_video();
        let cut = |from: i32, to: i32, at: i32| {
            let [from, to, at] = [from, to, at].map(|frame| frame as f64 / 60.0);
            segment(&source, from, to, at, 1.0)
        };

        let exported = scratch
            .export(
                vec![cut(100, 131, 0), cut(7, 20, 31), cut(131, 180, 44)],
                vec![],
                SOURCE,
            )
            .unwrap();

        let expected: Vec<i32> = (100..131).chain(7..20).chain(131..180).collect();
        let frames = frame_numbers(&exported.path);
        assert_eq!(frames.len(), expected.len());
        for (frame, expected) in frames.iter().zip(&expected) {
            assert!((frame - expected).abs() <= 1, "{frames:?}");
        }
    }

    #[test]
    fn mixes_sound_where_it_was_placed() {
        let scratch = Scratch::new("sound");
        let video = scratch.counting_video();
        let tone = scratch.make(
            "tone.wav",
            &["-f", "lavfi", "-i", "sine=frequency=600:duration=2"],
        );

        let exported = scratch
            .export(
                vec![
                    segment(&video, 0.0, 1.0, 0.0, 0.0),
                    segment(&video, 1.0, 2.0, 1.0, 2.0),
                ],
                vec![segment(&tone, 0.5, 0.8, 0.5, 1.0)],
                SOURCE,
            )
            .unwrap();

        // FFmpeg's sine source peaks at one eighth of full scale.
        let expected = [
            0.0, 0.0, 0.0, 0.0, 0.0, 0.125, 0.125, 0.125, 0.0, 0.0, 0.25, 0.25, 0.25, 0.25, 0.25,
            0.25, 0.25, 0.25, 0.25, 0.25,
        ];
        let heard = loudness(&exported.path);
        for (tenth, (heard, expected)) in heard.iter().zip(expected).enumerate() {
            assert!(
                (heard - expected).abs() < 0.04,
                "{tenth}: {heard} instead of {expected}"
            );
        }
    }

    #[test]
    fn ends_with_the_picture() {
        let scratch = Scratch::new("end");
        let video = scratch.counting_video();
        // FFmpeg reads the files in a different order every time, so one good run proves little.
        for _ in 0..10 {
            let exported = scratch
                .export(
                    vec![
                        segment(&video, 2.0, 3.0, 0.0, 0.1),
                        segment(&video, 0.0, 2.0, 1.0, 0.1),
                    ],
                    [0.1, 0.2, 0.3, 0.4]
                        .map(|at| segment(&video, 0.0, 2.5, at, 0.1))
                        .into(),
                    SOURCE,
                )
                .unwrap();
            let duration = media::probe(&exported.path).unwrap().duration;
            assert!((duration - 3.0).abs() < 0.03, "{duration}");
        }
    }

    #[test]
    fn leaves_nothing_behind_when_the_app_closes() {
        let scratch = Scratch::new("closing");
        let video = scratch.counting_video();
        let videos = scratch.0.join("videos");
        let temporary = scratch.0.join("temporary");
        let job = Job {
            id: "test".into(),
            video: (0..20)
                .map(|i| segment(&video, 0.0, 3.0, i as f64 * 3.0, 1.0))
                .collect(),
            audio: vec![],
            preset: SOURCE,
            output: videos.join("out.mp4"),
        };
        let tasks: &Tasks = Box::leak(Box::default());
        let (progress, exporting) = mpsc::channel();
        let folder = temporary.clone();
        tauri::async_runtime::spawn(tasks.run("test".into(), move |task| {
            export(&job, task, &folder, |_| progress.send(()).unwrap())
        }));
        exporting.recv().unwrap();

        tasks.stop();

        assert_eq!(fs::read_dir(&videos).unwrap().count(), 0);
        assert!(!temporary.exists());
    }

    #[test]
    fn stays_under_a_size_limit() {
        let scratch = Scratch::new("limit");
        // Noise is the hardest thing there is to compress.
        let noise = scratch.make(
            "noise.mp4",
            &[
                "-f",
                "lavfi",
                "-i",
                "nullsrc=s=640x360:r=60:d=6,geq=random(1)*255:128:128",
                "-crf",
                "30",
            ],
        );
        let preset = Preset {
            max_megabytes: Some(0.8),
            ..SOURCE
        };

        let exported = scratch
            .export(vec![segment(&noise, 0.0, 6.0, 0.0, 1.0)], vec![], preset)
            .unwrap();

        assert!(exported.bytes <= 800_000);
        assert!(exported.bytes > 600_000);
    }

    #[test]
    fn says_when_a_video_is_too_long_for_a_size_limit() {
        let error = fit(20e6, 3600.0, 16.0 / 9.0, 1080, 60.0).unwrap_err();
        assert_eq!(
            error,
            "Too long for 20 MB. Trim it to 12 minutes or raise the limit."
        );
    }
}
