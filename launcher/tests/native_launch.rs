#![cfg(windows)]
//! Explicit real-runtime check; never runs in the synthetic service suite.
use savage_wind_companion::*;
use std::{
    path::PathBuf,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

#[link(name = "user32")]
unsafe extern "system" {
    fn EnumWindows(
        callback: Option<unsafe extern "system" fn(isize, isize) -> i32>,
        data: isize,
    ) -> i32;
    fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
    fn IsWindowVisible(window: isize) -> i32;
    fn GetWindowTextW(window: isize, text: *mut u16, count: i32) -> i32;
    fn PostMessageW(window: isize, message: u32, wparam: usize, lparam: isize) -> i32;
}
struct OwnedGame(std::process::Child);
impl Drop for OwnedGame {
    fn drop(&mut self) {
        if self.0.try_wait().ok().flatten().is_none() {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
struct Windows {
    process: u32,
    observed: bool,
    close: bool,
    configuration: bool,
}
#[repr(C)]
struct ModuleEntry {
    header: [u32; 5],
    base: *mut u8,
    size: u32,
    module: isize,
    name: [u16; 256],
    path: [u16; 260],
}
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateToolhelp32Snapshot(flags: u32, process: u32) -> isize;
    fn Module32FirstW(snapshot: isize, entry: *mut ModuleEntry) -> i32;
    fn Module32NextW(snapshot: isize, entry: *mut ModuleEntry) -> i32;
    fn CloseHandle(handle: isize) -> i32;
}
fn game_library_loaded(process: u32) -> bool {
    let snapshot = unsafe { CreateToolhelp32Snapshot(0x18, process) };
    if snapshot == -1 {
        return false;
    }
    let mut entry: ModuleEntry = unsafe { std::mem::zeroed() };
    entry.header[0] = std::mem::size_of::<ModuleEntry>() as u32;
    let mut next = unsafe { Module32FirstW(snapshot, &mut entry) };
    let mut loaded = false;
    while next != 0 {
        let length = entry.name.iter().position(|c| *c == 0).unwrap_or(256);
        if String::from_utf16_lossy(&entry.name[..length]).eq_ignore_ascii_case("swgame.dll") {
            loaded = true;
            break;
        }
        next = unsafe { Module32NextW(snapshot, &mut entry) };
    }
    unsafe { CloseHandle(snapshot) };
    loaded
}
unsafe extern "system" fn visit(window: isize, data: isize) -> i32 {
    let state = unsafe { &mut *(data as *mut Windows) };
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    if process == state.process && unsafe { IsWindowVisible(window) } != 0 {
        state.observed = true;
        let mut title = [0u16; 256];
        let length = unsafe { GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32) };
        if length > 0
            && String::from_utf16_lossy(&title[..length as usize]).contains("Configuration")
        {
            state.configuration = true;
        }
        if state.close {
            unsafe { PostMessageW(window, 0x10, 0, 0) };
        }
    }
    1
}

fn seed_imported_saves(scratch: &std::path::Path) -> usize {
    let Some(source) = std::env::var_os("SWC_NATIVE_SAVE_SOURCE") else {
        return 0;
    };
    let source = PathBuf::from(source);
    let target = scratch.join("userdata/saves");
    for entry in walkdir::WalkDir::new(&source).follow_links(false) {
        let entry = entry.unwrap();
        assert!(
            !entry.file_type().is_symlink(),
            "Test saves cannot contain links"
        );
        let relative = entry.path().strip_prefix(&source).unwrap();
        let destination = target.join(relative);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&destination).unwrap();
        } else {
            std::fs::copy(entry.path(), &destination).unwrap();
            assert_eq!(sha256(entry.path()).unwrap(), sha256(&destination).unwrap());
        }
    }
    std::fs::read_dir(target.join("save_0"))
        .unwrap()
        .filter_map(Result::ok)
        .filter(|p| {
            p.file_name()
                .to_string_lossy()
                .chars()
                .all(|c| c.is_ascii_digit())
                && p.path().join("game_data.sav").is_file()
        })
        .count()
}

