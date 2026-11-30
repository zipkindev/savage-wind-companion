use savage_wind_companion::*;
use std::{collections::BTreeMap, fs, path::Path, sync::atomic::AtomicBool};

fn stop() -> AtomicBool {
    AtomicBool::new(false)
}
#[test]
fn first_build_defaults_to_configuration_and_respects_completion_choices() {
    let legacy: Settings = serde_json::from_value(serde_json::json!({"schema":1})).unwrap();
    assert_eq!(legacy.after_first_build, AfterBuild::Configuration);
    assert_eq!(
        legacy
            .after_first_build
            .for_setup(true, true)
            .configuration(),
        Some(true)
    );
    for preference in [
        AfterBuild::Configuration,
        AfterBuild::Play,
        AfterBuild::Stay,
    ] {
        assert_eq!(preference.for_setup(false, true), AfterBuild::Stay);
        assert_eq!(preference.for_setup(true, false), AfterBuild::Stay);
        let roundtrip: AfterBuild =
            serde_json::from_str(&serde_json::to_string(&preference).unwrap()).unwrap();
        assert_eq!(roundtrip, preference);
    }
    assert_eq!(
        AfterBuild::Play.for_setup(true, true).configuration(),
        Some(false)
    );
    assert_eq!(AfterBuild::Stay.for_setup(true, true).configuration(), None);
}
fn build_fixture(root: &Path) -> Build {
    let version = "0.6.0-alpha.6-fixture";
    let build_root = root.join("versions").join(version);
    let runtime = build_root.join("runtime");
    fs::create_dir_all(runtime.join("extracted")).unwrap();
    let mut files = BTreeMap::new();
    for name in [
        "savagewind.exe",
        "extracted/swgame.dll",
        "extracted/swgame.dll.id",
    ] {
        let path = runtime.join(name);
        fs::write(&path, format!("synthetic:{name}")).unwrap();
        files.insert(
            name.into(),
            (fs::metadata(&path).unwrap().len(), sha256(&path).unwrap()),
        );
    }
    atomic_json(
        &build_root.join("companion-manifest.json"),
        &Manifest {
            version: version.into(),
            files,
        },
    )
    .unwrap();
    atomic_json(
        &root.join("current.json"),
        &serde_json::json!({"current":version,"previous":null}),
    )
    .unwrap();
    builds(root).unwrap().remove(0)
}
#[test]
fn settings_roundtrip_preserves_private_unicode_paths() {
    let tmp = tempfile::tempdir().unwrap();
    let settings = Settings {
        schema: 1,
        source: Some(tmp.path().join("Synthetic library 日本語")),
        game_channel: Channel::Preview,
        ..Default::default()
    };
    settings.save(tmp.path()).unwrap();
    let loaded = Settings::load(tmp.path()).unwrap();
    assert_eq!(loaded.source, settings.source);
    assert_eq!(loaded.game_channel, Channel::Preview);
    settings.save(tmp.path()).unwrap();
}
#[test]
fn corrupt_and_future_settings_are_not_overwritten() {
    let tmp = tempfile::tempdir().unwrap();
    for bytes in [b"broken".as_slice(), b"{\"schema\":99}"] {
        fs::write(tmp.path().join("settings.json"), bytes).unwrap();
        assert!(Settings::load(tmp.path()).is_err());
        assert_eq!(fs::read(tmp.path().join("settings.json")).unwrap(), bytes);
    }
}
#[test]
fn manifest_path_validation_is_platform_independent() {
    for path in [
        "../file",
        "/file",
        "C:/file",
        r"..\file",
        "a//b",
        "a/./b",
        "a/../b",
        "a/.. /escape",
        "NUL.txt",
        "folder/COM1",
        "file.",
        "file ",
        "a\0b",
        "",
    ] {
        assert!(!safe_relative(path), "{path}");
    }
    assert!(safe_relative("extracted/日本語 file.bin"));
}
#[test]
fn discover_candidates_without_claiming_roles_or_touching_sources() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("DLC")).unwrap();
    for file in [
        "base.XCI",
        "DLC/addon.nsp",
        "prod.keys",
        "title.keys",
        "other.nsz",
        "unrelated.txt",
    ] {
        fs::write(tmp.path().join(file), b"synthetic").unwrap();
    }
    let found = discover(tmp.path(), &stop()).unwrap();
    assert_eq!(found.packages.len(), 2);
    assert_eq!(found.keys.len(), 2);
    assert_eq!(found.compressed, 1);
    assert_eq!(fs::read(tmp.path().join("base.XCI")).unwrap(), b"synthetic");
    assert!(discover(tmp.path(), &AtomicBool::new(true)).is_err());
}
#[test]
fn discovers_current_build_and_detects_corruption_before_launch() {
    let tmp = tempfile::tempdir().unwrap();
    let build = build_fixture(tmp.path());
    assert!(build.current);
    verify_build(&build, true, &stop()).unwrap();
    fs::write(build.root.join("runtime/extracted/swgame.dll"), b"corrupt").unwrap();
    assert!(verify_build(&build, false, &stop()).is_err());
    assert!(tmp.path().join("current.json").is_file());
}
#[test]
fn rejects_unsafe_manifest_even_when_not_a_critical_file() {
    let tmp = tempfile::tempdir().unwrap();
    let build = build_fixture(tmp.path());
    let path = build.root.join("companion-manifest.json");
    let mut manifest: Manifest = read_json(&path).unwrap();
    manifest
        .files
        .insert("../outside".into(), (1, "bad".into()));
    atomic_json(&path, &manifest).unwrap();
    assert!(builds(tmp.path()).is_err());
}
#[test]
fn backup_is_verified_unique_and_preserves_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("save files");
    fs::create_dir_all(source.join("profile 日本語")).unwrap();
    fs::write(
        source.join("profile 日本語/save.bin"),
        b"synthetic save bytes",
    )
    .unwrap();
    let out = tmp.path().join("backups");
    let first = backup_saves(&source, &out, &stop()).unwrap();
    let second = backup_saves(&source, &out, &stop()).unwrap();
    assert_ne!(first, second);
    let mut zip = zip::ZipArchive::new(fs::File::open(first).unwrap()).unwrap();
    assert_eq!(zip.by_name("profile 日本語/save.bin").unwrap().size(), 20);
    assert_eq!(
        fs::read(source.join("profile 日本語/save.bin")).unwrap(),
        b"synthetic save bytes"
    );
    assert!(backup_saves(&source, &source.join("nested"), &stop()).is_err());
}
#[test]
fn backup_refuses_an_active_game_save_lock() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("saves");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("synthetic.sav"), b"keep").unwrap();
    let guard = save_operation_lock(&source).unwrap();
    assert!(backup_saves(&source, &tmp.path().join("backups"), &stop()).is_err());
    drop(guard);
    assert!(backup_saves(&source, &tmp.path().join("backups"), &stop()).is_ok());
}
#[test]
fn cancelled_backup_publishes_no_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("saves");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("save"), b"save").unwrap();
    let out = tmp.path().join("backups");
    assert!(backup_saves(&source, &out, &AtomicBool::new(true)).is_err());
    assert_eq!(fs::read_dir(out).unwrap().count(), 0);
}
#[cfg(unix)]
#[test]
fn links_cannot_escape_build_or_save_boundaries() {
    use std::os::unix::fs::symlink;
    let tmp = tempfile::tempdir().unwrap();
    let build = build_fixture(tmp.path());
    let target = build.root.join("runtime/extracted/swgame.dll");
    fs::remove_file(&target).unwrap();
    let other = tmp.path().join("other");
    fs::write(&other, b"external").unwrap();
    symlink(&other, &target).unwrap();
    assert!(verify_build(&build, false, &stop()).is_err());
    let source = tmp.path().join("saves");
    fs::create_dir(&source).unwrap();
    symlink(other, source.join("save")).unwrap();
    assert!(backup_saves(&source, &tmp.path().join("backups"), &stop()).is_err());
}
fn release(tag: &str, pre: bool, draft: bool) -> Release {
    Release {
        tag_name: tag.into(),
        prerelease: pre,
        draft,
        html_url: String::new(),
        assets: Vec::new(),
    }
}
#[test]
fn channel_selection_uses_semver_and_excludes_drafts() {
    let releases = vec![
        release("v1.0.0", false, false),
        release("v1.2.0", false, false),
        release("v1.10.0", false, false),
        release("v2.0.0-alpha.1", true, false),
        release("v9.0.0", false, true),
        release("v7.0.0-beta.1", false, false),
    ];
    assert_eq!(
        select_release(&releases, Channel::Stable).unwrap().tag_name,
        "v1.10.0"
    );
    assert_eq!(
        select_release(&releases, Channel::Preview)
            .unwrap()
            .tag_name,
        "v7.0.0-beta.1"
    );
    assert!(select_release(&[release("v0.1.0-alpha.1", true, false)], Channel::Stable).is_none());
}

