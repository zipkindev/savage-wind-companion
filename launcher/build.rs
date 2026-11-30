use std::{env, fs, path::PathBuf};
fn main() {
    windows_icon();
    println!("cargo:rerun-if-env-changed=SWC_FONT_DIR");
    let mut fonts = String::new();
    for (name, file) in [
        ("FONT_REGULAR", "SourceSans3-Regular.ttf"),
        ("FONT_SEMIBOLD", "SourceSans3-Semibold.ttf"),
    ] {
        if let Some(root) = env::var_os("SWC_FONT_DIR") {
            let path = PathBuf::from(root).join(file);
            println!("cargo:rerun-if-changed={}", path.display());
            fonts.push_str(&format!(
                "pub const {name}: Option<&[u8]>=Some(include_bytes!({path:?}));\n"
            ));
        } else {
            fonts.push_str(&format!("pub const {name}: Option<&[u8]>=None;\n"));
        }
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("fonts.rs"),
        fonts,
    )
    .unwrap();
    println!("cargo:rerun-if-env-changed=SWC_EXTRACTOR_BUNDLE");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("extractor.rs");
    let text = if let Some(path) = env::var_os("SWC_EXTRACTOR_BUNDLE") {
        println!("cargo:rerun-if-changed={}", PathBuf::from(&path).display());
        format!(
            "pub const EXTRACTOR: Option<&[u8]> = Some(include_bytes!({:?}));",
            PathBuf::from(path)
        )
    } else {
        "pub const EXTRACTOR: Option<&[u8]> = None;".into()
    };
    fs::write(out, text).unwrap();
}

fn windows_icon() {
    println!("cargo:rerun-if-changed=assets/app-icon.ico");
    println!("cargo:rerun-if-changed=assets/app-icon.rc");
    println!("cargo:rerun-if-env-changed=RC");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let msvc = env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc");
    let resource = out.join(if msvc { "app-icon.res" } else { "app-icon.o" });
    let compiler = env::var_os("RC").unwrap_or_else(|| {
        if msvc {
            "rc.exe".into()
        } else if env::var("HOST").unwrap().contains("windows") {
            "windres".into()
        } else {
            let arch = env::var("CARGO_CFG_TARGET_ARCH").unwrap();
            format!(
                "{}-w64-mingw32-windres",
                if arch == "x86" { "i686" } else { &arch }
            )
            .into()
        }
    });
    let mut command = std::process::Command::new(compiler);
    command.current_dir(root.join("assets"));
    if msvc {
        command
            .arg("/nologo")
            .arg("/fo")
            .arg(&resource)
            .arg("app-icon.rc");
    } else {
        command
            .args(["--input", "app-icon.rc", "--output-format=coff", "--output"])
            .arg(&resource);
    }
    let status = command
        .status()
        .expect("Windows resource compiler is required (set RC if it is not on PATH)");
    assert!(
        status.success(),
        "Windows application icon resource compilation failed"
    );
    println!(
        "cargo:rustc-link-arg-bin=savage-wind-companion={}",
        resource.display()
    );
}
