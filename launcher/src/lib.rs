//! Standalone launcher services. No development-launcher assumptions belong here.
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
use walkdir::WalkDir;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Channel {
    #[default]
    Stable,
    Preview,
}
impl Channel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "Stable",
            Self::Preview => "Preview",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum AfterBuild {
    #[default]
    Configuration,
    Play,
    Stay,
}
impl AfterBuild {
    pub fn label(self) -> &'static str {
        match self {
            Self::Configuration => "Open Configuration",
            Self::Play => "Play directly",
            Self::Stay => "Stay in Companion",
        }
    }
    pub fn configuration(self) -> Option<bool> {
        match self {
            Self::Configuration => Some(true),
            Self::Play => Some(false),
            Self::Stay => None,
        }
    }
    pub fn for_setup(self, first_build: bool, interactive: bool) -> Self {
        if first_build && interactive {
            self
        } else {
            Self::Stay
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema: u32,
    pub source: Option<PathBuf>,
    pub keys_folder: Option<PathBuf>,
    pub base: Option<PathBuf>,
    pub update: Option<PathBuf>,
    pub dlc: Vec<PathBuf>,
    pub library: Option<PathBuf>,
    pub selected: Option<String>,
    pub game_channel: Channel,
    pub launcher_channel: Channel,
    pub save_source: Option<PathBuf>,
    pub release_version: Option<String>,
    pub package_target: String,
    pub remote_build: bool,
    pub remote_host: String,
    pub remote_root: String,
    pub remote_port: u16,
    pub remote_identity: Option<PathBuf>,
    pub working_folder: Option<PathBuf>,
    pub compiler: Option<PathBuf>,
    pub worker_runtime_folder: Option<PathBuf>,
    pub automatic_updates: bool,
    pub check_updates_on_start: bool,
    pub after_first_build: AfterBuild,
    pub update_feed: Option<String>,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            schema: 1,
            source: None,
            keys_folder: None,
            base: None,
            update: None,
            dlc: Vec::new(),
            library: None,
            selected: None,
            game_channel: Channel::Preview,
            launcher_channel: Channel::Stable,
            save_source: None,
            release_version: None,
            package_target: "linux-x64".into(),
            remote_build: false,
            remote_host: String::new(),
            remote_root: String::new(),
            remote_port: 22,
            remote_identity: None,
            working_folder: None,
            compiler: None,
            worker_runtime_folder: None,
            automatic_updates: false,
            check_updates_on_start: true,
            after_first_build: AfterBuild::default(),
            update_feed: None,
        }
    }
}
impl Settings {
    /// Restore only source choices; build, save and tool settings stay local.
    pub fn reuse_build_inputs(&mut self, build: &Build) -> Result<bool> {
        if !build.root.join("companion-inputs.json").exists() {
            return Ok(false);
        }
        let inputs: BuildInputs = read_json(&checked_file(&build.root, "companion-inputs.json")?)?;
        self.source = Some(inputs.source);
        self.keys_folder = Some(inputs.keys_folder);
        self.base = Some(inputs.base);
        self.update = Some(inputs.update);
        self.dlc = inputs.dlc;
        Ok(true)
    }
    pub fn remember_selection(&mut self, selection: &serde_json::Value) {
        let path = |key: &str| selection[key].as_str().map(PathBuf::from);
        if let (Some(base), Some(update), Some(dlc1), Some(dlc2)) =
            (path("base"), path("update"), path("dlc1"), path("dlc2"))
        {
            self.base = Some(base);
            self.update = Some(update);
            self.dlc = vec![dlc1, dlc2];
        }
    }
    pub fn load(root: &Path) -> Result<Self> {
        let path = root.join("settings.json");
        if !path.exists() {
            return Ok(Self {
                schema: 1,
                ..Self::default()
            });
        }
        let value: Self = read_json(&path)?;
        ensure!(
            value.schema == 1,
            "Settings format is not supported. Existing settings were preserved."
        );
        Ok(value)
    }
    pub fn save(&self, root: &Path) -> Result<()> {
        atomic_json(&root.join("settings.json"), self)
    }
}
#[derive(Debug, Serialize, Deserialize)]
pub struct BuildInputs {
    pub source: PathBuf,
    pub keys_folder: PathBuf,
    pub base: PathBuf,
    pub update: PathBuf,
    pub dlc: Vec<PathBuf>,
}
pub fn data_root() -> Result<PathBuf> {
    // Overrides are explicit launch arguments; personal paths never ship in binaries.
    let exe = std::env::current_exe()?;
    if exe.parent().unwrap().join("portable.flag").is_file() {
        return Ok(exe.parent().unwrap().join("companion-data"));
    }
    Ok(dirs::data_local_dir()
        .context("Cannot locate application data directory")?
        .join("SavageWindCompanion"))
}
pub fn suggested_library(data: &Path) -> PathBuf {
    // Recognize an installation containing a portable launcher; never scan drives.
    for ancestor in data.ancestors().take(8) {
        if ancestor.join("current.json").is_file() && ancestor.join("versions").is_dir() {
            return ancestor.to_path_buf();
        }
    }
    data.join("games/Savage Wind")
}
pub fn atomic_json(path: &Path, value: &impl Serialize) -> Result<()> {
    let parent = path.parent().context("Missing settings parent")?;
    fs::create_dir_all(parent)?;
    let mut out = tempfile::NamedTempFile::new_in(parent)?;
    serde_json::to_writer_pretty(&mut out, value)?;
    out.write_all(b"\n")?;
    out.as_file().sync_all()?;
    out.persist(path).map_err(|e| e.error)?;
    Ok(())
}
pub fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    let file = File::open(path)?;
    ensure!(
        file.metadata()?.len() <= 32 * 1024 * 1024,
        "Configuration is too large"
    );
    let mut data = Vec::new();
    file.take(32 * 1024 * 1024 + 1).read_to_end(&mut data)?;
    let data = data.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&data);
    Ok(serde_json::from_slice(data)?)
}
pub fn safe_relative(value: &str) -> bool {
    !value.is_empty()
        && !value.contains(['\\', ':', '\0'])
        && !value.starts_with('/')
        && value.split('/').all(|part| {
            let base = part
                .split('.')
                .next()
                .unwrap_or_default()
                .to_ascii_uppercase();
            let reserved = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL")
                || (base.len() == 4
                    && (base.starts_with("COM") || base.starts_with("LPT"))
                    && matches!(base.as_bytes()[3], b'1'..=b'9'));
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.ends_with(['.', ' '])
                && !part
                    .chars()
                    .any(|c| c.is_control() || "<>\"|?*".contains(c))
                && !reserved
        })
        && Path::new(value)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
}

