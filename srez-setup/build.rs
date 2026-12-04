use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets");
    println!("cargo:rerun-if-env-changed=SREZ_WINDRES");
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.contains("windows") {
        return;
    }
    let out = PathBuf::from(std::env::var_os("OUT_DIR").expect("Cargo provides OUT_DIR"));
    let assets = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("Cargo provides the project path"),
    )
    .join("assets");
    let (mut command, object) = if target.ends_with("msvc") {
        let object = out.join("setup.res");
        let mut command = Command::new("rc.exe");
        command
            .arg("/nologo")
            .arg("/fo")
            .arg(&object)
            .arg("setup.rc");
        (command, object)
    } else {
        let object = out.join("setup-resource.o");
        let exe =
            std::env::var_os("SREZ_WINDRES").unwrap_or_else(|| "x86_64-w64-mingw32-windres".into());
        let mut command = Command::new(exe);
        command
            .args(["-i", "setup.rc", "-O", "coff", "-o"])
            .arg(&object);
        (command, object)
    };
    if command
        .current_dir(assets)
        .status()
        .is_ok_and(|status| status.success())
    {
        if target.ends_with("msvc") {
            println!("cargo:rustc-link-arg-bin=srez-setup=/MANIFEST:NO");
        }
        println!("cargo:rustc-link-arg-bin=srez-setup={}", object.display());
    } else {
        println!(
            "cargo:warning=Не собран ресурс значка и манифеста. DPI настраивается при запуске."
        );
    }
}
