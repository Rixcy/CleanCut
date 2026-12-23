//! The desktop side of CleanCut: commands the interface calls.

mod export;
mod ffmpeg;
mod media;

use std::{
    collections::HashMap,
    fs, mem,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Emitter, Manager, Runtime, State, ipc::Response};

use crate::{export::Exported, ffmpeg::Task, media::Media};

/// Long FFmpeg runs in progress. Exports go by the id the interface gave them, copies by their path.
#[derive(Default)]
struct Tasks(Mutex<HashMap<String, Arc<Task>>>);

impl Tasks {
    /// Runs slow work that can be stopped by its `id`.
    async fn run<T: Send + 'static>(
        &self,
        id: String,
        work: impl FnOnce(&Task) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let task = Arc::new(Task::default());
        self.0.lock().unwrap().insert(id.clone(), task.clone());
        let result = background(move || work(&task)).await;
        self.0.lock().unwrap().remove(&id);
        result
    }

    /// Stops everything, and waits a moment while unfinished files are deleted.
    fn stop(&self) {
        for task in self.0.lock().unwrap().values() {
            task.cancel();
        }
        let deadline = Instant::now() + Duration::from_secs(3);
        while !self.0.lock().unwrap().is_empty() && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Files from Explorer that the interface has yet to collect. They can arrive before it has loaded.
struct Opened(Mutex<Vec<PathBuf>>);

/// Runs slow work away from the threads that keep the interface responsive.
async fn background<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|e| e.to_string())?
}

fn cache<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let folder = app.path().app_cache_dir().map_err(|e| e.to_string())?;
    let folder = folder.join("media");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    Ok(folder)
}

/// Reads a file's details and lets the webview play it.
#[tauri::command]
async fn open_media<R: Runtime>(app: AppHandle<R>, path: PathBuf) -> Result<Media, String> {
    background(move || {
        let media = media::probe(&path)?;
        allow(&app, &path)?;
        Ok(media)
    })
    .await
}

/// Lets the webview play files from the last session. Returns the ones that are gone.
#[tauri::command]
async fn reopen_media<R: Runtime>(
    app: AppHandle<R>,
    paths: Vec<PathBuf>,
) -> Result<Vec<PathBuf>, String> {
    background(move || {
        let (found, missing): (Vec<_>, Vec<_>) = paths.into_iter().partition(|p| p.is_file());
        found.iter().try_for_each(|path| allow(&app, path))?;
        Ok(missing)
    })
    .await
}

fn allow<R: Runtime>(app: &AppHandle<R>, path: &PathBuf) -> Result<(), String> {
    app.asset_protocol_scope()
        .allow_file(path)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn thumbnail<R: Runtime>(
    app: AppHandle<R>,
    path: PathBuf,
    time: f64,
    hdr: bool,
) -> Result<Response, String> {
    let cache = cache(&app)?;
    background(move || media::thumbnail(&cache, &path, time, hdr).map(Response::new)).await
}

#[tauri::command]
async fn waveform<R: Runtime>(app: AppHandle<R>, path: PathBuf) -> Result<Response, String> {
    let cache = cache(&app)?;
    background(move || media::waveform(&cache, &path).map(Response::new)).await
}

/// Makes a copy of a file that is easier to play, reporting progress along the way.
#[tauri::command]
async fn light_copy<R: Runtime>(
    app: AppHandle<R>,
    tasks: State<'_, Tasks>,
    path: PathBuf,
) -> Result<PathBuf, String> {
    let cache = cache(&app)?;
    let id = path.display().to_string();
    let work = move |task: &Task| {
        let progress = |done: f64| {
            let _ = app.emit("converting", (&path, done));
        };
        let copy = media::light_copy(&cache, &path, task, progress)?;
        allow(&app, &copy)?;
        Ok(copy)
    };
    tasks.run(id, work).await
}

#[tauri::command]
async fn export<R: Runtime>(
    app: AppHandle<R>,
    tasks: State<'_, Tasks>,
    job: export::Job,
) -> Result<Exported, String> {
    let id = job.id.clone();
    let scratch = cache(&app)?.join(&id);
    let work = move |task: &Task| {
        let progress = |done: f64| {
            let _ = app.emit("exporting", (&job.id, done));
        };
        export::export(&job, task, &scratch, progress)
    };
    tasks.run(id, work).await
}

#[tauri::command]
fn cancel_export(tasks: State<'_, Tasks>, id: String) {
    if let Some(task) = tasks.0.lock().unwrap().get(&id) {
        task.cancel();
    }
}

/// Files copied in Explorer.
#[tauri::command]
async fn copied_files() -> Vec<PathBuf> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.get().file_list())
        .unwrap_or_default()
}

/// Copies a file, ready to paste into Explorer or a chat.
#[tauri::command]
async fn copy_file(path: PathBuf) -> Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set().file_list(&[path]))
        .map_err(|e| e.to_string())
}

/// Files opened since the last call, such as with "Open with".
#[tauri::command]
fn opened_files(opened: State<'_, Opened>) -> Vec<PathBuf> {
    mem::take(&mut opened.0.lock().unwrap())
}

/// The files among the arguments of an app that was started in `folder`.
fn files(args: impl IntoIterator<Item = String>, folder: &Path) -> Vec<PathBuf> {
    let paths = args.into_iter().skip(1).map(|arg| folder.join(arg));
    paths.filter(|path| path.is_file()).collect()
}

/// Adds everything the interface needs to an app.
pub fn setup<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    let folder = std::env::current_dir().unwrap_or_default();
    let opened = files(std::env::args(), &folder);
    builder
        .manage(Tasks::default())
        .manage(Opened(Mutex::new(opened)))
        .invoke_handler(tauri::generate_handler![
            open_media,
            reopen_media,
            thumbnail,
            waveform,
            light_copy,
            export,
            cancel_export,
            copied_files,
            copy_file,
            opened_files,
        ])
        .setup(|app| {
            let cache = cache(app.handle())?;
            std::thread::spawn(move || media::clean_cache(&cache));
            Ok(())
        })
}

pub fn run() {
    let single_instance = tauri_plugin_single_instance::init(|app, args, folder| {
        let more = files(args, Path::new(&folder));
        app.state::<Opened>().0.lock().unwrap().extend(more);
        let _ = app.emit("opened", ());
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    });
    setup(tauri::Builder::default().plugin(single_instance))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .build(tauri::generate_context!())
        .expect("CleanCut could not start")
        .run(|app, event| {
            // FFmpeg outlives the app unless it is told to stop.
            if let tauri::RunEvent::Exit = event {
                app.state::<Tasks>().stop();
            }
        });
}