pub fn linked(metadata: &fs::Metadata) -> bool {
    if metadata.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if metadata.file_attributes() & 0x400 != 0 {
            return true;
        }
    }
    false
}
pub fn checked_file(root: &Path, relative: &str) -> Result<PathBuf> {
    ensure!(safe_relative(relative), "Unsafe manifest path");
    ensure!(
        !linked(&fs::symlink_metadata(root)?),
        "Linked installation folders are not supported"
    );
    let mut path = root.to_path_buf();
    for part in relative.split('/') {
        path.push(part);
        ensure!(
            !linked(&fs::symlink_metadata(&path)?),
            "Linked files are not supported"
        );
    }
    ensure!(path.is_file(), "Expected a regular file");
    Ok(path)
}
pub fn sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 128 * 1024];
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
    }
    Ok(format!("{:x}", hash.finalize()))
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Manifest {
    pub version: String,
    pub files: BTreeMap<String, (u64, String)>,
}
#[derive(Clone, Debug)]
pub struct Build {
    pub version: String,
    pub bytes: u64,
    pub current: bool,
    pub root: PathBuf,
    pub channel: Option<String>,
}
#[derive(Debug, Deserialize, Default)]
pub struct Pointer {
    pub current: Option<String>,
    pub previous: Option<String>,
}
pub fn builds(library: &Path) -> Result<Vec<Build>> {
    let versions = library.join("versions");
    ensure!(
        !linked(&fs::symlink_metadata(library)?),
        "Linked library folders are not supported"
    );
    ensure!(
        versions.is_dir(),
        "Choose a companion installation containing a versions folder"
    );
    ensure!(
        !linked(&fs::symlink_metadata(&versions)?),
        "Linked version folders are not supported"
    );
    let pointer: Pointer = if library.join("current.json").is_file() {
        read_json(&library.join("current.json"))?
    } else {
        Pointer::default()
    };
    let mut found = Vec::new();
    for entry in fs::read_dir(&versions)? {
        let entry = entry?;
        let metadata = fs::symlink_metadata(entry.path())?;
        if linked(&metadata) || !metadata.is_dir() {
            continue;
        }
        let version = entry.file_name().to_string_lossy().into_owned();
        if version.ends_with(".partial") || !safe_relative(&version) || version.contains('/') {
            continue;
        }
        let manifest_path = entry.path().join("companion-manifest.json");
        if !manifest_path.is_file() || linked(&fs::symlink_metadata(&manifest_path)?) {
            continue;
        }
        let manifest: Manifest = read_json(&manifest_path)?;
        ensure!(
            manifest.version == version,
            "Build manifest does not match its folder"
        );
        ensure!(
            manifest.files.keys().all(|s| safe_relative(s)),
            "Build contains unsafe manifest paths"
        );
        let bytes = manifest
            .files
            .values()
            .try_fold(0u64, |a, (n, _)| a.checked_add(*n))
            .context("Invalid build size")?;
        let info_path = entry.path().join("companion-build.json");
        let info: serde_json::Value = if info_path.is_file() {
            read_json(&checked_file(&entry.path(), "companion-build.json")?)?
        } else {
            read_json(&library.join("last-setup.json")).unwrap_or(serde_json::Value::Null)
        };
        let channel = if info["version"].as_str() == Some(&version) {
            info["channel"]
                .as_str()
                .filter(|s| ["stable", "preview"].contains(s))
                .map(str::to_owned)
        } else {
            None
        };
        found.push(Build {
            current: pointer.current.as_deref() == Some(&version),
            version,
            bytes,
            root: entry.path(),
            channel,
        });
    }
    found.sort_by(|a, b| {
        b.current
            .cmp(&a.current)
            .then_with(|| b.version.cmp(&a.version))
    });
    Ok(found)
}
pub fn verify_build(build: &Build, complete: bool, cancel: &AtomicBool) -> Result<()> {
    ensure!(
        !linked(&fs::symlink_metadata(&build.root)?),
        "Linked build folder"
    );
    let manifest_path = checked_file(&build.root, "companion-manifest.json")?;
    let manifest: Manifest = read_json(&manifest_path)?;
    ensure!(manifest.version == build.version, "Build identity changed");
    let runtime = build.root.join("runtime");
    let required = [
        "savagewind.exe",
        "extracted/swgame.dll",
        "extracted/swgame.dll.id",
    ];
    for relative in &required {
        ensure!(
            manifest.files.contains_key(*relative),
            "Build is missing a required component"
        );
    }
    for (relative, (size, expected)) in &manifest.files {
        ensure!(!cancel.load(Ordering::Relaxed), "Operation cancelled");
        if !complete && !required.contains(&relative.as_str()) {
            continue;
        }
        let path = checked_file(&runtime, relative).with_context(|| {
            format!("Cannot verify {relative}. Restore or rebuild this installation.")
        })?;
        ensure!(
            fs::metadata(&path)?.len() == *size && sha256(&path)? == *expected,
            "Build verification failed for {relative}"
        );
    }
    Ok(())
}

