//! The desktop side of CleanCut.

pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("CleanCut could not start");
}
