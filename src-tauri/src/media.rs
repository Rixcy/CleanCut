//! Reads media files: their details, thumbnails, waveforms and playable copies.

use std::{
    fs::{self, Metadata},
    hash::{DefaultHasher, Hash, Hasher},
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::ffmpeg::{self, Task};

/// Loudness samples per second of audio in a waveform.
const PEAKS_PER_SECOND: usize = 200;
const THUMBNAIL_HEIGHT: u32 = 120;
const CACHE_LIFETIME: Duration = Duration::from_secs(7 * 24 * 60 * 60);
const LARGEST_CACHE: u64 = 5_000_000_000;

/// Brings HDR footage, such as iPhone video, down to normal screen brightness.
/// HDR puts white at 203 nits. Only tones close to that or brighter are squeezed to fit.
pub const HDR_TO_SDR: &str = "setparams=color_primaries=bt2020:colorspace=bt2020nc,\
    zscale=t=linear:npl=203,format=gbrpf32le,zscale=p=bt709,tonemap=mobius:param=0.7:desat=0,\
    zscale=t=bt709:m=bt709:r=tv,";

#[derive(Clone, Debug, Serialize)]
pub struct Media {
    pub path: PathBuf,
    pub name: String,
    pub duration: f64,
    pub video: Option<Video>,
    pub audio: bool,
    #[serde(skip)]
    pub mono: bool,
    /// Whether the webview can play the file as it is.
    pub native: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Video {
    /// Size as displayed, after rotation and pixel shape are applied.
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub hdr: bool,
    /// How colours are stored, by the name FFmpeg's scale filter has for it.
    #[serde(skip)]
    pub matrix: String,
}

#[derive(Deserialize)]
struct Probe {
    #[serde(default)]
    streams: Vec<Stream>,
    format: Format,
}

#[derive(Deserialize)]
struct Format {
    format_name: String,
    duration: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Stream {
    codec_type: String,
    codec_name: String,
    width: u32,
    height: u32,
    sample_aspect_ratio: String,
    avg_frame_rate: String,
    r_frame_rate: String,
    color_space: String,
    color_transfer: String,
    channels: u32,
    duration: Option<String>,
    disposition: Disposition,
    side_data_list: Vec<SideData>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Disposition {
    attached_pic: u8,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct SideData {
    rotation: Option<f64>,
}

pub fn probe(path: &Path) -> Result<Media, String> {
    look_up(path)?;
    let json = ffmpeg::output(
        ffmpeg::command("ffprobe")
            .args(["-v", "error", "-print_format", "json"])
            .args(["-show_format", "-show_streams"])
            .arg(path),
    )?;
    let Probe { streams, format } = serde_json::from_slice(&json).map_err(|e| e.to_string())?;

    // Cover art in music files is stored as a video stream.
    let video = streams
        .iter()
        .find(|s| s.codec_type == "video" && s.disposition.attached_pic == 0);
    let audio = streams.iter().find(|s| s.codec_type == "audio");
    if video.is_none() && audio.is_none() {
        return Err("There is no video or audio in this file".into());
    }

    let stored = [
        video.and_then(|s| s.duration.as_deref()),
        format.duration.as_deref(),
    ];
    let stored = stored.into_iter().flatten().find_map(|d| d.parse().ok());
    let duration = match stored {
        Some(duration) => duration,
        None => measure(path)?,
    };

    Ok(Media {
        path: path.to_owned(),
        name: name(path),
        duration,
        video: video.map(describe),
        audio: audio.is_some(),
        mono: audio.is_some_and(|s| s.channels == 1),
        native: stored.is_some()
            && plays_natively(
                &format.format_name,
                video.map(|s| s.codec_name.as_str()),
                audio.map(|s| s.codec_name.as_str()),
            ),
    })
}

fn name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into()
}

fn look_up(path: &Path) -> Result<Metadata, String> {
    fs::metadata(path).map_err(|error| match error.kind() {
        ErrorKind::NotFound => format!("{} has been moved or deleted", name(path)),
        _ => error.to_string(),
    })
}

/// Reads through a file that does not store its length, as browser recorders leave it.
fn measure(path: &Path) -> Result<f64, String> {
    let mut duration = 0.0;
    Task::default().run(
        ffmpeg::command("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-c", "copy", "-f", "null", "-"]),
        |seconds| duration = seconds,
    )?;
    Ok(duration)
}

fn describe(stream: &Stream) -> Video {
    let pixel_shape = ratio(&stream.sample_aspect_ratio, ':').unwrap_or(1.0);
    let mut size = (
        (stream.width as f64 * pixel_shape).round() as u32,
        stream.height,
    );
    let sideways = |s: &SideData| s.rotation.is_some_and(|r| r.rem_euclid(180.0) == 90.0);
    if stream.side_data_list.iter().any(sideways) {
        size = (size.1, size.0);
    }

    let matrix = match stream.color_space.as_str() {
        known @ ("bt709" | "smpte170m" | "bt470bg" | "bt2020nc") => known,
        // Players go by the size when a file does not say.
        _ if stream.height < 720 => "smpte170m",
        _ => "bt709",
    };

    Video {
        width: size.0,
        height: size.1,
        fps: frame_rate(&stream.avg_frame_rate, &stream.r_frame_rate),
        hdr: ["smpte2084", "arib-std-b67"].contains(&stream.color_transfer.as_str()),
        matrix: matrix.into(),
    }
}

/// The frame rate a recording aims for, from its average and its base rate.
fn frame_rate(average: &str, base: &str) -> f64 {
    const COMMON: [f64; 8] = [24.0, 25.0, 30.0, 50.0, 60.0, 120.0, 144.0, 240.0];
    // Browser recordings can leave the average out, or give the tick of their clock instead.
    let average_fps = ratio(average, '/').filter(|fps| *fps <= 240.0);
    let average_fps = average_fps.unwrap_or(60.0);
    let base_fps = ratio(base, '/').unwrap_or(average_fps);
    // Broadcast rates such as 60000/1001 are exact.
    if base.ends_with("/1001") {
        return base_fps;
    }
    // Recorders skip frames when nothing moves, which pulls the average down but not the base.
    let plausible = average_fps * 0.97..=f64::max(60.0, average_fps * 1.5);
    let fps = match plausible.contains(&base_fps) {
        true => base_fps,
        false => average_fps,
    };
    let near = |common: &f64| (fps / common - 1.0).abs() < 0.03;
    COMMON.into_iter().find(near).unwrap_or(fps)
}

fn ratio(text: &str, separator: char) -> Option<f64> {
    let (top, bottom) = text.split_once(separator)?;
    let ratio = top.parse::<f64>().ok()? / bottom.parse::<f64>().ok()?;
    (ratio.is_finite() && ratio > 0.0).then_some(ratio)
}

fn plays_natively(format: &str, video: Option<&str>, audio: Option<&str>) -> bool {
    let container = ["mp4", "webm", "mp3", "wav", "ogg", "flac"]
        .into_iter()
        .find(|name| format.split(',').any(|f| f == *name));
    let video = video.is_none_or(|codec| ["h264", "hevc", "vp8", "vp9", "av1"].contains(&codec));
    let audio = audio.is_none_or(|codec| {
        ["aac", "mp3", "opus", "vorbis", "flac"].contains(&codec)
            || (container == Some("wav") && codec.starts_with("pcm_"))
    });
    container.is_some() && video && audio
}

/// A JPEG of the frame at `time` seconds.
pub fn thumbnail(cache: &Path, path: &Path, time: f64, hdr: bool) -> Result<Vec<u8>, String> {
    let file = cached(cache, path, &format!("{time:.3}.jpg"))?;
    if let Ok(jpeg) = fs::read(&file) {
        return Ok(jpeg);
    }
    let tone = if hdr { HDR_TO_SDR } else { "" };
    let jpeg = ffmpeg::output(
        ffmpeg::command("ffmpeg")
            .args(["-v", "error", "-ss", &time.to_string(), "-i"])
            .arg(path)
            .args(["-map", "0:v:0", "-frames:v", "1"])
            .args([
                "-vf",
                &format!("scale=-2:{THUMBNAIL_HEIGHT},{tone}format=yuvj420p"),
            ])
            .args(["-q:v", "4", "-f", "mjpeg", "pipe:1"]),
    )?;
    if jpeg.is_empty() {
        return Err("There is no frame at that time".into());
    }
    fs::write(&file, &jpeg).map_err(|e| e.to_string())?;
    Ok(jpeg)
}

/// The loudest moment in each slice of the audio, from 0 to 255.
pub fn waveform(cache: &Path, path: &Path) -> Result<Vec<u8>, String> {
    const SAMPLE_RATE: usize = 8000;
    let file = cached(cache, path, "peaks")?;
    if let Ok(peaks) = fs::read(&file) {
        return Ok(peaks);
    }
    let samples = ffmpeg::output(
        ffmpeg::command("ffmpeg")
            .args(["-v", "error", "-i"])
            .arg(path)
            .args(["-map", "0:a:0", "-ac", "1", "-ar", &SAMPLE_RATE.to_string()])
            .args(["-f", "s16le", "pipe:1"]),
    )?;
    let peaks: Vec<u8> = samples
        .chunks(SAMPLE_RATE / PEAKS_PER_SECOND * 2)
        .map(|slice| {
            let loudest = slice
                .as_chunks::<2>()
                .0
                .iter()
                .map(|bytes| i16::from_le_bytes([bytes[0], bytes[1]]).unsigned_abs())
                .max();
            (loudest.unwrap_or(0) >> 7).min(255) as u8
        })
        .collect();
    fs::write(&file, &peaks).map_err(|e| e.to_string())?;
    Ok(peaks)
}

/// Makes a copy that the webview is sure to play and can move around in quickly.
pub fn light_copy(
    cache: &Path,
    path: &Path,
    task: &Task,
    on_progress: impl Fn(f64),
) -> Result<PathBuf, String> {
    let copy = cached(cache, path, "light.mp4")?;
    if copy.exists() {
        return Ok(copy);
    }
    let media = probe(path)?;
    let tone = match &media.video {
        Some(video) if video.hdr => HDR_TO_SDR,
        _ => "",
    };
    let unfinished = copy.with_extension("part");
    let made = task.run(
        ffmpeg::idle_command("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(path)
            .args(["-map", "0:v:0?", "-map", "0:a:0?"])
            .args([
                "-vf",
                &format!("scale=-2:'min(1080,ih)',{tone}format=yuv420p"),
            ])
            // A keyframe every few frames means little to decode when jumping around.
            .args([
                "-c:v",
                "libx264",
                "-preset",
                "ultrafast",
                "-crf",
                "26",
                "-g",
                "15",
            ])
            .args(["-c:a", "aac", "-b:a", "192k", "-ac", "2"])
            .args(["-movflags", "+faststart", "-f", "mp4"])
            .arg(&unfinished),
        |seconds| on_progress((seconds / media.duration).min(1.0)),
    );
    if let Err(error) = made {
        let _ = fs::remove_file(&unfinished);
        return Err(error);
    }
    fs::rename(&unfinished, &copy).map_err(|e| e.to_string())?;
    Ok(copy)
}

/// Where to keep something made from `path`. Changing the file changes the name.
fn cached(cache: &Path, path: &Path, suffix: &str) -> Result<PathBuf, String> {
    let details = look_up(path)?;
    let mut hasher = DefaultHasher::new();
    (path, details.len(), details.modified().ok()).hash(&mut hasher);
    Ok(cache.join(format!("{:016x}-{suffix}", hasher.finish())))
}

/// Deletes what is more than a week old or past the size limit, and whatever exports that were cut
/// short left behind.
pub fn clean_cache(cache: &Path) {
    let mut files = Vec::new();
    for entry in fs::read_dir(cache).into_iter().flatten().flatten() {
        match entry.metadata() {
            Ok(details) if details.is_dir() => {
                let _ = fs::remove_dir_all(entry.path());
            }
            Ok(details) => {
                let age = details.modified().ok().and_then(|made| made.elapsed().ok());
                files.push((age.unwrap_or_default(), details.len(), entry.path()));
            }
            Err(_) => {}
        }
    }
    files.sort();
    let mut total = 0;
    for (age, size, path) in files {
        total += size;
        if age > CACHE_LIFETIME || total > LARGEST_CACHE {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn works_out_the_frame_rate_a_recorder_aimed_for() {
        for (average, base, expected) in [
            ("60/1", "60/1", 60.0),
            ("60000/1001", "60000/1001", 60000.0 / 1001.0),
            ("15/1", "15/1", 15.0),
            // A game recorder that dropped frames, and a still screen that needed few.
            ("5871/100", "60/1", 60.0),
            ("12/1", "30/1", 30.0),
            // A phone, whose base rate is far above what it films at.
            ("2998/100", "120/1", 30.0),
            // Chrome's VP9 and VP8 recordings.
            ("1000/33", "1000/33", 30.0),
            ("0/0", "1000/1", 60.0),
            ("1000/1", "1000/1", 60.0),
        ] {
            assert_eq!(frame_rate(average, base), expected, "{average} {base}");
        }
    }
}