#[derive(Clone, Debug, Default)]
pub struct Discovery {
    pub packages: Vec<PathBuf>,
    pub keys: Vec<PathBuf>,
    pub compressed: usize,
    pub truncated: bool,
}
pub fn discover(root: &Path, cancel: &AtomicBool) -> Result<Discovery> {
    ensure!(
        root.is_dir() && !linked(&fs::symlink_metadata(root)?),
        "Choose a regular source folder"
    );
    let mut result = Discovery::default();
    let mut count = 0;
    for entry in WalkDir::new(root)
        .follow_links(false)
        .max_depth(10)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'))
    {
        ensure!(!cancel.load(Ordering::Relaxed), "Scan cancelled");
        let entry = entry?;
        count += 1;
        if count > 50_000 {
            result.truncated = true;
            break;
        }
        let meta = fs::symlink_metadata(entry.path())?;
        if linked(&meta) || !meta.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_lowercase();
        let ext = entry
            .path()
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase();
        match ext.as_str() {
            "xci" | "nsp" => result.packages.push(entry.path().to_path_buf()),
            "xcz" | "nsz" => result.compressed += 1,
            _ => {}
        }
        if name == "prod.keys" || name == "title.keys" {
            result.keys.push(entry.path().to_path_buf());
        }
    }
    result.packages.sort();
    result.keys.sort();
    Ok(result)
}

