//! Transactional build activation and conservative owned-storage operations.
use crate::*;
use anyhow::{Context, Result, ensure};
use serde_json::json;
fn deployment_lock(library: &Path) -> Result<File> {
    let file = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(library.join(".deployment.lock"))?;
    lock_file(&file).context("Another operation is using this installation")?;
    Ok(file)
}
pub fn activate(library: &Path, version: &str, cancel: &AtomicBool) -> Result<()> {
    let _lock = deployment_lock(library)?;
    let build = builds(library)?
        .into_iter()
        .find(|b| b.version == version)
        .context("Build is not installed")?;
    verify_build(&build, true, cancel)?;
    let pointer: Pointer = if library.join("current.json").exists() {
        read_json(&library.join("current.json"))?
    } else {
        Pointer::default()
    };
    if pointer.current.as_deref() != Some(version) {
        atomic_json(
            &library.join("current.json"),
            &json!({"current":version,"previous":pointer.current}),
        )?;
    }
    Ok(())
}
pub fn rollback(library: &Path, cancel: &AtomicBool) -> Result<()> {
    let pointer: Pointer = read_json(&library.join("current.json"))?;
    activate(
        library,
        &pointer
            .previous
            .context("No previous working build is retained")?,
        cancel,
    )
}
pub fn remove_build(library: &Path, version: &str, cancel: &AtomicBool) -> Result<()> {
    let _lock = deployment_lock(library)?;
    let _save_lock = save_operation_lock(&library.join("userdata/saves"))?;
    let pointer: Pointer = read_json(&library.join("current.json"))?;
    ensure!(
        pointer.current.as_deref() != Some(version),
        "Select another default build before removing this one"
    );
    let build = builds(library)?
        .into_iter()
        .find(|b| b.version == version)
        .context("Build is not installed")?;
    ensure!(
        !linked(&fs::symlink_metadata(&build.root)?),
        "Build folder is linked"
    );
    // Walk everything before deleting; refuse unexpected links, never traverse outside it.
    tree_size(&build.root, cancel)?;
    if pointer.previous.as_deref() == Some(version) {
        atomic_json(
            &library.join("current.json"),
            &json!({"current":pointer.current,"previous":null}),
        )?;
    }
    fs::remove_dir_all(build.root)?;
    Ok(())
}
/// Only these derived folders are eligible for setup cleanup. The paths are disjoint.
#[derive(Clone, Copy)]
pub struct CleanupItem {
    pub category: &'static str,
    pub needs_sources: bool,
}
pub const CLEANUP_ITEMS: &[CleanupItem] = &[
    CleanupItem {
        category: "work/ncas",
        needs_sources: true,
    },
    CleanupItem {
        category: "work/built/extracted",
        needs_sources: true,
    },
    CleanupItem {
        category: "work/built/cache/gamecode",
        needs_sources: false,
    },
    CleanupItem {
        category: "work/built/cache/spirv",
        needs_sources: false,
    },
    CleanupItem {
        category: "work/built/cache/xlate",
        needs_sources: false,
    },
    CleanupItem {
        category: "work/release",
        needs_sources: false,
    },
    CleanupItem {
        category: "work/downloads",
        needs_sources: false,
    },
    CleanupItem {
        category: "downloads",
        needs_sources: false,
    },
];
#[derive(Clone)]
pub struct CleanupUsage {
    pub category: &'static str,
    pub bytes: u64,
    pub blocked: Option<String>,
}
pub fn cleanup_path(data: &Path, category: &str, settings: &Settings) -> PathBuf {
    if let Some(relative) = category.strip_prefix("work/") {
        settings
            .working_folder
            .clone()
            .unwrap_or_else(|| data.join("work"))
            .join(relative)
    } else {
        data.join(category)
    }
}
fn no_links(data: &Path, category: &str) -> Result<()> {
    let mut path = data.to_path_buf();
    ensure!(
        !linked(&fs::symlink_metadata(&path)?),
        "Application data cannot be linked"
    );
    for component in Path::new(category).components() {
        path.push(component);
        match fs::symlink_metadata(&path) {
            Ok(meta) => ensure!(!linked(&meta), "Linked storage cannot be cleaned"),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(())
}
fn remembered_sources(data: &Path, settings: &Settings) -> Result<Settings> {
    let mut choices = settings.clone();
    let work = data.join("work");
    if work.join("build-manifest.json").exists() {
        let report: serde_json::Value = read_json(&checked_file(&work, "build-manifest.json")?)?;
        let version = report["version"]
            .as_str()
            .context("Workspace rebuild record has no build version")?;
        let library = settings
            .library
            .as_ref()
            .context("Select the workspace's game library before cleaning working copies")?;
        let build = builds(library)?.into_iter().find(|b| b.version == version)
            .context("The workspace's build is no longer installed; its original source choices cannot be confirmed")?;
        ensure!(
            choices.reuse_build_inputs(&build)?,
            "The workspace has no remembered source record; preserve the working copies"
        );
    }
    Ok(choices)
}
fn require_sources(settings: &Settings) -> Result<()> {
    ensure!(
        settings.base.as_ref().is_some_and(|p| p.is_file())
            && settings.update.as_ref().is_some_and(|p| p.is_file())
            && settings.dlc.len() == 2
            && settings.dlc.iter().all(|p| p.is_file()),
        "Original base, update and both DLC packages must be available before removing working copies"
    );
    let keys = settings
        .keys_folder
        .as_ref()
        .context("The remembered keys folder is unavailable")?;
    ensure!(
        discover(keys, &AtomicBool::new(false))?
            .keys
            .iter()
            .any(|p| p
                .file_name()
                .is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("prod.keys"))),
        "The remembered prod.keys file must be available before removing working copies"
    );
    Ok(())
}
fn protected_choices(settings: &Settings) -> Result<Vec<Settings>> {
    let mut all = vec![settings.clone()];
    if let Some(library) = &settings.library {
        if library.join("versions").is_dir() {
            for build in builds(library)? {
                let mut choices = settings.clone();
                if choices.reuse_build_inputs(&build)? {
                    all.push(choices);
                }
            }
        }
    }
    Ok(all)
}
fn validate_cleanup(
    data: &Path,
    item: &CleanupItem,
    settings: &Settings,
    bytes: u64,
) -> Result<()> {
    ensure!(
        !item.category.starts_with("work/")
            || settings
                .working_folder
                .as_ref()
                .is_none_or(|p| p == &data.join("work")),
        "Custom working folders are preserved. Open the folder to manage its files."
    );
    no_links(data, item.category)?;
    let target = data.join(item.category);
    if !target.exists() {
        return Ok(());
    }
    let target = target.canonicalize()?;
    for choices in protected_choices(settings)? {
        for protected in [
            &choices.source,
            &choices.keys_folder,
            &choices.save_source,
            &choices.base,
            &choices.update,
            &choices.compiler,
            &choices.worker_runtime_folder,
        ]
        .into_iter()
        .flatten()
        .chain(choices.dlc.iter())
        {
            if protected.exists() {
                let path = protected.canonicalize()?;
                ensure!(
                    !path.starts_with(&target) && !target.starts_with(&path),
                    "Cleanup overlaps a selected source, key, save folder or dependency"
                );
            }
        }
    }
    if let Some(library) = &settings.library {
        // Also protect prepared exports and rebuild records outside the runtime tree.
        for name in ["versions", "userdata"] {
            let path = library.join(name);
            if path.exists() {
                let path = path.canonicalize()?;
                ensure!(
                    !target.starts_with(&path) && !path.starts_with(&target),
                    "Cleanup overlaps installed builds or save files"
                );
            }
        }
    }
    if bytes > 0 && item.needs_sources {
        require_sources(&remembered_sources(data, settings)?)?;
    }
    Ok(())
}
pub fn cleanup_usage(
    data: &Path,
    settings: &Settings,
    cancel: &AtomicBool,
) -> Result<Vec<CleanupUsage>> {
    let mut rows = Vec::new();
    for item in CLEANUP_ITEMS {
        ensure!(!cancel.load(Ordering::Relaxed), "Storage scan cancelled");
        let bytes = tree_size(&cleanup_path(data, item.category, settings), cancel)?;
        rows.push(CleanupUsage {
            category: item.category,
            bytes,
            blocked: validate_cleanup(data, item, settings, bytes)
                .err()
                .map(|e| format!("{e:#}")),
        });
    }
    Ok(rows)
}
pub fn cleanup(
    data: &Path,
    category: &str,
    settings: &Settings,
    cancel: &AtomicBool,
) -> Result<u64> {
    let items: Vec<_> = if category == "rebuildable" {
        CLEANUP_ITEMS.iter().collect()
    } else {
        vec![
            CLEANUP_ITEMS
                .iter()
                .find(|i| i.category == category)
                .context("This storage category cannot be cleaned")?,
        ]
    };
    let _operation = operation_lock(data)?;
    // Honor the Python workflow's lock as well as the companion operation lock.
    no_links(data, "work/.workflow.lock")?;
    let _workflow = if data.join("work").is_dir() {
        let file = File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(data.join("work/.workflow.lock"))?;
        lock_file(&file).context("Setup is using this workspace; retry when it finishes")?;
        Some(file)
    } else {
        None
    };
    let mut targets = Vec::new();
    let mut total = 0u64;
    // Preflight every target before the first rename; a blocked item cannot partially clean a batch.
    for item in items {
        ensure!(!cancel.load(Ordering::Relaxed), "Cleanup cancelled");
        no_links(data, item.category)?;
        let target = data.join(item.category);
        let bytes = tree_size(&target, cancel)?;
        validate_cleanup(data, item, settings, bytes)?;
        if !target.exists() {
            continue;
        }
        let tombstone = data.join(format!(
            ".cleanup-{}-{}",
            item.category.replace('/', "-"),
            std::process::id()
        ));
        ensure!(
            !tombstone.exists(),
            "A previous cleanup needs review; its retained files were preserved"
        );
        total = total.checked_add(bytes).context("Cleanup size overflow")?;
        targets.push((target, tombstone));
    }
    let mut staged: Vec<&(PathBuf, PathBuf)> = Vec::new();
    for pair in &targets {
        let attempt = (|| -> Result<()> {
            ensure!(!cancel.load(Ordering::Relaxed), "Cleanup cancelled");
            fs::rename(&pair.0, &pair.1)?;
            Ok(())
        })();
        if let Err(error) = attempt {
            for old in staged.iter().rev() {
                fs::rename(&old.1, &old.0).context("Cleanup staging rollback needs review")?;
            }
            return Err(error);
        }
        staged.push(pair);
    }
    if cancel.load(Ordering::Relaxed) {
        for old in staged.iter().rev() {
            fs::rename(&old.1, &old.0).context("Cleanup staging rollback needs review")?;
        }
        anyhow::bail!("Cleanup cancelled");
    }
    // Missing derived outputs automatically invalidate the worker's hash-verified resume checks.
    // Keep stage records, logs, remembered source choices, unknown files and any workspace saves.
    for (target, tombstone) in targets {
        fs::create_dir(&target)?;
        fs::remove_dir_all(&tombstone)
            .context("Some staged cleanup files remain; review the retained cleanup folder")?;
    }
    Ok(total)
}
