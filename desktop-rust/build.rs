use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

fn find_rc_exe() -> Option<PathBuf> {
    if let Ok(path) = Command::new("where").arg("rc.exe").output() {
        if path.status.success() {
            if let Some(first) = String::from_utf8_lossy(&path.stdout).lines().next() {
                let candidate = PathBuf::from(first.trim());
                if candidate.is_file() {
                    return Some(candidate);
                }
            }
        }
    }
    for kits_root in [
        r"D:\Windows Kits\10\bin",
        r"C:\Program Files (x86)\Windows Kits\10\bin",
    ] {
        let kits = Path::new(kits_root);
        let Ok(entries) = std::fs::read_dir(kits) else {
            continue;
        };
        let mut versions: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.join("x64").join("rc.exe").is_file())
            .collect();
        versions.sort();
        if let Some(v) = versions.pop() {
            return Some(v.join("x64").join("rc.exe"));
        }
    }
    None
}

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets = manifest_dir.join("assets");
    for file in ["awaken.rc", "awaken.manifest"] {
        println!("cargo:rerun-if-changed={}", assets.join(file).display());
    }
    println!(
        "cargo:rerun-if-changed={}",
        manifest_dir.join("icons/icon.ico").display()
    );

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let Some(rc) = find_rc_exe() else {
        println!("cargo:warning=rc.exe not found; skipping Windows icon/manifest embedding");
        return;
    };
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let res = out_dir.join("awaken.res");
    let status = Command::new(rc)
        .current_dir(&assets)
        .args(["/nologo", "/fo"])
        .arg(&res)
        .arg("awaken.rc")
        .status();
    match status {
        Ok(st) if st.success() => {
            println!("cargo:rustc-link-arg-bin=awaken-desktop={}", res.display());
        }
        Ok(st) => {
            println!("cargo:warning=rc.exe exited with {st}; skipping Windows resource embedding");
        }
        Err(err) => {
            println!("cargo:warning=failed running rc.exe ({err}); skipping Windows resource embedding");
        }
    }
}
