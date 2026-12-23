//! The desktop side of CleanCut: commands the interface calls.

mod ffmpeg;
mod media;

use std::{fs, path::PathBuf};

use tauri::{AppHandle, Emitter, Manager, Runtime, ipc::Response};

use crate::media::Media;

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
async fn light_copy<R: Runtime>(app: AppHandle<R>, path: PathBuf) -> Result<PathBuf, String> {
    let cache = cache(&app)?;
    background(move || {
        let progress = |done: f64| {
            let _ = app.emit("converting", (&path, done));
        };
        let copy = media::light_copy(&cache, &path, progress)?;
        allow(&app, &copy)?;
        Ok(copy)
    })
    .await
}

/// Files copied in Explorer.
#[tauri::command]
async fn copied_files() -> Vec<PathBuf> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.get().file_list())
        .unwrap_or_default()
}

/// Files the app was started with, such as from "Open with".
#[tauri::command]
fn opened_files() -> Vec<PathBuf> {
    files(std::env::args().skip(1))
}

fn files(args: impl Iterator<Item = String>) -> Vec<PathBuf> {
    args.map(PathBuf::from).filter(|p| p.is_file()).collect()
}

/// Adds everything the interface needs to an app.
pub fn setup<R: Runtime>(builder: tauri::Builder<R>) -> tauri::Builder<R> {
    builder
        .invoke_handler(tauri::generate_handler![
            open_media,
            reopen_media,
            thumbnail,
            waveform,
            light_copy,
            copied_files,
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
        let opened = files(args.into_iter().skip(1));
        let opened: Vec<_> = opened
            .iter()
            .map(|p| PathBuf::from(&folder).join(p))
            .collect();
        let _ = app.emit("opened", opened);
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    });
    setup(tauri::Builder::default().plugin(single_instance))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .run(tauri::generate_context!())
        .expect("CleanCut could not start");
}
