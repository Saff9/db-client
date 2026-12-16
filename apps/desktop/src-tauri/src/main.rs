#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Desktop shell: the Tauri webview loads the QueryForge frontend.
// For local development, run `qf-server` (port 8787) and `vite dev` (port 5173).
// For production, the server serves the built frontend and the desktop app points to it.
// The server binary is bundled/sidecar in packaged builds (see tauri.conf.json).

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running QueryForge");
}
