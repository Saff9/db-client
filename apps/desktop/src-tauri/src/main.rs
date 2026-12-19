#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::fs;
use std::net::TcpListener;
use std::sync::Mutex;

use tauri::{Manager, RunEvent, State};
use tauri_plugin_shell::{process::CommandEvent, ShellExt};

/// Port chosen for this app instance. The frontend reads this through IPC so it
/// can talk to the embedded server even when the packaged webview has no dev proxy.
struct BackendState {
    port: Mutex<u16>,
}

/// Keep the sidecar alive for as long as the app is running.
struct SidecarChild(Mutex<Option<tauri_plugin_shell::process::CommandChild>>);

#[tauri::command]
fn qf_api_base(state: State<'_, BackendState>) -> String {
    let port = *state.port.lock().unwrap_or_else(|e| e.into_inner());
    format!("http://127.0.0.1:{port}/api")
}

fn reserve_port() -> std::io::Result<u16> {
    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let port = listener.local_addr()?.port();
    drop(listener);
    Ok(port)
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .manage(BackendState {
            port: Mutex::new(0),
        })
        .invoke_handler(tauri::generate_handler![qf_api_base])
        .setup(|app| {
            let port = reserve_port()?;
            *app.state::<BackendState>()
                .port
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = port;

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
        })
        .build(tauri::generate_context!())
        .expect("error while building QueryForge");

    app.run(|app, event| {
        if let RunEvent::ExitRequested { .. } = event {
            if let Some(child) = app
                .state::<SidecarChild>()
                .0
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .take()
            {
                let _ = child.kill();
            }
        }
    });
}
