use std::env;
use std::path::PathBuf;
use std::process::Command;

fn find_rc_exe() -> Option<PathBuf> {
    let candidates = [
        r"C:\Program Files (x86)\Windows Kits\10\bin\10.0.26100.0\x64\rc.exe",
        r"C:\Program Files (x86)\Windows Kits\10\bin\10.0.22621.0\x64\rc.exe",
    ];
    for c in candidates {
        let p = PathBuf::from(c);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

fn main() {
    println!("cargo:rerun-if-changed=res/flick.rc");
    println!("cargo:rerun-if-changed=res/flick.manifest");
    println!("cargo:rerun-if-changed=../brandkit/flick.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let ico = PathBuf::from("../brandkit/flick.ico");
    let rc_file = PathBuf::from("res/flick.rc");
    if !ico.is_file() || !rc_file.is_file() {
        println!("cargo:warning=FLICK icon or rc file missing; skipping resource embedding");
        return;
    }

    let Some(rc_exe) = find_rc_exe() else {
        println!("cargo:warning=Windows SDK rc.exe not found; skipping resource embedding");
        return;
    };

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR missing"));
    let res_out = out_dir.join("flick.res");

    let status = Command::new(&rc_exe)
        .args(["/nologo", "/fo"])
        .arg(&res_out)
        .arg(&rc_file)
        .status();

    match status {
        Ok(s) if s.success() => {
            println!("cargo:rustc-link-arg-bins={}", res_out.display());
        }
        Ok(s) => {
            panic!("rc.exe failed with status: {s}");
        }
        Err(e) => {
            panic!("failed to execute rc.exe: {e}");
        }
    }
}