#[derive(Clone, Debug, Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub prerelease: bool,
    pub draft: bool,
    pub html_url: String,
    pub assets: Vec<Asset>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Asset {
    pub name: String,
    pub browser_download_url: String,
    pub digest: Option<String>,
    pub size: u64,
}
pub fn game_release_version(release: &Release) -> Option<String> {
    if release.tag_name != "nightly" {
        semver::Version::parse(release.tag_name.trim_start_matches('v')).ok()?;
        return Some(release.tag_name.trim_start_matches('v').into());
    }
    let mut versions = release.assets.iter().filter_map(|a| {
        a.name
            .strip_prefix("SavageWind-")?
            .strip_suffix("-windows.zip")
    });
    let version = versions.next()?;
    if versions.next().is_some() || !version.contains("-nightly.") {
        return None;
    }
    semver::Version::parse(version).ok()?;
    Some(version.into())
}

pub fn reviewed_game_release_for(release: &Release, target: &str) -> bool {
    let policy: serde_json::Value =
        serde_json::from_str(include_str!("../../recipes/game-releases.json")).unwrap();
    if release.tag_name != "nightly" {
        let key = match target {
            "windows-x64" => "windows",
            "linux-x64" | "linux-arm64" => "linux",
            _ => return false,
        };
        return policy[key]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v.as_str() == Some(&release.tag_name));
    }
    let expected = &policy["nightly"]["assets"][target];
    game_release_version(release).as_deref() == policy["nightly"]["version"].as_str()
        && expected["name"].as_str().is_some_and(|name| {
            let assets: Vec<_> = release.assets.iter().filter(|a| a.name == name).collect();
            assets.len() == 1
                && expected["sha256"].as_str().is_some_and(|hash| {
                    assets[0].digest.as_deref() == Some(format!("sha256:{hash}").as_str())
                })
        })
}