#[test]
fn displayed_versions_hide_only_artifact_hashes() {
    assert_eq!(
        display_version("0.6.0-alpha.6-123456abcdef-aaaaaaaaaaaa"),
        "v0.6.0-alpha.6"
    );
    assert_eq!(display_version("0.6.0-alpha.6"), "v0.6.0-alpha.6");
}

fn archive(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, bytes) in entries {
        out.start_file(*name, zip::write::FileOptions::default())
            .unwrap();
        out.write_all(bytes).unwrap();
    }
    out.finish().unwrap().into_inner()
}

#[test]
fn dependency_unpack_rejects_traversal_and_case_collisions() {
    for names in [
        vec![("../escape", b"x".as_slice())],
        vec![("file", b"x".as_slice()), ("FILE", b"y".as_slice())],
    ] {
        let tmp = tempfile::tempdir().unwrap();
        assert!(engine::unpack_zip(&archive(&names), tmp.path()).is_err());
        assert!(!tmp.path().parent().unwrap().join("escape").exists());
    }
}

#[test]
fn launcher_update_requires_complete_newer_verified_payload() {
    let tmp = tempfile::tempdir().unwrap();
    let binary = tmp.path().join("synthetic.exe");
    fs::write(&binary, b"synthetic").unwrap();
    let mut package = updater::Package {
        schema: 1,
        version: "1.0.0".into(),
        target: "windows-x64".into(),
        files: BTreeMap::from([(
            "Savage Wind Companion.exe".into(),
            (9, sha256(&binary).unwrap()),
        )]),
    };
    for (index, valid, extra) in [(0, true, false), (1, false, false), (2, false, true)] {
        if index == 1 {
            package
                .files
                .get_mut("Savage Wind Companion.exe")
                .unwrap()
                .1 = "0".repeat(64);
        }
        if index == 2 {
            package
                .files
                .get_mut("Savage Wind Companion.exe")
                .unwrap()
                .1 = sha256(&binary).unwrap();
        }
        let metadata = serde_json::to_vec(&package).unwrap();
        let mut entries = vec![
            ("Savage Wind Companion.exe", b"synthetic".as_slice()),
            ("launcher-package.json", metadata.as_slice()),
        ];
        if extra {
            entries.push(("unexpected.exe", b"bad"));
        }
        let path = tmp.path().join(format!("package-{index}.zip"));
        fs::write(&path, archive(&entries)).unwrap();
        let result = updater::stage(&path, &tmp.path().join(format!("data-{index}")));
        assert_eq!(result.is_ok(), valid);
        if valid {
            let (stage, _) = result.unwrap();
            assert_eq!(
                updater::stage(&path, &tmp.path().join(format!("data-{index}")))
                    .unwrap()
                    .0,
                stage
            );
            fs::write(
                stage.join("Savage Wind Companion.exe"),
                b"tampered cached payload",
            )
            .unwrap();
            assert!(updater::stage(&path, &tmp.path().join(format!("data-{index}"))).is_err());
        }
    }
}

