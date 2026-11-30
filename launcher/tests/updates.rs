use savage_wind_companion::{Asset, Channel, Settings, updater};
use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Write},
};

fn release(tag: &str, prerelease: bool) -> updater::PublishedRelease {
    updater::PublishedRelease {
        tag_name: tag.into(),
        draft: false,
        prerelease,
        published_at: Some("synthetic".into()),
        assets: vec![Asset {
            name: "Savage-Wind-Companion-preview-windows-x64.zip".into(),
            browser_download_url: "https://example.invalid/companion.zip".into(),
            digest: Some(format!("sha256:{}", "ab".repeat(32))),
            size: 1024,
        }],
    }
}

#[test]
fn published_companion_updates_respect_channels_semver_and_publication() {
    let stable = release("v1.0.0", false);
    let beta9 = release("v2.0.0-beta.9", true);
    let beta10 = release("v2.0.0-beta.10", true);
    let mut draft = release("v8.0.0", false);
    draft.draft = true;
    let mut unpublished = release("v7.0.0", false);
    unpublished.published_at = None;
    let mut flagged = release("v6.0.0", true);
    flagged.assets[0].name = "unrelated-linux-package.zip".into();
    let releases = [stable, beta9, beta10, draft, unpublished, flagged];
    assert_eq!(
        updater::select_published(&releases, Channel::Stable)
            .unwrap()
            .unwrap()
            .version,
        "1.0.0"
    );
    assert_eq!(
        updater::select_published(&releases, Channel::Preview)
            .unwrap()
            .unwrap()
            .version,
        "2.0.0-beta.10"
    );
    assert!(
        updater::select_published(
            &[release(env!("CARGO_PKG_VERSION"), false)],
            Channel::Preview
        )
        .unwrap()
        .is_none()
    );
    assert!(
        updater::select_published(&[release("1.0.0", true)], Channel::Stable)
            .unwrap()
            .is_none()
    );
}

#[test]
fn latest_release_needs_one_bounded_https_package_with_a_published_digest() {
    let stable = release("v1.0.0", false);
    for bad in 0..5 {
        let mut next = release("v2.0.0", false);
        match bad {
            0 => next.assets[0].digest = None,
            1 => next.assets[0].digest = Some("sha256:invalid".into()),
            2 => next.assets[0].browser_download_url = "http://example.invalid/update.zip".into(),
            3 => next.assets[0].size = 256 * 1024 * 1024 + 1,
            _ => next.assets.push(next.assets[0].clone()),
        }
        // A broken newer release cannot be reported as up-to-date or replaced
        // silently with an older package.
        assert!(updater::select_published(&[stable.clone(), next], Channel::Stable).is_err());
    }
    let mut linux = release("v3.0.0", false);
    linux.assets[0].name = "Savage-Wind-Companion-linux-x64.zip".into();
    assert!(
        updater::select_published(&[linux], Channel::Preview)
            .unwrap()
            .is_none()
    );
}

#[test]
fn old_preferences_enable_startup_checks_without_an_update_feed() {
    let settings: Settings =
        serde_json::from_str(r#"{"schema":1,"automatic_updates":true}"#).unwrap();
    assert!(settings.check_updates_on_start);
    assert!(settings.update_feed.is_none());
    let settings: Settings =
        serde_json::from_str(r#"{"schema":1,"check_updates_on_start":false}"#).unwrap();
    assert!(!settings.check_updates_on_start);
}

#[test]
fn update_and_install_admit_public_documentation_but_reject_private_payloads() {
    for name in [
        "CREDITS.md",
        "PRIVACY.md",
        "USAGE.md",
        "Targets-and-Steam-Deck.md",
        "dependency-licenses/example/LICENSE",
    ] {
        assert!(updater::allowed_package_file(name));
    }
    for name in [
        "companion-data/settings.json",
        "dependency-licenses/../settings.json",
        "prod.keys",
        "userdata/save",
        "build-manifest.json",
        "/LICENSE",
    ] {
        assert!(!updater::allowed_package_file(name));
    }
    let temp = tempfile::tempdir().unwrap();
    let contents = [
        ("Savage Wind Companion.exe", "synthetic executable"),
        ("LICENSE", "synthetic license"),
        ("CREDITS.md", "synthetic credits"),
        ("Targets-and-Steam-Deck.md", "synthetic guide"),
    ];
    let source = temp.path().join("source");
    fs::create_dir(&source).unwrap();
    let mut files = BTreeMap::new();
    for (name, value) in contents {
        fs::write(source.join(name), value).unwrap();
        files.insert(
            name.into(),
            (
                value.len() as u64,
                savage_wind_companion::sha256(&source.join(name)).unwrap(),
            ),
        );
    }
    let package = updater::Package {
        schema: 1,
        version: env!("CARGO_PKG_VERSION").into(),
        target: "windows-x64".into(),
        files: files.clone(),
    };
    savage_wind_companion::atomic_json(&source.join("launcher-package.json"), &package).unwrap();
    savage_wind_companion::install::copy_release(
        &source,
        &temp.path().join("installed"),
        &Settings::default(),
    )
    .unwrap();
    let package = updater::Package {
        version: "1.0.0".into(),
        ..package
    };
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, value) in contents {
        zip.start_file(name, zip::write::FileOptions::default())
            .unwrap();
        zip.write_all(value.as_bytes()).unwrap();
    }
    zip.start_file("launcher-package.json", zip::write::FileOptions::default())
        .unwrap();
    zip.write_all(&serde_json::to_vec(&package).unwrap())
        .unwrap();
    let archive = temp.path().join("update.zip");
    fs::write(&archive, zip.finish().unwrap().into_inner()).unwrap();
    let (stage, _) = updater::stage(&archive, &temp.path().join("data")).unwrap();
    assert_eq!(
        fs::read_to_string(stage.join("CREDITS.md")).unwrap(),
        "synthetic credits"
    );
}