pub fn select_release(releases: &[Release], channel: Channel) -> Option<Release> {
    releases
        .iter()
        .filter(|r| !r.draft && (channel == Channel::Preview || !r.prerelease))
        .filter_map(|r| {
            semver::Version::parse(r.tag_name.trim_start_matches('v'))
                .ok()
                .map(|v| (v, r))
        })
        .filter(|(v, _)| channel == Channel::Preview || v.pre.is_empty())
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| r.clone())
}
pub fn releases(cancel: &AtomicBool) -> Result<Vec<Release>> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .user_agent(concat!("SavageWindCompanion/", env!("CARGO_PKG_VERSION")))
        .build()?;
    let mut result = Vec::new();
    for page in 1..=20 {
        ensure!(!cancel.load(Ordering::Relaxed), "Update check cancelled");
        let url = format!(
            "https://api.github.com/repos/Revivedx/SavageWindRecomp/releases?per_page=100&page={page}"
        );
        let response = client.get(url).send()?.error_for_status()?;
        let mut body = Vec::new();
        response.take(16 * 1024 * 1024 + 1).read_to_end(&mut body)?;
        ensure!(
            body.len() <= 16 * 1024 * 1024,
            "Release response exceeded size limit"
        );
        let batch: Vec<Release> = serde_json::from_slice(&body)?;
        let finished = batch.len() < 100;
        result.extend(batch);
        if finished {
            return Ok(result);
        }
    }
    bail!("Release list exceeded pagination limit; no latest release was assumed")
}
pub fn tree_size(root: &Path, cancel: &AtomicBool) -> Result<u64> {
    if !root.exists() {
        return Ok(0);
    }
    ensure!(
        !linked(&fs::symlink_metadata(root)?),
        "Linked storage is not supported"
    );
    let mut size = 0u64;
    for entry in WalkDir::new(root).follow_links(false) {
        ensure!(!cancel.load(Ordering::Relaxed), "Storage scan cancelled");
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        ensure!(!linked(&meta), "Linked storage is not supported");
        if meta.is_file() {
            size = size
                .checked_add(meta.len())
                .context("Storage size overflow")?;
        }
    }
    Ok(size)
}
pub fn backup_saves(source: &Path, output: &Path, cancel: &AtomicBool) -> Result<PathBuf> {
    ensure!(source.is_dir(), "No save files folder is available");
    ensure!(
        !linked(&fs::symlink_metadata(source)?),
        "Linked save folders are not supported"
    );
    let _save_lock = save_operation_lock(source)?;
    fs::create_dir_all(output)?;
    ensure!(
        !linked(&fs::symlink_metadata(output)?),
        "Linked backup folders are not supported"
    );
    let source = source.canonicalize()?;
    let output = output.canonicalize()?;
    ensure!(
        !output.starts_with(&source),
        "Backup destination cannot be inside the save files folder"
    );
    let temporary = tempfile::NamedTempFile::new_in(&output)?;
    let mut archive = zip::ZipWriter::new(temporary.reopen()?);
    let options =
        zip::write::FileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let mut hashes = BTreeMap::new();
    for entry in WalkDir::new(&source).follow_links(false) {
        ensure!(!cancel.load(Ordering::Relaxed), "Backup cancelled");
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        ensure!(!linked(&meta), "Linked save files are not supported");
        if !meta.is_file() {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(&source)?
            .to_str()
            .context("Unsupported save filename")?
            .replace('\\', "/");
        ensure!(safe_relative(&relative), "Unsafe save filename");
        let before = sha256(entry.path())?;
        archive.start_file(&relative, options)?;
        std::io::copy(&mut File::open(entry.path())?, &mut archive)?;
        ensure!(
            sha256(entry.path())? == before,
            "Save files changed during backup; close the game and retry"
        );
        hashes.insert(relative, before);
    }
    ensure!(!hashes.is_empty(), "There are no save files to back up");
    archive.finish()?.sync_all()?;
    let mut archive = zip::ZipArchive::new(temporary.reopen()?)?;
    for (relative, expected) in hashes {
        let mut file = archive.by_name(&relative)?;
        let mut hash = Sha256::new();
        std::io::copy(&mut file, &mut hash)?;
        ensure!(
            format!("{:x}", hash.finalize()) == expected,
            "Backup verification failed"
        );
    }
    // The tempfile-generated name is unique; exclusive persistence avoids overwrites.
    let name = format!(
        "save-backup-{}.zip",
        temporary
            .path()
            .file_name()
            .unwrap()
            .to_string_lossy()
            .trim_start_matches('.')
    );
    let target = output.join(name);
    temporary.persist_noclobber(&target).map_err(|e| e.error)?;
    Ok(target)
}
#[cfg(windows)]
fn explorer_folder_path(path: &Path) -> Result<std::ffi::OsString> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    // Explorer interprets forward slashes as options. Filesystem APIs accept
    // mixed separators, so a valid save path still needs shell normalization.
    let absolute = std::path::absolute(path)?;
    let mut wide: Vec<u16> = absolute
        .as_os_str()
        .encode_wide()
        .map(|c| if c == b'/' as u16 { b'\\' as u16 } else { c })
        .collect();
    // File dialogs can return extended paths, which the shell does not accept.
    let unc: Vec<u16> = r"\\?\UNC\".encode_utf16().collect();
    let extended: Vec<u16> = r"\\?\".encode_utf16().collect();
    if wide.starts_with(&unc) {
        wide.splice(..unc.len(), [b'\\' as u16, b'\\' as u16]);
    } else if wide.starts_with(&extended) && wide.get(5) == Some(&(b':' as u16)) {
        wide.drain(..extended.len());
    }
    Ok(std::ffi::OsString::from_wide(&wide))
}

