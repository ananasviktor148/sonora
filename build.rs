use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=installer/sonora.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let ico_path = manifest_dir.join("installer").join("sonora.ico");
    if !ico_path.is_file() {
        println!("cargo:warning=installer/sonora.ico not found; skipping Windows icon resource");
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=Windows SDK rc.exe not found; skipping Windows icon resource");
        return;
    };

    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let rc_path = out_dir.join("sonora.rc");
    let res_path = out_dir.join("sonora.res");

    let escaped_ico = ico_path.to_string_lossy().replace('\\', "\\\\");
    let rc_content = format!("1 ICON \"{}\"\r\n", escaped_ico);
    if let Err(e) = fs::write(&rc_path, rc_content) {
        println!("cargo:warning=Failed to write sonora.rc: {}", e);
        return;
    }

    let status = Command::new(&rc_exe)
        .arg("/nologo")
        .arg("/fo")
        .arg(&res_path)
        .arg(&rc_path)
        .status();

    match status {
        Ok(st) if st.success() && res_path.is_file() => {
            println!("cargo:rustc-link-arg-bin=hires_player={}", res_path.display());
        }
        Ok(st) => {
            println!("cargo:warning=rc.exe exited with status {}", st);
        }
        Err(e) => {
            println!("cargo:warning=Failed to run rc.exe: {}", e);
        }
    }
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(st) = Command::new("rc.exe").arg("/?").output() {
        if st.status.success() || !st.stdout.is_empty() || !st.stderr.is_empty() {
            return Some(PathBuf::from("rc.exe"));
        }
    }

    let kits_bin = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let entries = fs::read_dir(kits_bin).ok()?;
    let mut versions: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    versions.sort();
    for ver_dir in versions.into_iter().rev() {
        let candidate = ver_dir.join("x64").join("rc.exe");
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}
