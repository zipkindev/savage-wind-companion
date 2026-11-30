//! Launcher updates are independent from game releases and preserve local data.
use crate::*;
use anyhow::Context;
use anyhow::{Result, ensure};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Update {
    pub version: String,
    pub target: String,
    pub url: String,
    pub sha256: String,
}
#[derive(Deserialize)]
struct Feed {
    schema: u32,
    releases: Vec<Update>,
}
pub const RELEASES_API: &str =
    "https://api.github.com/repos/zipkindev/savage-wind-companion/releases";

#[derive(Clone, Debug, Deserialize)]
pub struct PublishedRelease {
    pub tag_name: String,
    pub draft: bool,
    pub prerelease: bool,
    pub published_at: Option<String>,
    pub assets: Vec<Asset>,
}

/// Resolve public releases without downloading or installing anything.
pub fn select_published(releases: &[PublishedRelease], channel: Channel) -> Result<Option<Update>> {
    let current = semver::Version::parse(env!("CARGO_PKG_VERSION"))?;
    let selected = releases
        .iter()
        .filter(|r| !r.draft && r.published_at.is_some())
        .filter_map(|r| {
            let version = semver::Version::parse(r.tag_name.trim_start_matches('v')).ok()?;
            let assets: Vec<_> = r
                .assets
                .iter()
                .filter(|a| {
                    matches!(
                        a.name.as_str(),
                        "Savage-Wind-Companion-preview-windows-x64.zip"
                            | "Savage-Wind-Companion-windows-x64.zip"
                    )
                })
                .collect();
            (version > current
                && !assets.is_empty()
                && (channel == Channel::Preview || (!r.prerelease && version.pre.is_empty())))
            .then_some((version, assets))
        })
        .max_by(|a, b| a.0.cmp(&b.0));
    let Some((version, assets)) = selected else {
        return Ok(None);
    };
    ensure!(
        assets.len() == 1,
        "Companion release has ambiguous Windows packages"
    );
    let asset = assets[0];
    let hash = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|hash| hash.len() == 64 && hash.bytes().all(|c| c.is_ascii_hexdigit()))
        .context("Companion update has no published SHA-256 digest")?;
    ensure!(
        asset.browser_download_url.starts_with("https://"),
        "Companion update requires HTTPS"
    );
    ensure!(
        asset.size > 0 && asset.size <= 256 * 1024 * 1024,
        "Companion update exceeds its size limit"
    );
    Ok(Some(Update {
        version: version.to_string(),
        target: "windows-x64".into(),
        url: asset.browser_download_url.clone(),
        sha256: hash.to_lowercase(),
    }))
}