pub fn open_folder(path: &Path) -> Result<()> {
    ensure!(path.is_dir(), "Folder is not available yet");
    #[cfg(windows)]
    let mut cmd = {
        let mut cmd = std::process::Command::new("explorer.exe");
        cmd.arg(explorer_folder_path(path)?);
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut cmd = std::process::Command::new("xdg-open");
        cmd.arg(std::path::absolute(path)?);
        cmd
    };
    cmd.spawn().context("Could not open the folder")?;
    Ok(())
}

#[cfg(all(test, windows))]
mod folder_tests {
    use super::*;

    #[test]
    fn explorer_receives_native_absolute_folder_paths() {
        for (input, expected) in [
            (
                r"C:\Synthetic library 日本語\userdata/saves",
                r"C:\Synthetic library 日本語\userdata\saves",
            ),
            (
                r"\\server\library folder\userdata/saves",
                r"\\server\library folder\userdata\saves",
            ),
            (
                r"\\?\C:\Synthetic library\userdata\saves",
                r"C:\Synthetic library\userdata\saves",
            ),
            (
                r"\\?\UNC\server\library folder\userdata\saves",
                r"\\server\library folder\userdata\saves",
            ),
        ] {
            assert_eq!(
                explorer_folder_path(Path::new(input)).unwrap(),
                std::ffi::OsString::from(expected)
            );
        }
        let relative = explorer_folder_path(Path::new("userdata/saves")).unwrap();
        assert!(Path::new(&relative).is_absolute());
        assert!(relative.to_string_lossy().ends_with(r"\userdata\saves"));
    }
}
pub fn format_bytes(bytes: u64) -> String {
    let units = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024. && unit < units.len() - 1 {
        value /= 1024.;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", units[unit])
    }
}

#[cfg(windows)]
pub fn launch(build: &Build, library: &Path, configuration: bool) -> Result<std::process::Child> {
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
    let mut adapters = Vec::new();
    if let Ok(parent) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}",
    ) {
        for name in parent
            .enum_keys()
            .flatten()
            .filter(|s| s.chars().all(|c| c.is_ascii_digit()))
        {
            if let Ok(key) = parent.open_subkey(name) {
                if let (Ok(desc), Ok(driver), Ok(id)) = (
                    key.get_value::<String, _>("DriverDesc"),
                    key.get_value::<String, _>("DriverVersion"),
                    key.get_value::<String, _>("MatchingDeviceId"),
                ) {
                    adapters.push(format!("{desc}|{driver}|{id}").to_lowercase());
                }
            }
        }
    }
    adapters.sort();
    let host = std::env::var("COMPUTERNAME")
        .unwrap_or_default()
        .split('.')
        .next()
        .unwrap_or_default()
        .to_lowercase();
    let canonical = std::iter::once(host)
        .chain(adapters)
        .collect::<Vec<_>>()
        .join("\n");
    let cache_id = format!("{:x}", Sha256::digest(canonical.as_bytes()))[..16].to_owned();
    let userdata = library.join("userdata");
    let runtime = build.root.join("runtime");
    let saves = userdata.join("saves");
    let cache = userdata.join("cache").join(cache_id).join(&build.version);
    fs::create_dir_all(&saves)?;
    fs::create_dir_all(&cache)?;
    let mut cmd = std::process::Command::new(runtime.join("savagewind.exe"));
    cmd.current_dir(&runtime);
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_uppercase()
            .starts_with("SAVAGEWIND_")
            || key.to_string_lossy().eq_ignore_ascii_case("MNG_TITLE_KEYS")
        {
            cmd.env_remove(key);
        }
    }
    cmd.env("SAVAGEWIND_DATA_ROOT", &runtime)
        .env("SAVAGEWIND_SAVE_DIR", saves)
        .env("SAVAGEWIND_SETTINGS", userdata.join("savagewind.ini"))
        .env("SAVAGEWIND_CACHE_DIR", cache)
        .env("SAVAGEWIND_NO_UPDATE_CHECK", "1");
    if configuration {
        cmd.arg("--config");
    } else {
        // Prepared and verified by the Companion. Upstream's plain start may
        // open Configuration, even when the game library is ready.
        cmd.arg("--play");
    }
    cmd.spawn().context("Could not start savagewind.exe from the selected build. Check that its runtime folder is available.")
}
#[cfg(not(windows))]
pub fn launch(_: &Build, _: &Path, _: bool) -> Result<std::process::Child> {
    bail!("This build adapter launches Windows runtimes. Linux game launch is not validated yet.")
}

