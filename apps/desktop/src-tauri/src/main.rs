#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

// Desktop shell: the Tauri webview loads the QueryForge frontend.
// For local development, run `qf-server` (port 8787) and `vite dev` (port 5173).
// Packaged builds bundle the web frontend; wiring the Rust server as a managed
// sidecar is tracked in docs/ROADMAP.md (Phase 5).

fn main() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running QueryForge");
}
