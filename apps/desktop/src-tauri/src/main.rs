#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_os = "android"))]
use std::fs;
#[cfg(not(target_os = "android"))]
use std::net::TcpListener;
#[cfg(not(target_os = "android"))]
use std::sync::Mutex;

use tauri::Manager;
#[cfg(not(target_os = "android"))]
use tauri::{RunEvent, State};
#[cfg(not(target_os = "android"))]
use tauri_plugin_shell::{process::CommandEvent, ShellExt};

/// Mobile builds cannot execute the desktop sidecar. They connect to a
/// self-hosted qf-server supplied at build time (or entered in Settings).
/// Default maps to host loopback from the Android emulator.
#[cfg(target_os = "android")]
#[tauri::command]
fn qf_api_base() -> String {
    option_env!("QF_MOBILE_API_BASE")
        .unwrap_or("http://10.0.2.2:8787/api")
        .to_string()
}

/// Desktop reads the OS-reserved port of the managed sidecar through IPC.
#[cfg(not(target_os = "android"))]
#[tauri::command]
fn qf_api_base(state: State<'_, BackendState>) -> String {
    let port = *state.port.lock().unwrap_or_else(|e| e.into_inner());
    format!("http://127.0.0.1:{port}/api")
}

#[cfg(not(target_os = "android"))]
struct BackendState {
    port: Mutex<u16>,
}

#[cfg(not(target_os = "android"))]
struct SidecarChild(Mutex<Option<tauri_plugin_shell::process::CommandChild>>);

#[cfg(not(target_os = "android"))]
fn reserve_port() -> std::io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    drop(listener);
    Ok(port)
}

#[cfg(not(target_os = "android"))]
fn setup_desktop(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let port = reserve_port()?;
    app.manage(BackendState { port: Mutex::new(port) });

    let data_dir = app.path().app_data_dir()?.join("data");
    fs::create_dir_all(&data_dir)?;

    let sidecar = app.shell().sidecar("qf-server")?;
    let (mut events, child) = sidecar
        .env("HOST", "127.0.0.1")
        .env("PORT", port.to_string())
        .env("QUERYFORGE_DATA_DIR", data_dir.to_string_lossy().as_ref())
        .spawn()?;

    app.manage(SidecarChild(Mutex::new(Some(child))));

    tauri::async_runtime::spawn(async move {
        while let Some(event) = events.recv().await {
            match event {
                CommandEvent::Stdout(bytes) => {
                    println!("[qf-server] {}", String::from_utf8_lossy(&bytes).trim_end());
                }
                CommandEvent::Stderr(bytes) => {
                    eprintln!("[qf-server] {}", String::from_utf8_lossy(&bytes).trim_end());
                }
                CommandEvent::Terminated(payload) => {
                    eprintln!("[qf-server] exited: {payload:?}");
                }
                _ => {}
            }
        }
    });
    Ok(())
}

#[cfg(not(target_os = "android"))]
fn kill_sidecar(app: &tauri::AppHandle) {
    if let Some(state) = app.try_state::<SidecarChild>() {
        if let Some(child) = state.0.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = child.kill();
        }
    }
}

fn main() {
    let mut builder = tauri::Builder::default();
    #[cfg(not(target_os = "android"))]
    {
        builder = builder.plugin(tauri_plugin_shell::init());
    }
    let app = builder
        .invoke_handler(tauri::generate_handler![qf_api_base])
        .setup(|app| {
            #[cfg(not(target_os = "android"))]
            setup_desktop(app)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building QueryForge");

    #[cfg(not(target_os = "android"))]
    app.run(|app, event| {
        if let RunEvent::ExitRequested { .. } = event {
            kill_sidecar(&app);
        }
    });

    #[cfg(target_os = "android")]
    app.run(|_app, _event| {});
}