pub mod engine;

pub mod install;
pub mod management;
pub mod updater;

pub fn operation_lock(data: &Path) -> Result<File> {
    fs::create_dir_all(data)?;
    ensure!(
        !linked(&fs::symlink_metadata(data)?),
        "Application data cannot be linked"
    );
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(data.join(".operation.lock"))?;
    lock_file(&file).context("Another companion operation is using these files")?;
    Ok(file)
}

/// Match the game's advisory save lock so backups and removals cannot race it.
pub fn save_operation_lock(source: &Path) -> Result<File> {
    let mut name = source.as_os_str().to_os_string();
    name.push(".lock");
    let path = PathBuf::from(name);
    fs::create_dir_all(path.parent().context("Save folder has no parent")?)?;
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    lock_file(&file).context("Save files are in use. Close the game and retry")?;
    Ok(file)
}

pub fn display_version(version: &str) -> String {
    let mut label = version;
    while let Some((prefix, suffix)) = label.rsplit_once('-') {
        if suffix.len() == 12 && suffix.bytes().all(|c| c.is_ascii_hexdigit()) {
            label = prefix;
        } else {
            break;
        }
    }
    format!("v{}", label.trim_start_matches('v'))
}

/// Compare release versions without Companion's deployment fingerprint suffixes.
pub fn is_newer_game_release(installed: &str, candidate: &str) -> bool {
    let installed = display_version(installed);
    let candidate = display_version(candidate);
    match (
        semver::Version::parse(installed.trim_start_matches('v')),
        semver::Version::parse(candidate.trim_start_matches('v')),
    ) {
        (Ok(installed), Ok(candidate)) => candidate > installed,
        _ => false,
    }
}

#[cfg(test)]
mod release_version_tests {
    use super::is_newer_game_release;

    #[test]
    fn updates_require_newer_release_and_ignore_deployment_fingerprints() {
        assert!(!is_newer_game_release(
            "0.7.0-beta.1-0123456789ab",
            "v0.7.0-beta.1"
        ));
        assert!(!is_newer_game_release(
            "0.7.0-beta.1-0123456789ab-abcdef012345",
            "v0.7.0-beta.1"
        ));
        assert!(is_newer_game_release(
            "0.6.0-alpha.6-0123456789ab",
            "v0.7.0-beta.1"
        ));
        assert!(!is_newer_game_release("0.7.0-beta.1", "v0.6.0-alpha.6"));
        assert!(is_newer_game_release("0.7.0-beta.9", "v0.7.0-beta.10"));
        assert!(is_newer_game_release("0.7.0-beta.1", "v0.7.0"));
        assert!(!is_newer_game_release("unknown", "v0.7.0"));
        assert!(!is_newer_game_release("0.7.0", "unknown"));
    }
}
/// Lock the first byte, matching the worker and avoiding whole-file range limits
/// on network filesystems. Closing the file releases the operating-system lock.
pub fn lock_file(file: &std::fs::File) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LockFile(
                handle: *mut std::ffi::c_void,
                low: u32,
                high: u32,
                count: u32,
                count_high: u32,
            ) -> i32;
        }
        if unsafe { LockFile(file.as_raw_handle(), 0, 0, 1, 0) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
    #[cfg(not(windows))]
    file.try_lock().map_err(std::io::Error::from)
}
