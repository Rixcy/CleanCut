//! Runs the FFmpeg tools that ship next to the app.

use std::{
    io::{BufRead, BufReader, Read},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
};

pub const CANCELLED: &str = "Cancelled";

/// Starts building a command for `ffmpeg` or `ffprobe`. It can use every core, so it yields to the
/// interface.
pub fn command(tool: &str) -> Command {
    const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
    with_priority(tool, BELOW_NORMAL_PRIORITY_CLASS)
}

/// Also yields to other commands, so that thumbnails do not have to wait for a light copy.
pub fn idle_command(tool: &str) -> Command {
    const IDLE_PRIORITY_CLASS: u32 = 0x0000_0040;
    with_priority(tool, IDLE_PRIORITY_CLASS)
}

#[cfg_attr(not(windows), allow(unused_variables))]
fn with_priority(tool: &str, class: u32) -> Command {
    let mut command = Command::new(locate(tool));
    command.stdin(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW | class);
    }
    command
}

/// Looks beside the app, then on the PATH. Tests run from a folder further down, so debug builds
/// look in the folders above as well.
fn locate(tool: &str) -> PathBuf {
    let file = format!("{tool}{}", std::env::consts::EXE_SUFFIX);
    let levels = if cfg!(debug_assertions) { 6 } else { 1 };
    let exe = std::env::current_exe().unwrap_or_default();
    let folders = exe.ancestors().skip(1).take(levels);
    folders
        .map(|folder| folder.join(&file))
        .find(|path| path.is_file())
        .unwrap_or_else(|| file.into())
}

/// Runs a command to the end and returns its standard output.
pub fn output(command: &mut Command) -> Result<Vec<u8>, String> {
    let output = command.output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(output.stdout)
    } else {
        Err(reason(&output.stderr))
    }
}

/// A run that reports progress and can be stopped from another thread.
#[derive(Default)]
pub struct Task {
    cancelled: AtomicBool,
    child: Mutex<Option<Child>>,
}

impl Task {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Some(child) = self.child.lock().unwrap().as_mut() {
            let _ = child.kill();
        }
    }

    /// Runs `command`, calling `on_progress` with the seconds written so far.
    pub fn run(
        &self,
        command: &mut Command,
        mut on_progress: impl FnMut(f64),
    ) -> Result<(), String> {
        command
            .args(["-progress", "pipe:1", "-stats_period", "0.1", "-nostats"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let (stdout, mut stderr) = {
            // Holding the lock while spawning means `cancel` cannot miss the child.
            let mut slot = self.child.lock().unwrap();
            if self.cancelled.load(Ordering::SeqCst) {
                return Err(CANCELLED.into());
            }
            let child = slot.insert(command.spawn().map_err(|e| e.to_string())?);
            (child.stdout.take().unwrap(), child.stderr.take().unwrap())
        };

        // FFmpeg blocks once an unread pipe fills up, so both are drained at once.
        let log = thread::spawn(move || {
            let mut log = Vec::new();
            let _ = stderr.read_to_end(&mut log);
            log
        });
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(micros) = line.strip_prefix("out_time_us=")
                && let Ok(micros) = micros.parse::<f64>()
            {
                on_progress(micros / 1e6);
            }
        }

        let log = log.join().unwrap_or_default();
        let child = self.child.lock().unwrap().take();
        let status = child.unwrap().wait().map_err(|e| e.to_string())?;
        if self.cancelled.load(Ordering::SeqCst) {
            Err(CANCELLED.into())
        } else if status.success() {
            Ok(())
        } else {
            Err(reason(&log))
        }
    }
}

/// The last line FFmpeg logged, which is the one that says what went wrong.
fn reason(log: &[u8]) -> String {
    String::from_utf8_lossy(log)
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .unwrap_or("FFmpeg stopped without saying why")
        .to_owned()
}
