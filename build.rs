// Embeds the app icon into the Windows .exe (Explorer / taskbar). Silently skipped if no resource compiler is found.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=ludo.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let env_kind = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if env_kind == "gnu" {
        for tool in ["x86_64-w64-mingw32-windres", "windres"] {
            let obj = out.join("ludo_res.o");
            if Command::new(tool)
                .args(["ludo.rc", "-O", "coff", "-o"])
                .arg(&obj)
                .status()
                .map_or(false, |s| s.success())
            {
                println!("cargo:rustc-link-arg={}", obj.display());
                return;
            }
        }
    } else {
        for tool in ["rc.exe", "rc"] {
            let res = out.join("ludo.res");
            if Command::new(tool)
                .arg("/nologo")
                .arg(format!("/fo{}", res.display()))
                .arg("ludo.rc")
                .status()
                .map_or(false, |s| s.success())
            {
                println!("cargo:rustc-link-arg={}", res.display());
                return;
            }
        }
    }
}