pub fn check_updates(feed: Option<&str>, channel: Channel) -> Result<Option<Update>> {
    if let Some(url) = feed {
        return check_feed(url, channel);
    }
    let client = reqwest::blocking::Client::builder()
        .user_agent(concat!("SavageWindCompanion/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .build()?;
    let mut releases = Vec::new();
    for page in 1..=10 {
        let response = client.get(format!("{RELEASES_API}?per_page=100&page={page}"))
            .header("Accept", "application/vnd.github+json").send()?.error_for_status()
            .context("Companion releases are unavailable; the repository and release assets must be public")?;
        ensure!(
            response.url().scheme() == "https",
            "Insecure Companion release redirect rejected"
        );
        let mut bytes = Vec::new();
        response.take(4 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
        ensure!(
            bytes.len() <= 4 * 1024 * 1024,
            "Companion release response is too large"
        );
        let page: Vec<PublishedRelease> = serde_json::from_slice(&bytes)?;
        let complete = page.len() < 100;
        releases.extend(page);
        if complete {
            return select_published(&releases, channel);
        }
    }
    anyhow::bail!("Companion release pagination exceeded its limit")
}

pub fn allowed_package_file(name: &str) -> bool {
    safe_relative(name)
        && !name
            .split('/')
            .any(|p| p.eq_ignore_ascii_case("companion-data"))
        && ([
            "Savage Wind Companion.exe",
            "portable.flag",
            "README.txt",
            "LICENSE",
            "THIRD_PARTY_NOTICES.md",
            "CREDITS.md",
            "PRIVACY.md",
            "USAGE.md",
            "Targets-and-Steam-Deck.md",
        ]
        .contains(&name)
            || name.starts_with("dependency-licenses/"))
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Package {
    pub schema: u32,
    pub version: String,
    pub target: String,
    pub files: BTreeMap<String, (u64, String)>,
}
pub fn check_feed(url: &str, channel: Channel) -> Result<Option<Update>> {
    ensure!(
        url.starts_with("https://"),
        "Launcher release feed requires HTTPS"
    );
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .build()?;
    let response = client.get(url).send()?.error_for_status()?;
    ensure!(
        response.url().scheme() == "https",
        "Insecure update redirect rejected"
    );
    let mut bytes = Vec::new();
    response.take(1024 * 1024 + 1).read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= 1024 * 1024, "Release feed is too large");
    let feed: Feed = serde_json::from_slice(&bytes)?;
    ensure!(feed.schema == 1, "Unsupported release feed");
    let current = semver::Version::parse(env!("CARGO_PKG_VERSION"))?;
    Ok(feed
        .releases
        .into_iter()
        .filter_map(|r| {
            let version = semver::Version::parse(r.version.trim_start_matches('v')).ok()?;
            (version > current
                && r.target == "windows-x64"
                && (channel == Channel::Preview || version.pre.is_empty()))
            .then_some((version, r))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(_, r)| r))
}
pub fn download(update: &Update, data: &Path) -> Result<PathBuf> {
    ensure!(
        update.url.starts_with("https://"),
        "Launcher downloads require HTTPS"
    );
    ensure!(
        update.sha256.len() == 64 && update.sha256.bytes().all(|c| c.is_ascii_hexdigit()),
        "Release has no valid checksum"
    );
    let destination = data.join("downloads");
    fs::create_dir_all(&destination)?;
    let mut file = tempfile::NamedTempFile::new_in(&destination)?;
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(600))
        .build()?;
    let response = client.get(&update.url).send()?.error_for_status()?;
    ensure!(
        response.url().scheme() == "https",
        "Insecure update redirect rejected"
    );
    let count = std::io::copy(&mut response.take(256 * 1024 * 1024 + 1), &mut file)?;
    ensure!(
        count <= 256 * 1024 * 1024,
        "Launcher package exceeds size limit"
    );
    ensure!(
        sha256(file.path())?.eq_ignore_ascii_case(&update.sha256),
        "Launcher package checksum mismatch"
    );
    let path = destination.join(format!("launcher-{}.zip", update.sha256));
    file.persist(&path).map_err(|e| e.error)?;
    Ok(path)
}
pub fn stage(package: &Path, data: &Path) -> Result<(PathBuf, Package)> {
    ensure!(
        fs::metadata(package)?.len() <= 256 * 1024 * 1024,
        "Launcher package exceeds size limit"
    );
    let updates = data.join("launcher-updates");
    fs::create_dir_all(&updates)?;
    let temporary = tempfile::tempdir_in(&updates)?;
    engine::unpack_zip(&fs::read(package)?, temporary.path())?;
    let manifest: Package = read_json(&temporary.path().join("launcher-package.json"))?;
    ensure!(
        manifest.schema == 1 && manifest.target == "windows-x64",
        "Unsupported launcher update target"
    );
    let version = semver::Version::parse(manifest.version.trim_start_matches('v'))?;
    ensure!(
        version > semver::Version::parse(env!("CARGO_PKG_VERSION"))?,
        "Select a newer launcher package"
    );
    ensure!(
        manifest.files.contains_key("Savage Wind Companion.exe"),
        "Launcher executable is missing"
    );
    for (name, (size, hash)) in &manifest.files {
        ensure!(
            allowed_package_file(name),
            "Unexpected launcher package file"
        );
        ensure!(
            safe_relative(name)
                && !name
                    .split('/')
                    .any(|p| p.eq_ignore_ascii_case("companion-data"))
                && name != "launcher-package.json",
            "Update cannot contain local settings or save files"
        );
        let path = checked_file(temporary.path(), name)?;
        ensure!(
            fs::metadata(&path)?.len() == *size && sha256(&path)? == *hash,
            "Launcher update file failed verification"
        );
    }
    let actual = WalkDir::new(temporary.path())
        .into_iter()
        .collect::<std::result::Result<Vec<_>, _>>()?;
    ensure!(
        actual.iter().filter(|e| e.file_type().is_file()).count() == manifest.files.len() + 1,
        "Update contains unlisted files"
    );
    let target = updates.join(format!("{}-{}", version, &sha256(package)?[..12]));
    if target.exists() {
        let existing: Package = read_json(&checked_file(&target, "launcher-package.json")?)?;
        ensure!(
            existing == manifest,
            "Existing staged update metadata changed"
        );
        for (name, (size, hash)) in &manifest.files {
            let path = checked_file(&target, name)?;
            ensure!(
                fs::metadata(&path)?.len() == *size && sha256(&path)? == *hash,
                "Existing staged update failed verification"
            );
        }
        return Ok((target, manifest));
    }
    fs::rename(temporary.path(), &target)?;
    Ok((target, manifest))
}
#[cfg(windows)]
pub fn apply(stage: &Path, manifest: &Package, data: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let executable = std::env::current_exe()?;
    let destination = executable.parent().context("Missing application folder")?;
    ensure!(
        executable
            .file_name()
            .is_some_and(|n| n == "Savage Wind Companion.exe"),
        "Install the named release executable before updating"
    );
    let config = stage.join("apply.json");
    let metadata_path = checked_file(stage, "launcher-package.json")?;
    let staged: Package = read_json(&metadata_path)?;
    ensure!(staged == *manifest, "Staged update metadata changed");
    let mut files = manifest.files.clone();
    files.insert(
        "launcher-package.json".into(),
        (fs::metadata(&metadata_path)?.len(), sha256(&metadata_path)?),
    );
    for name in manifest.files.keys() {
        let mut path = destination.to_path_buf();
        ensure!(
            !linked(&fs::symlink_metadata(&path)?),
            "Application folder is linked"
        );
        for component in Path::new(name).components() {
            path.push(component);
            if path.exists() {
                ensure!(
                    !linked(&fs::symlink_metadata(&path)?),
                    "Update destination contains a link"
                );
            }
        }
    }
    atomic_json(
        &config,
        &serde_json::json!({"parent":std::process::id(),"source":stage,"destination":destination,"data":data,"files":files}),
    )?;
    let script = stage.join("apply.ps1");
    fs::write(&script, include_bytes!("../../tools/rust/Apply-Update.ps1"))?;
    std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"])
        .arg(script)
        .arg("-Config")
        .arg(config)
        .creation_flags(0x08000000)
        .spawn()?;
    Ok(())
}
#[cfg(not(windows))]
pub fn apply(_: &Path, _: &Package, _: &Path) -> Result<()> {
    anyhow::bail!("Launcher updates apply on Windows")
}
