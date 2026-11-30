//! Managed build dependencies and isolated, cancellable worker execution.
use crate::*;
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashSet,
    io::{BufRead, BufReader, Cursor},
    process::{Command, Stdio},
    sync::{Arc, mpsc::Sender},
    thread,
};
mod sources {
    include!("worker_sources.rs");
}
include!(concat!(env!("OUT_DIR"), "/extractor.rs"));
#[derive(Deserialize)]
struct Package {
    name: String,
    version: String,
    url: String,
    sha256: String,
    destination: String,
}
#[derive(Deserialize)]
struct Recipe {
    packages: Vec<Package>,
}
fn check(cancel: &AtomicBool) -> Result<()> {
    ensure!(
        !cancel.load(Ordering::Relaxed),
        "Cancelled; the working build was preserved"
    );
    Ok(())
}
fn notice(events: &Sender<Value>, message: &str, fraction: Option<f32>) {
    let _ = events.send(
        json!({"event":"progress","step":"managed-tools","message":message,"fraction":fraction}),
    );
}
pub fn unpack_zip(bytes: &[u8], destination: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes))?;
    let mut seen = HashSet::new();
    let mut total = 0u64;
    ensure!(zip.len() <= 100_000, "Archive contains too many files");
    for i in 0..zip.len() {
        let mut member = zip.by_index(i)?;
        let name = member.name().trim_end_matches('/').to_owned();
        ensure!(safe_relative(&name), "Unsafe dependency archive path");
        ensure!(
            member
                .unix_mode()
                .is_none_or(|mode| mode & 0o170000 != 0o120000),
            "Dependency archive contains a link"
        );
        ensure!(
            seen.insert(name.to_lowercase()),
            "Dependency archive has duplicate paths"
        );
        total = total
            .checked_add(member.size())
            .context("Invalid archive size")?;
        ensure!(
            total <= 4 * 1024 * 1024 * 1024,
            "Dependency archive is too large"
        );
        let target = destination.join(&name);
        if member.is_dir() {
            fs::create_dir_all(target)?;
            continue;
        }
        fs::create_dir_all(target.parent().unwrap())?;
        ensure!(
            !target.exists(),
            "Dependency archive would replace an existing file"
        );
        let mut out = File::create(target)?;
        std::io::copy(&mut member, &mut out)?;
    }
    Ok(())
}
fn download(
    package: &Package,
    downloads: &Path,
    events: &Sender<Value>,
    cancel: &AtomicBool,
) -> Result<PathBuf> {
    fs::create_dir_all(downloads)?;
    let target = downloads.join(format!("{}-{}.zip", package.name, package.sha256));
    if target.is_file() && sha256(&target)? == package.sha256 {
        return Ok(target);
    }
    ensure!(
        package.url.starts_with("https://"),
        "Dependency downloads require HTTPS"
    );
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(600))
        .connect_timeout(Duration::from_secs(20))
        .user_agent("SavageWindCompanion")
        .build()?;
    let mut response = client.get(&package.url).send()?.error_for_status()?;
    ensure!(
        response.url().scheme() == "https",
        "Insecure dependency redirect rejected"
    );
    let size = response.content_length();
    let mut received = 0u64;
    let mut file = tempfile::NamedTempFile::new_in(downloads)?;
    let mut bytes = [0u8; 128 * 1024];
    loop {
        check(cancel)?;
        let n = response.read(&mut bytes)?;
        if n == 0 {
            break;
        }
        received += n as u64;
        ensure!(
            received <= 2 * 1024 * 1024 * 1024,
            "Dependency download exceeded its limit"
        );
        file.write_all(&bytes[..n])?;
        notice(
            events,
            &format!("Downloading {} {}", package.name, package.version),
            size.map(|s| received as f32 / s.max(1) as f32),
        );
    }
    ensure!(
        size.is_none_or(|s| s == received),
        "Incomplete dependency download"
    );
    ensure!(
        sha256(file.path())? == package.sha256,
        "Dependency checksum mismatch"
    );
    file.persist(&target).map_err(|e| e.error)?;
    Ok(target)
}
fn inventory_tree(root: &Path) -> Result<BTreeMap<String, (u64, String)>> {
    let mut result = BTreeMap::new();
    for entry in WalkDir::new(root).follow_links(false) {
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        ensure!(!linked(&meta), "Managed tools contain a link");
        if meta.is_file() {
            let rel = entry
                .path()
                .strip_prefix(root)?
                .to_str()
                .context("Unsupported filename")?
                .replace('\\', "/");
            result.insert(rel, (meta.len(), sha256(entry.path())?));
        }
    }
    Ok(result)
}
fn valid_tools(root: &Path) -> Result<bool> {
    if !root.is_dir() {
        return Ok(false);
    }
    let marker = root.join("tool-files.json");
    if !marker.is_file() {
        return Ok(false);
    }
    let expected: BTreeMap<String, (u64, String)> = read_json(&marker)?;
    // Walk once instead of reopening every ancestor for every file. This keeps
    // full verification practical on network storage and rejects unlisted files.
    let mut actual = inventory_tree(root)?;
    actual.remove("tool-files.json");
    Ok(expected == actual)
}
pub fn ensure_runtime(data: &Path, events: &Sender<Value>, cancel: &AtomicBool) -> Result<PathBuf> {
    ensure_runtime_in(data, &data.join("tools"), events, cancel)
}
fn ensure_runtime_in(
    data: &Path,
    tools: &Path,
    events: &Sender<Value>,
    cancel: &AtomicBool,
) -> Result<PathBuf> {
    let recipe: Recipe =
        serde_json::from_str(include_str!("../../recipes/worker-windows-x64.json"))?;
    let id = format!(
        "{:x}",
        Sha256::digest(include_bytes!("../../recipes/worker-windows-x64.json"))
    );
    fs::create_dir_all(&tools)?;
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(tools.join("dependencies.lock"))?;
    lock_file(&lock).context("Another companion is installing tools; retry when it finishes")?;
    let root = tools.join(format!("worker-runtime-{}", &id[..12]));
    if valid_tools(&root)? {
        return Ok(root.join("python/python.exe"));
    }
    if root.exists() {
        notice(events, "Replacing an incomplete managed runtime", None);
        let quarantine = tools.join(format!(
            "incomplete-runtime-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        fs::rename(&root, quarantine)?;
    }
    let stage = tempfile::tempdir_in(&tools)?;
    for package in recipe.packages {
        check(cancel)?;
        let archive = download(&package, &data.join("downloads"), events, cancel)?;
        notice(events, &format!("Installing {}", package.name), None);
        unpack_zip(&fs::read(archive)?, &stage.path().join(package.destination))?;
    }
    // The official embeddable runtime stays isolated from registry/user paths.
    // Only its standard-library ZIP and this app's pinned packages are visible.
    fs::write(
        stage.path().join("python/python314._pth"),
        b"python314.zip\n.\nLib/site-packages\n",
    )?;
    let files = inventory_tree(stage.path())?;
    atomic_json(&stage.path().join("tool-files.json"), &files)?;
    fs::rename(stage.path(), &root)?;
    Ok(root.join("python/python.exe"))
}
fn compiler(data: &Path, events: &Sender<Value>, cancel: &AtomicBool) -> Result<PathBuf> {
    let recipe: Recipe =
        serde_json::from_str(include_str!("../../recipes/compiler-windows-x64.json"))?;
    let package = &recipe.packages[0];
    let root = data
        .join("tools")
        .join(format!("compiler-{}", &package.sha256[..12]));
    if !root.exists() {
        let archive = download(package, &data.join("downloads"), events, cancel)?;
        let stage = tempfile::tempdir_in(data.join("tools"))?;
        unpack_zip(&fs::read(archive)?, stage.path())?;
        let files = inventory_tree(stage.path())?;
        atomic_json(&stage.path().join("tool-files.json"), &files)?;
        fs::rename(stage.path(), &root)?;
    }
    ensure!(valid_tools(&root)?, "Managed compiler failed verification");
    let found: Vec<_> = WalkDir::new(&root)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name() == "clang.exe" && e.file_type().is_file())
        .collect();
    ensure!(
        found.len() == 1,
        "Compiler package has an ambiguous executable"
    );
    Ok(found[0].path().to_path_buf())
}

fn worker_sources(data: &Path) -> Result<PathBuf> {
    let mut hash = Sha256::new();
    for (name, bytes) in sources::FILES {
        hash.update(name.as_bytes());
        hash.update(bytes);
    }
    let id = format!("{:x}", hash.finalize());
    let root = data.join("tools").join(format!("worker-{}", &id[..12]));
    fs::create_dir_all(&root)?;
    for (relative, bytes) in sources::FILES {
        let path = root.join(relative);
        if path.is_file() {
            ensure!(
                fs::read(&path)? == *bytes,
                "Worker source was modified; repair its tools entry"
            );
        } else {
            fs::create_dir_all(path.parent().unwrap())?;
            fs::write(path, bytes)?;
        }
    }
    Ok(root)
}
fn extractor(data: &Path) -> Result<PathBuf> {
    let bytes=EXTRACTOR.context("This developer build has no extraction-tool bundle. Build the distributable with the packaging script.")?;
    let id = format!("{:x}", Sha256::digest(bytes));
    let root = data.join("tools").join(format!("extractor-{}", &id[..12]));
    if !root.exists() {
        fs::create_dir_all(root.parent().unwrap())?;
        let stage = tempfile::tempdir_in(root.parent().unwrap())?;
        unpack_zip(bytes, stage.path())?;
        let files = inventory_tree(stage.path())?;
        atomic_json(&stage.path().join("tool-files.json"), &files)?;
        fs::rename(stage.path(), &root)?;
    }
    ensure!(valid_tools(&root)?, "Extraction tool verification failed");
    Ok(root.join("hactool.exe"))
}
pub fn run(
    data: &Path,
    command: &str,
    job: Value,
    events: Sender<Value>,
    cancel: Arc<AtomicBool>,
) -> Result<Option<String>> {
    let _operation = operation_lock(data)?;
    run_inner(data, command, job, events, cancel)
}
fn run_inner(
    data: &Path,
    command: &str,
    mut job: Value,
    events: Sender<Value>,
    cancel: Arc<AtomicBool>,
) -> Result<Option<String>> {
    fs::create_dir_all(data)?;
    let tools = job
        .get("worker_runtime_folder")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| data.join("tools"));
    let python = ensure_runtime_in(data, &tools, &events, &cancel)?;
    let source = worker_sources(data)?;
    if command == "setup" {
        job["hactool"] = json!(extractor(data)?);
    }
    let work = job
        .get("work")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| data.join("work"));
    fs::create_dir_all(&work)?;
    let _restore = if command == "save-stage" {
        if let Some(path) = job["save_archive"].as_str() {
            let path = Path::new(path);
            ensure!(
                fs::metadata(path)?.len() <= 1024 * 1024 * 1024,
                "Save archive exceeds the supported size limit"
            );
            let stage = tempfile::tempdir_in(&work)?;
            unpack_zip(&fs::read(path)?, stage.path())?;
            job["save_source"] = json!(stage.path());
            Some(stage)
        } else {
            None
        }
    } else {
        None
    };
    fs::create_dir_all(data.join("jobs"))?;
    let config = tempfile::NamedTempFile::new_in(data.join("jobs"))?;
    let cancel_path = config.path().with_extension("cancel");
    job["cancel_file"] = json!(cancel_path);
    job["work"] = json!(work);
    serde_json::to_writer(config.as_file(), &job)?;
    let error_log = File::create(work.join("worker-error.log"))?;
    let mut process = Command::new(python);
    process
        .arg("-I")
        .arg("-X")
        .arg(format!(
            "pycache_prefix={}",
            work.join("python-cache").display()
        ))
        .arg(source.join("companion/worker.py"))
        .arg(command)
        .arg("--job")
        .arg(config.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(error_log);
    process
        .env("SWC_NATIVE_INVENTORY", "0")
        .env("TMP", &work)
        .env("TMPDIR", &work)
        .env("TEMP", &work);
    // Developer storage launchers are not part of the worker's runtime contract.
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().to_uppercase().starts_with("CODEX_") {
            process.env_remove(name);
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(0x08000000);
    }
    let mut child = process
        .spawn()
        .context("Could not start the managed worker")?;
    let finished = Arc::new(AtomicBool::new(false));
    let done = finished.clone();
    let token = cancel.clone();
    let signal = cancel_path.clone();
    let watcher = thread::spawn(move || {
        while !done.load(Ordering::Relaxed) {
            if token.load(Ordering::Relaxed) {
                let _ = fs::write(&signal, b"cancel");
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
    });
    let mut failure = None;
    let mut version = None;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = match line {
            Ok(line) => line,
            Err(_) => {
                failure = Some("Worker output was interrupted; cancellation requested".into());
                let _ = fs::write(&cancel_path, b"cancel");
                break;
            }
        };
        if let Ok(event) = serde_json::from_str::<Value>(&line) {
            if event["event"] == "end" && event["ok"] == true {
                version = event["version"].as_str().map(str::to_owned);
            }
            if event["event"] == "error" {
                failure = event["message"].as_str().map(str::to_owned);
            }
            let _ = events.send(event);
        }
    }
    let status = child.wait()?;
    finished.store(true, Ordering::Relaxed);
    let _ = watcher.join();
    let _ = fs::remove_file(cancel_path);
    if !status.success()
        && command == "setup"
        && job["remote_build"] != true
        && job["compiler"].as_str().is_none_or(str::is_empty)
        && failure
            .as_deref()
            .is_some_and(|s| s.contains("bundled Zig compiler"))
    {
        notice(&events, "Installing the compatible compiler fallback", None);
        job["compiler"] = json!(compiler(data, &events, &cancel)?);
        return run_inner(data, command, job, events, cancel);
    }
    ensure!(
        status.success(),
        "{}",
        failure.unwrap_or_else(|| "Worker failed; review Details or the operation log".into())
    );
    Ok(version)
}