#[test]
#[ignore = "Requires an explicitly selected verified game and isolated NAS user-data directory"]
fn verified_runtime_opens_and_closes_with_isolated_saves() {
    let library = PathBuf::from(
        std::env::var_os("SWC_GAME_LIBRARY").expect("Select the existing game library"),
    );
    let scratch = PathBuf::from(
        std::env::var_os("SWC_GAME_TEST_LIBRARY").expect("Select isolated test user data"),
    );
    assert!(scratch.to_string_lossy().contains(".scratch"));
    assert!(
        !scratch.exists(),
        "The integration test must use a new user-data folder"
    );
    let build = builds(&library)
        .unwrap()
        .into_iter()
        .find(|b| b.current)
        .expect("A current verified game is required");
    verify_build(&build, false, &AtomicBool::new(false)).unwrap();
    // Match a completed installation's prepared cache, while keeping all saves
    // and settings separate. A setup window alone does not prove the DLL loads.
    let prepared_cache = library.join("userdata/cache");
    if prepared_cache.is_dir() {
        use std::os::windows::process::CommandExt;
        let status = std::process::Command::new("robocopy.exe")
            .arg(&prepared_cache)
            .arg(scratch.join("userdata/cache"))
            .args([
                "/E",
                "/COPY:DAT",
                "/DCOPY:DAT",
                "/XJ",
                "/MT:16",
                "/R:1",
                "/W:1",
                "/NP",
                "/NFL",
                "/NDL",
            ])
            .creation_flags(0x08000000)
            .status()
            .unwrap();
        assert!(
            status.code().is_some_and(|code| code < 8),
            "Prepared cache copy failed"
        );
    }
    let save_slots = seed_imported_saves(&scratch);
    let mut child = OwnedGame(launch(&build, &scratch, false).unwrap());
    let start = Instant::now();
    let mut ready: Option<Instant> = None;
    let mut windows = Windows {
        process: child.0.id(),
        observed: false,
        close: false,
        configuration: false,
    };
    loop {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "Game exited during startup; inspect the retained runtime log"
        );
        windows.observed = false;
        unsafe { EnumWindows(Some(visit), &mut windows as *mut Windows as isize) };
        if windows.observed && game_library_loaded(child.0.id()) {
            if ready.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(30) {
                break;
            }
        } else {
            ready = None;
        }
        assert!(
            start.elapsed() < Duration::from_secs(300),
            "Compiled game DLL did not remain loaded with a visible window"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(windows.observed, "No visible game window was observed");
    windows.close = true;
    unsafe { EnumWindows(Some(visit), &mut windows as *mut Windows as isize) };
    let closing = Instant::now();
    let status = loop {
        if let Some(status) = child.0.try_wait().unwrap() {
            break status;
        }
        assert!(
            closing.elapsed() < Duration::from_secs(10),
            "Owned game did not close normally"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(status.success(), "Game returned an error on normal close");
    let results = PathBuf::from(
        std::env::var_os("CODEX_TEST_RESULTS_DIR").expect("Use the approved test launcher"),
    );
    atomic_json(&results.join("native-launch.json"),&serde_json::json!({"window_observed":true,"game_library_loaded":true,"stable_seconds":30,"total_seconds":start.elapsed().as_secs(),"normal_close":true,"isolated_userdata":true,"copied_save_slots":save_slots})).unwrap();
}

#[test]
#[ignore = "Requires an explicitly selected verified game and isolated NAS user-data directory"]
fn configuration_opens_the_upstream_screen_with_isolated_saves() {
    let library = PathBuf::from(
        std::env::var_os("SWC_GAME_LIBRARY").expect("Select the existing game library"),
    );
    let scratch = PathBuf::from(
        std::env::var_os("SWC_CONFIG_TEST_LIBRARY")
            .expect("Select isolated configuration user data"),
    );
    assert!(scratch.to_string_lossy().contains(".scratch"));
    assert!(!scratch.exists(), "Use a new configuration test folder");
    let build = builds(&library)
        .unwrap()
        .into_iter()
        .find(|b| b.current)
        .unwrap();
    verify_build(&build, false, &AtomicBool::new(false)).unwrap();
    let save_slots = seed_imported_saves(&scratch);
    if save_slots > 0 {
        let output = PathBuf::from(std::env::var_os("CODEX_OUTPUT_DIR").unwrap());
        backup_saves(
            &scratch.join("userdata/saves"),
            &output,
            &AtomicBool::new(false),
        )
        .unwrap();
    }
    let mut child = OwnedGame(launch(&build, &scratch, true).unwrap());
    let start = Instant::now();
    let mut windows = Windows {
        process: child.0.id(),
        observed: false,
        close: false,
        configuration: false,
    };
    loop {
        assert!(
            child.0.try_wait().unwrap().is_none(),
            "Configuration exited before its window appeared"
        );
        unsafe { EnumWindows(Some(visit), &mut windows as *mut Windows as isize) };
        if windows.configuration {
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "The upstream Configuration window did not appear"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    // The process stays owned while Configuration is open; it can start the game
    // without an untracked helper exiting and making Companion appear idle.
    std::thread::sleep(Duration::from_secs(2));
    assert!(child.0.try_wait().unwrap().is_none());
    windows.close = true;
    unsafe { EnumWindows(Some(visit), &mut windows as *mut Windows as isize) };
    let closing = Instant::now();
    let exit = loop {
        if let Some(exit) = child.0.try_wait().unwrap() {
            break exit;
        }
        assert!(
            closing.elapsed() < Duration::from_secs(15),
            "Configuration did not close normally"
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    assert!(exit.success());
    let results = PathBuf::from(std::env::var_os("CODEX_TEST_RESULTS_DIR").unwrap());
    atomic_json(&results.join("native-configuration.json"), &serde_json::json!({"configuration_window_observed":true,"process_tracked":true,"normal_close":true,"isolated_userdata":true,"copied_save_slots":save_slots})).unwrap();
}
