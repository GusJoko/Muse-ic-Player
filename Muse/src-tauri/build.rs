use std::path::{Path, PathBuf};

fn copy_dll_if_needed(src: &Path, dst: &Path) {
    if !src.is_file() {
        return;
    }
    let needs_copy = match (src.metadata(), dst.metadata()) {
        (Ok(s), Ok(d)) => s.len() != d.len(),
        (Ok(_), Err(_)) => true,
        _ => false,
    };
    if needs_copy {
        if let Some(parent) = dst.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(err) = std::fs::copy(src, dst) {
            println!(
                "cargo:warning=Could not copy libmpv-2.dll to {}: {err}",
                dst.display()
            );
        }
    }
}

fn find_mpv_lib_dir(manifest_dir: &Path) -> Option<PathBuf> {
    let candidates = [
        manifest_dir.join("resources"),
        manifest_dir.to_path_buf(),
        std::env::var_os("TEMP")
            .map(PathBuf::from)
            .unwrap_or_default()
            .join("mpv-dev"),
    ];
    candidates
        .into_iter()
        .find(|dir| dir.join("mpv.lib").is_file())
}

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let dll_src = manifest_dir.join("resources").join("libmpv-2.dll");
    println!("cargo:rerun-if-changed=resources/libmpv-2.dll");

    // Link against mpv.lib automatically when present in resources/ or %TEMP%/mpv-dev.
    if let Some(lib_dir) = find_mpv_lib_dir(&manifest_dir) {
        println!("cargo:rustc-link-search=native={}", lib_dir.display());
    }

    // Keep libmpv-2.dll next to the compiled dev/release binary so `cargo run` works without PATH edits.
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        let out_path = PathBuf::from(out_dir);
        if let Some(profile_dir) = out_path.ancestors().nth(3) {
            copy_dll_if_needed(&dll_src, &profile_dir.join("libmpv-2.dll"));
            copy_dll_if_needed(&dll_src, &profile_dir.join("deps").join("libmpv-2.dll"));
        }
    }

    tauri_build::build();
}