#[test]
fn cleanup_refuses_selected_sources_and_save_storage() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    fs::create_dir_all(data.join("work/source")).unwrap();
    fs::write(data.join("work/source/keep"), b"source").unwrap();
    let settings = Settings {
        source: Some(data.join("work/source")),
        ..Default::default()
    };
    assert!(management::cleanup(&data, "work", &settings, &stop()).is_err());
    assert!(data.join("work/source/keep").is_file());
    assert!(management::cleanup(&data, "userdata", &settings, &stop()).is_err());
}

#[test]
fn granular_cleanup_preserves_other_setup_files_and_library() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let library = tmp.path().join("library");
    for name in [
        "work/downloads/archive.zip",
        "work/built/cache/gamecode/object.o",
        "work/built/extracted/game.bin",
        "work/stages.json",
        "downloads/dependency.zip",
    ] {
        let path = data.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"synthetic").unwrap();
    }
    for name in ["versions/build/runtime", "userdata/saves/slot"] {
        let path = library.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"keep").unwrap();
    }
    let settings = Settings {
        library: Some(library.clone()),
        ..Default::default()
    };
    for category in ["work/downloads", "work/built/cache/gamecode"] {
        assert_eq!(
            management::cleanup(&data, category, &settings, &stop()).unwrap(),
            9
        );
        assert_eq!(fs::read_dir(data.join(category)).unwrap().count(), 0);
    }
    for name in [
        "work/built/extracted/game.bin",
        "work/stages.json",
        "downloads/dependency.zip",
    ] {
        assert_eq!(fs::read(data.join(name)).unwrap(), b"synthetic");
    }
    assert!(library.join("versions/build/runtime").is_file());
    assert!(library.join("userdata/saves/slot").is_file());
    let protected = Settings {
        source: Some(data.join("work/built/extracted")),
        ..Default::default()
    };
    assert!(management::cleanup(&data, "work", &protected, &stop()).is_err());
    let custom = Settings {
        working_folder: Some(tmp.path().join("custom")),
        ..Default::default()
    };
    assert!(management::cleanup(&data, "work/downloads", &custom, &stop()).is_err());
    assert!(management::cleanup(&data, "work/built/extracted", &settings, &stop()).is_err());
    assert!(management::cleanup(&data, "work/../downloads", &settings, &stop()).is_err());
    let cancelled = AtomicBool::new(true);
    assert!(management::cleanup(&data, "downloads", &settings, &cancelled).is_err());
    assert!(data.join("downloads/dependency.zip").is_file());
}

