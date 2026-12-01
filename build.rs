use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");

    if env::var_os("CARGO_FEATURE_STEAM").is_none() {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    // OUT_DIR is typically target/<profile>/build/<crate>-<hash>/out -> go up 3 levels to target/<profile>
    let Some(profile_dir) = out_dir.ancestors().nth(3) else {
        return;
    };
    let build_dir = profile_dir.join("build");
    let lib_name = if cfg!(target_os = "windows") {
        "steam_api64.dll"
    } else if cfg!(target_os = "macos") {
        "libsteam_api.dylib"
    } else {
        "libsteam_api.so"
    };

    if let Some(src) = find_steam_lib(&build_dir, lib_name) {
        let dst = profile_dir.join(lib_name);
        if !dst.exists() {
            let _ = fs::copy(&src, &dst);
        }
    }
}

fn find_steam_lib(build_dir: &Path, lib_name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(build_dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with("steamworks-sys-") {
            let cand = entry.path().join("out").join(lib_name);
            if cand.exists() {
                return Some(cand);
            }
        }
    }
    None
}
