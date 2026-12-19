use std::{env, fs, path::PathBuf};

fn main() {
    ensure_sidecar_is_staged();
    tauri_build::build()
}

/// `tauri-build` verifies `externalBin` files while this crate compiles. If the
/// release sidecar was produced but staged under a different triple suffix, copy
/// it to the exact name Cargo is asking for before Tauri validates the config.
fn ensure_sidecar_is_staged() {
    let Ok(target) = env::var("TARGET") else {
        return;
    };

    let Ok(manifest_dir_raw) = env::var("CARGO_MANIFEST_DIR") else {
        return;
    };
    let manifest_dir = PathBuf::from(manifest_dir_raw);

    let ext = if target.contains("windows") { ".exe" } else { "" };
    let binaries_dir = manifest_dir.join("binaries");
    let destination = binaries_dir.join(format!("qf-server-{target}{ext}"));
    if destination.exists() {
        return;
    }

    let mut sources = Vec::new();
    if let Ok(hint) = fs::read_to_string(binaries_dir.join(".sidecar-source")) {
        let hint = PathBuf::from(hint.trim());
        if hint.is_file() {
            sources.push(hint);
        }
    }

    let repo_root = manifest_dir.join("../../..");
    let mut target_dirs = Vec::new();
    if let Ok(dir) = env::var("CARGO_TARGET_DIR") {
        target_dirs.push(PathBuf::from(dir));
    }
    target_dirs.push(repo_root.join("target"));
    target_dirs.push(manifest_dir.join("target"));

    for target_dir in target_dirs {
        sources.push(target_dir.join("release").join(format!("qf-server{ext}")));
    }

    for source in sources {
        if !source.is_file() {
            continue;
        }
        if fs::create_dir_all(&binaries_dir).is_err() {
            continue;
        }
        match fs::copy(&source, &destination) {
            Ok(_) => {
                println!("cargo:warning=Staged qf-server sidecar from {}", source.display());
                return;
            }
            Err(error) => {
                println!(
                    "cargo:warning=Could not stage qf-server sidecar from {}: {}",
                    source.display(),
                    error
                );
            }
        }
    }
}