fn cleanup_source_fixture(root: &Path) -> Settings {
    let source = root.join("originals");
    let keys = root.join("keys");
    fs::create_dir_all(&source).unwrap();
    fs::create_dir_all(&keys).unwrap();
    for name in ["base.nsp", "update.nsp", "dlc1.nsp", "dlc2.nsp"] {
        fs::write(source.join(name), b"synthetic original").unwrap();
    }
    fs::write(
        keys.join("prod.keys"),
        b"synthetic availability fixture, not key material",
    )
    .unwrap();
    Settings {
        source: Some(source.clone()),
        keys_folder: Some(keys),
        base: Some(source.join("base.nsp")),
        update: Some(source.join("update.nsp")),
        dlc: vec![source.join("dlc1.nsp"), source.join("dlc2.nsp")],
        ..Default::default()
    }
}
#[test]
fn bulk_setup_cleanup_preserves_playable_build_sources_and_unknown_files() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let build = build_fixture(&tmp.path().join("library"));
    let mut settings = cleanup_source_fixture(tmp.path());
    settings.library = Some(tmp.path().join("library"));
    settings.save(&data).unwrap();
    for item in management::CLEANUP_ITEMS {
        let folder = data.join(item.category);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("derived"), b"rebuildable").unwrap();
    }
    for name in [
        "work/stages.json",
        "work/logs/diagnostic.txt",
        "work/unknown/keep",
        "work/built/saves/keep",
        "work/built/local.ini",
        "tools/installed-tool",
        "backups/keep",
    ] {
        let path = data.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"keep").unwrap();
    }
    let saved = fs::read(data.join("settings.json")).unwrap();
    let pointer = fs::read(tmp.path().join("library/current.json")).unwrap();
    let usage = management::cleanup_usage(&data, &settings, &stop()).unwrap();
    assert!(usage.iter().all(|row| row.blocked.is_none()));
    let expected: u64 = usage.iter().map(|row| row.bytes).sum();
    assert_eq!(
        management::cleanup(&data, "rebuildable", &settings, &stop()).unwrap(),
        expected
    );
    for item in management::CLEANUP_ITEMS {
        assert_eq!(fs::read_dir(data.join(item.category)).unwrap().count(), 0);
    }
    for name in [
        "work/stages.json",
        "work/logs/diagnostic.txt",
        "work/unknown/keep",
        "work/built/saves/keep",
        "work/built/local.ini",
        "tools/installed-tool",
        "backups/keep",
    ] {
        assert_eq!(fs::read(data.join(name)).unwrap(), b"keep");
    }
    assert_eq!(fs::read(data.join("settings.json")).unwrap(), saved);
    assert_eq!(
        fs::read(tmp.path().join("library/current.json")).unwrap(),
        pointer
    );
    assert_eq!(
        fs::read(settings.base.unwrap()).unwrap(),
        b"synthetic original"
    );
    assert!(settings.keys_folder.unwrap().join("prod.keys").is_file());
    verify_build(&build, true, &stop()).unwrap();
}
#[test]
fn cleanup_requires_originals_and_preflights_the_whole_batch() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let mut settings = cleanup_source_fixture(tmp.path());
    for category in [
        "work/ncas",
        "work/built/extracted",
        "work/release",
        "work/downloads",
    ] {
        fs::create_dir_all(data.join(category)).unwrap();
        fs::write(data.join(category).join("keep-until-confirmed"), b"derived").unwrap();
    }
    let base = settings.base.clone().unwrap();
    fs::remove_file(&base).unwrap();
    let usage = management::cleanup_usage(&data, &settings, &stop()).unwrap();
    assert!(
        usage
            .iter()
            .find(|row| row.category == "work/ncas")
            .unwrap()
            .blocked
            .is_some()
    );
    assert!(management::cleanup(&data, "rebuildable", &settings, &stop()).is_err());
    assert!(data.join("work/downloads/keep-until-confirmed").is_file());
    fs::write(&base, b"synthetic original").unwrap();
    // A protected input in a later target must also prevent deleting earlier targets.
    settings.compiler = Some(data.join("work/release/keep-until-confirmed"));
    assert!(management::cleanup(&data, "rebuildable", &settings, &stop()).is_err());
    assert!(data.join("work/ncas/keep-until-confirmed").is_file());
    assert!(
        data.join("work/built/extracted/keep-until-confirmed")
            .is_file()
    );
    settings.compiler = None;
    fs::remove_file(settings.keys_folder.as_ref().unwrap().join("prod.keys")).unwrap();
    assert!(management::cleanup(&data, "work/built/extracted", &settings, &stop()).is_err());
    assert_eq!(
        management::cleanup(&data, "work/downloads", &settings, &stop()).unwrap(),
        7
    );
}
#[test]
fn cleanup_uses_workspace_provenance_instead_of_unrelated_current_sources() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let build = build_fixture(&tmp.path().join("library"));
    let mut settings = cleanup_source_fixture(tmp.path());
    settings.library = Some(tmp.path().join("library"));
    fs::create_dir_all(data.join("work/ncas")).unwrap();
    fs::write(data.join("work/ncas/keep"), b"derived").unwrap();
    atomic_json(
        &data.join("work/build-manifest.json"),
        &serde_json::json!({"version":build.version}),
    )
    .unwrap();
    let mut inputs = BuildInputs {
        source: "unavailable-originals".into(),
        keys_folder: "unavailable-keys".into(),
        base: "unavailable-base.nsp".into(),
        update: "unavailable-update.nsp".into(),
        dlc: vec![],
    };
    atomic_json(&build.root.join("companion-inputs.json"), &inputs).unwrap();
    assert!(management::cleanup(&data, "work/ncas", &settings, &stop()).is_err());
    assert!(data.join("work/ncas/keep").is_file());
    inputs.source = settings.source.clone().unwrap();
    inputs.keys_folder = settings.keys_folder.clone().unwrap();
    inputs.base = settings.base.clone().unwrap();
    inputs.update = settings.update.clone().unwrap();
    inputs.dlc = settings.dlc.clone();
    atomic_json(&build.root.join("companion-inputs.json"), &inputs).unwrap();
    assert_eq!(
        management::cleanup(&data, "work/ncas", &settings, &stop()).unwrap(),
        7
    );
}
#[test]
fn cleanup_accepts_case_insensitive_keys_filenames() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let settings = cleanup_source_fixture(tmp.path());
    let keys = settings.keys_folder.as_ref().unwrap();
    fs::rename(keys.join("prod.keys"), keys.join("PrOd.KeYs")).unwrap();
    fs::create_dir_all(data.join("work/ncas")).unwrap();
    fs::write(data.join("work/ncas/derived"), b"derived").unwrap();
    assert_eq!(
        management::cleanup(&data, "work/ncas", &settings, &stop()).unwrap(),
        7
    );
}

