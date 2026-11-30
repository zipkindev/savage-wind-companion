//! Install the complete release without copying private inputs or replacing folders.
use crate::*;
use anyhow::{Result, ensure};
pub fn copy_release(source: &Path, destination: &Path, settings: &Settings) -> Result<PathBuf> {
    ensure!(
        !destination.exists(),
        "That Companion folder already exists. Choose another location or update the existing launcher."
    );
    let manifest: updater::Package = read_json(&source.join("launcher-package.json"))
        .context("Install from the complete release package, including its license files")?;
    ensure!(
        manifest.schema == 1
            && manifest.target == "windows-x64"
            && manifest.version == env!("CARGO_PKG_VERSION"),
        "Release package does not match this launcher"
    );
    ensure!(
        manifest.files.contains_key("Savage Wind Companion.exe")
            && manifest.files.contains_key("LICENSE"),
        "Release package is incomplete"
    );
    let parent = destination
        .parent()
        .context("Choose an application folder")?;
    fs::create_dir_all(parent)?;
    let stage = tempfile::tempdir_in(parent)?;
    for (name, (size, hash)) in &manifest.files {
        ensure!(
            updater::allowed_package_file(name),
            "Unexpected release file"
        );
        let source = checked_file(source, name)?;
        ensure!(
            fs::metadata(&source)?.len() == *size && sha256(&source)? == *hash,
            "Release file failed verification"
        );
        let target = stage.path().join(name);
        fs::create_dir_all(target.parent().unwrap())?;
        fs::copy(source, &target)?;
        ensure!(
            sha256(&target)? == *hash,
            "Installed file failed verification"
        );
    }
    atomic_json(&stage.path().join("launcher-package.json"), &manifest)?;
    fs::write(stage.path().join("portable.flag"), b"")?;
    let mut settings = settings.clone();
    settings.schema = 1;
    settings.save(&stage.path().join("companion-data"))?;
    fs::rename(stage.path(), destination)?;
    Ok(destination.join("Savage Wind Companion.exe"))
}
#[cfg(windows)]
pub fn shortcut(executable: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let directory = dirs::data_dir()
        .context("Start menu location unavailable")?
        .join("Microsoft/Windows/Start Menu/Programs");
    fs::create_dir_all(&directory)?;
    let target = directory.join("Savage Wind Companion.lnk");
    ensure!(
        !target.exists(),
        "An existing Start menu shortcut was preserved"
    );
    let mut script = tempfile::Builder::new().suffix(".ps1").tempfile()?;
    script.write_all(include_bytes!("../../tools/rust/Create-Shortcut.ps1"))?;
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script.path())
        .arg("-Executable")
        .arg(executable)
        .arg("-Shortcut")
        .arg(target)
        .creation_flags(0x08000000)
        .status()?;
    ensure!(status.success(), "Start menu shortcut could not be created");
    Ok(())
}
#[cfg(not(windows))]
pub fn shortcut(_: &Path) -> Result<()> {
    anyhow::bail!("Start menu shortcuts are available on Windows")
}
