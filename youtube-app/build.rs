use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=rustube.ico");
    println!("cargo:rerun-if-changed=build.rs");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let ico_path = manifest_dir.join("rustube.ico");
    if !ico_path.is_file() {
        return;
    }

    let ico_escaped = ico_path.to_string_lossy().replace('\\', "/");
    let rc_content = format!(
        r#"1 ICON "{ico_escaped}"

1 VERSIONINFO
FILEVERSION 0,1,0,0
PRODUCTVERSION 0,1,0,0
FILEFLAGSMASK 0x3fL
FILEFLAGS 0x0L
FILEOS 0x40004L
FILETYPE 0x1L
FILESUBTYPE 0x0L
BEGIN
    BLOCK "StringFileInfo"
    BEGIN
        BLOCK "040904b0"
        BEGIN
            VALUE "CompanyName", "Rustube"
            VALUE "FileDescription", "Rustube"
            VALUE "FileVersion", "0.1.0"
            VALUE "InternalName", "rustube"
            VALUE "OriginalFilename", "rustube.exe"
            VALUE "ProductName", "Rustube"
            VALUE "ProductVersion", "0.1.0"
        END
    END
    BLOCK "VarFileInfo"
    BEGIN
        VALUE "Translation", 0x409, 1200
    END
END
"#
    );

    let rc_path = out_dir.join("rustube.rc");
    fs::write(&rc_path, rc_content).expect("failed to write rustube.rc");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "gnu" {
        let obj_path = out_dir.join("rustube_res.o");
        let status = Command::new("windres")
            .args([
                "-i",
                rc_path.to_str().unwrap(),
                "-O",
                "coff",
                "-o",
                obj_path.to_str().unwrap(),
            ])
            .status()
            .expect("failed to invoke windres");
        assert!(status.success(), "windres failed with status {status}");
        println!("cargo:rustc-link-arg={}", obj_path.display());
    } else if target_env == "msvc" {
        let res_path = out_dir.join("rustube.res");
        let status = Command::new("rc.exe")
            .args([
                "/nologo",
                "/fo",
                res_path.to_str().unwrap(),
                rc_path.to_str().unwrap(),
            ])
            .status()
            .expect("failed to invoke rc.exe");
        assert!(status.success(), "rc.exe failed with status {status}");
        println!("cargo:rustc-link-arg={}", res_path.display());
    }
}