#[test]
fn cleanup_preserves_files_when_cancelled_busy_or_a_previous_stage_needs_review() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    fs::create_dir_all(data.join("work/downloads")).unwrap();
    fs::write(data.join("work/downloads/keep"), b"keep").unwrap();
    let settings = Settings::default();
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(data.join("work/.workflow.lock"))
        .unwrap();
    lock_file(&lock).unwrap();
    assert!(management::cleanup(&data, "work/downloads", &settings, &stop()).is_err());
    drop(lock);
    assert!(management::cleanup(&data, "rebuildable", &settings, &AtomicBool::new(true)).is_err());
    let retained = data.join(format!(".cleanup-work-downloads-{}", std::process::id()));
    fs::create_dir(&retained).unwrap();
    fs::write(retained.join("keep"), b"older cleanup").unwrap();
    assert!(management::cleanup(&data, "work/downloads", &settings, &stop()).is_err());
    assert_eq!(fs::read(retained.join("keep")).unwrap(), b"older cleanup");
    assert_eq!(fs::read(data.join("work/downloads/keep")).unwrap(), b"keep");
}

#[cfg(unix)]
#[test]
fn granular_cleanup_refuses_linked_ancestors() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(outside.join("cache/gamecode")).unwrap();
    fs::write(outside.join("cache/gamecode/keep"), b"keep").unwrap();
    fs::create_dir_all(data.join("work")).unwrap();
    std::os::unix::fs::symlink(&outside, data.join("work/built")).unwrap();
    assert!(
        management::cleanup(
            &data,
            "work/built/cache/gamecode",
            &Settings::default(),
            &stop()
        )
        .is_err()
    );
    assert!(outside.join("cache/gamecode/keep").is_file());
}

#[test]
fn install_verifies_release_and_preserves_existing_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("release");
    fs::create_dir(&source).unwrap();
    let mut files = BTreeMap::new();
    for (name, bytes) in [
        (
            "Savage Wind Companion.exe",
            b"synthetic executable".as_slice(),
        ),
        ("LICENSE", b"synthetic license".as_slice()),
    ] {
        let path = source.join(name);
        fs::write(&path, bytes).unwrap();
        files.insert(name.into(), (bytes.len() as u64, sha256(&path).unwrap()));
    }
    atomic_json(
        &source.join("launcher-package.json"),
        &updater::Package {
            schema: 1,
            version: env!("CARGO_PKG_VERSION").into(),
            target: "windows-x64".into(),
            files,
        },
    )
    .unwrap();
    let settings = Settings {
        schema: 1,
        library: Some(tmp.path().join("selected game folder")),
        ..Default::default()
    };
    let destination = tmp.path().join("installed");
    let executable = install::copy_release(&source, &destination, &settings).unwrap();
    assert_eq!(fs::read(executable).unwrap(), b"synthetic executable");
    assert_eq!(
        Settings::load(&destination.join("companion-data"))
            .unwrap()
            .library,
        settings.library
    );
    assert!(!source.join("companion-data").exists());
    fs::write(destination.join("keep"), b"existing data").unwrap();
    assert!(install::copy_release(&source, &destination, &settings).is_err());
    assert_eq!(
        fs::read(destination.join("keep")).unwrap(),
        b"existing data"
    );
    fs::write(source.join("Savage Wind Companion.exe"), b"tampered").unwrap();
    let rejected = tmp.path().join("rejected");
    assert!(install::copy_release(&source, &rejected, &settings).is_err());
    assert!(!rejected.exists());
}

#[test]
fn build_channels_belong_to_the_matching_retained_version() {
    let tmp = tempfile::tempdir().unwrap();
    let build = build_fixture(tmp.path());
    atomic_json(
        &build.root.join("companion-build.json"),
        &serde_json::json!({"version":build.version,"channel":"preview"}),
    )
    .unwrap();
    assert_eq!(
        builds(tmp.path()).unwrap()[0].channel.as_deref(),
        Some("preview")
    );
    atomic_json(
        &build.root.join("companion-build.json"),
        &serde_json::json!({"version":"different-version","channel":"stable"}),
    )
    .unwrap();
    assert!(builds(tmp.path()).unwrap()[0].channel.is_none());
}

#[test]
fn game_defaults_to_preview_without_changing_saved_channels() {
    let defaults = Settings::default();
    assert_eq!(defaults.game_channel, Channel::Preview);
    assert_eq!(defaults.launcher_channel, Channel::Stable);
    let legacy: Settings = serde_json::from_str(r#"{"schema":1}"#).unwrap();
    assert_eq!(legacy.game_channel, Channel::Preview);
    let explicit: Settings =
        serde_json::from_str(r#"{"schema":1,"game_channel":"Stable"}"#).unwrap();
    assert_eq!(explicit.game_channel, Channel::Stable);
}

#[test]
fn missing_launch_component_identifies_the_component() {
    let root = tempfile::tempdir().unwrap();
    let build = build_fixture(root.path());
    fs::remove_file(build.root.join("runtime/extracted/swgame.dll.id")).unwrap();
    let error = verify_build(&build, false, &stop()).unwrap_err();
    assert!(format!("{error:#}").contains("extracted/swgame.dll.id"));
}

#[test]
fn build_inputs_survive_restart_without_changing_destination_or_saves() {
    let tmp = tempfile::tempdir().unwrap();
    let build = build_fixture(tmp.path());
    let inputs = BuildInputs {
        source: "synthetic-games".into(),
        keys_folder: "synthetic-keys".into(),
        base: "synthetic-games/base.nsp".into(),
        update: "synthetic-games/update.nsp".into(),
        dlc: vec![
            "synthetic-games/dlc1.nsp".into(),
            "synthetic-games/dlc2.nsp".into(),
        ],
    };
    let mut settings = Settings {
        library: Some(tmp.path().into()),
        selected: Some(build.version.clone()),
        save_source: Some("synthetic-saves".into()),
        ..Default::default()
    };
    assert!(!settings.reuse_build_inputs(&build).unwrap());
    atomic_json(&build.root.join("companion-inputs.json"), &inputs).unwrap();
    assert!(settings.reuse_build_inputs(&build).unwrap());
    settings.save(tmp.path()).unwrap();
    let loaded = Settings::load(tmp.path()).unwrap();
    assert_eq!(loaded.source, Some(inputs.source));
    assert_eq!(loaded.keys_folder, Some(inputs.keys_folder));
    assert_eq!(loaded.base, Some(inputs.base));
    assert_eq!(loaded.update, Some(inputs.update));
    assert_eq!(loaded.dlc, inputs.dlc);
    assert_eq!(loaded.library, Some(tmp.path().into()));
    assert_eq!(loaded.save_source, Some("synthetic-saves".into()));
    assert_eq!(loaded.selected, Some(build.version));
}

#[test]
fn inspection_remembers_exact_packages_and_preserves_choices_on_partial_results() {
    let mut settings = Settings::default();
    let selection = serde_json::json!({
        "base": "synthetic/base.nsp", "update": "synthetic/update.nsp",
        "dlc1": "synthetic/a.nsp", "dlc2": "synthetic/b.nsp"
    });
    settings.remember_selection(&selection);
    assert_eq!(
        settings.base.as_deref(),
        Some(Path::new("synthetic/base.nsp"))
    );
    assert_eq!(settings.dlc.len(), 2);
    settings.remember_selection(&serde_json::json!({"base":"incomplete.nsp"}));
    assert_eq!(
        settings.base.as_deref(),
        Some(Path::new("synthetic/base.nsp"))
    );
}

#[test]
fn cleanup_preserves_sources_used_only_by_a_retained_build() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("data");
    let work = data.join("work/ncas");
    fs::create_dir_all(&work).unwrap();
    let build = build_fixture(&tmp.path().join("library"));
    let base = work.join("remembered-base.nsp");
    fs::write(&base, b"synthetic package").unwrap();
    let inputs = BuildInputs {
        source: work.clone(),
        keys_folder: "synthetic-keys".into(),
        base: base.clone(),
        update: "synthetic-update.nsp".into(),
        dlc: vec![],
    };
    atomic_json(&build.root.join("companion-inputs.json"), &inputs).unwrap();
    let settings = Settings {
        library: Some(tmp.path().join("library")),
        ..Default::default()
    };
    assert!(management::cleanup(&data, "work/ncas", &settings, &stop()).is_err());
    assert_eq!(fs::read(base).unwrap(), b"synthetic package");
}

#[test]
fn nightly_requires_the_reviewed_package_snapshot_and_is_never_latest_prerelease() {
    let policy: serde_json::Value =
        serde_json::from_str(include_str!("../../recipes/game-releases.json")).unwrap();
    let mut nightly = Release {
        tag_name: "nightly".into(),
        prerelease: true,
        draft: false,
        html_url: "https://example.invalid/nightly".into(),
        assets: policy["nightly"]["assets"]
            .as_object()
            .unwrap()
            .values()
            .map(|a| Asset {
                name: a["name"].as_str().unwrap().into(),
                browser_download_url: "https://example.invalid/package".into(),
                digest: Some(format!("sha256:{}", a["sha256"].as_str().unwrap())),
                size: 1,
            })
            .collect(),
    };
    for target in ["windows-x64", "linux-x64", "linux-arm64"] {
        assert!(reviewed_game_release_for(&nightly, target));
    }
    assert!(!reviewed_game_release_for(&nightly, "macos-arm64"));
    let version = game_release_version(&nightly).unwrap();
    assert!(is_newer_game_release("0.7.0-beta.1-abcdef012345", &version));
    assert!(!is_newer_game_release(
        &format!("{version}-abcdef012345"),
        &version
    ));
    assert!(select_release(&[nightly.clone()], Channel::Preview).is_none());
    let windows = nightly
        .assets
        .iter_mut()
        .find(|a| a.name.ends_with("windows.zip"))
        .unwrap();
    windows.digest = Some(format!("sha256:{}", "00".repeat(32)));
    assert!(!reviewed_game_release_for(&nightly, "windows-x64"));
    nightly.assets.clear();
    assert!(!reviewed_game_release_for(&nightly, "windows-x64"));
}
