#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use eframe::egui::{self, Color32, RichText, Vec2};
mod app_icon;
mod build_progress;
mod save_preview;
mod visual;
mod font_assets {
    include!(concat!(env!("OUT_DIR"), "/fonts.rs"));
}
use savage_wind_companion::*;
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU8, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

use visual::{MINT, MUTED};
const CARD: Color32 = Color32::from_rgb(31, 38, 46);

fn remaining_seconds(elapsed: f64, start: f32, fraction: f32, samples: u32) -> Option<u64> {
    let advanced = (fraction - start) as f64;
    if elapsed < 3. || samples < 3 || advanced < 0.02 || fraction >= 1. {
        return None;
    }
    let seconds = elapsed * (1. - fraction as f64) / advanced;
    seconds.is_finite().then_some(seconds.ceil() as u64)
}
fn clock_label(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
#[derive(Clone, Copy, PartialEq)]
enum Page {
    Home,
    Setup,
    Saves,
    Storage,
    Settings,
}
enum Done {
    Discovery(Discovery),
    Keys(Discovery),
    Builds(PathBuf, Vec<Build>),
    Storage(
        Vec<(String, u64)>,
        Vec<(PathBuf, u64)>,
        Vec<management::CleanupUsage>,
    ),
    Cleaned(u64),
    Exported(PathBuf),
    Verified(String),
    Launched(std::process::Child, bool),
    SetupComplete(PathBuf, Vec<Build>, String, AfterBuild),
    Operation(String),
    LauncherStaged(PathBuf, updater::Package),
    Installed(PathBuf, bool),
}
enum ConfirmAction {
    Cleanup(&'static str),
    RemoveBuild(Build, PathBuf),
    Install(PathBuf),
    LauncherUpdate(PathBuf, updater::Package),
    UpdateBuild(String, String),
}
struct Confirmation {
    title: String,
    message: String,
    action: ConfirmAction,
}
struct Launcher {
    data: PathBuf,
    settings: Settings,
    page: Page,
    builds: Vec<Build>,
    previous_build: Option<String>,
    discovery: Option<Discovery>,
    keys_discovery: Option<Discovery>,
    releases: Option<Vec<Release>>,
    game_update_target: Option<String>,
    sizes: Vec<(String, u64)>,
    build_sizes: Vec<(PathBuf, u64)>,
    cleanup_sizes: Vec<management::CleanupUsage>,
    storage_focus: Option<String>,
    cleanup_focus: bool,
    storage_scanned: bool,
    storage_scan_count: usize,
    receiver: Option<Receiver<anyhow::Result<Done>>>,
    cancel: Arc<AtomicBool>,
    status: String,
    activity: Vec<String>,
    settings_error: bool,
    child: Option<std::process::Child>,
    child_version: Option<String>,
    launch_receiver: Option<Receiver<anyhow::Result<Done>>>,
    build_progress: Option<build_progress::BuildProgress>,
    smoke: bool,
    started: Instant,
    smoke_frames: u32,
    visited: Arc<AtomicU8>,
    progress_events: Option<Receiver<Value>>,
    selection: Option<Value>,
    key_validation: Option<Value>,
    inspection_started: bool,
    save_report: Option<Value>,
    save_candidates: Vec<PathBuf>,
    save_stage: Option<PathBuf>,
    confirm_save_import: Option<PathBuf>,
    save_bundles: Value,
    save_preview_key: Option<PathBuf>,
    save_preview_textures: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    save_bundle_library: Option<PathBuf>,
    selected_save_bundle: Option<String>,
    delete_save_bundle: Option<String>,
    progress: Option<f32>,
    work_started: Option<Instant>,
    progress_timing: Option<(Instant, f32, u32)>,
    release_started: Option<Instant>,
    checked_at_start: bool,
    release_receiver: Option<Receiver<anyhow::Result<Vec<Release>>>>,
    release_error: Option<String>,
    release_checked: Option<Instant>,
    interaction_targets: [Option<egui::Pos2>; 6],
    launcher_receiver: Option<Receiver<anyhow::Result<Option<updater::Update>>>>,
    launcher_request: Option<(Channel, Option<String>)>,
    launcher_update: Option<updater::Update>,
    launcher_checked: bool,
    launcher_downloading: bool,
    companion_update_target: Option<egui::Pos2>,
    launcher_error: Option<String>,
    update_check_test: bool,
    update_target: Option<egui::Pos2>,
    launcher_staged: Option<(PathBuf, updater::Package)>,
    setup_step: usize,
    update_from: Option<String>,
    confirmation: Option<Confirmation>,
    capture: Option<PathBuf>,
    capture_requested: bool,
    interaction_test: bool,
    interaction_tick: usize,
    workflow_test: String,
    workflow_targets: [Option<egui::Pos2>; 6],
    home_card_height: f32,
    home_card_rects: [Option<egui::Rect>; 2],
    build_progress_target: Option<egui::Pos2>,
    build_navigation_checks: u8,
}
impl Launcher {
    fn new(context: &egui::Context, data: PathBuf, smoke: bool, visited: Arc<AtomicU8>) -> Self {
        let mut fonts = egui::FontDefinitions::default();
        if let (Some(regular), Some(semibold)) =
            (font_assets::FONT_REGULAR, font_assets::FONT_SEMIBOLD)
        {
            fonts.font_data.insert(
                "interface".into(),
                egui::FontData::from_static(regular).into(),
            );
            fonts.font_data.insert(
                "interface-semibold".into(),
                egui::FontData::from_static(semibold).into(),
            );
            fonts
                .families
                .get_mut(&egui::FontFamily::Proportional)
                .unwrap()
                .insert(0, "interface".into());
            fonts.families.insert(
                egui::FontFamily::Name("InterfaceBold".into()),
                vec!["interface-semibold".into(), "interface".into()],
            );
        } else {
            fonts.families.insert(
                egui::FontFamily::Name("InterfaceBold".into()),
                fonts.families[&egui::FontFamily::Proportional].clone(),
            );
        }
        context.set_fonts(fonts);
        let mut style = (*context.style()).clone();
        style.visuals = egui::Visuals::dark();
        style.visuals.panel_fill = visual::BG;
        style.visuals.window_fill = CARD;
        style.visuals.extreme_bg_color = Color32::from_rgb(16, 20, 26);
        style.visuals.selection.bg_fill = Color32::from_rgb(44, 76, 65);
        style.visuals.selection.stroke.color = MINT;
        style.visuals.override_text_color = Some(Color32::from_rgb(235, 239, 243));
        style.visuals.widgets.inactive.bg_fill = Color32::from_rgb(40, 49, 59);
        style.visuals.widgets.hovered.bg_fill = Color32::from_rgb(52, 69, 70);
        style.visuals.widgets.active.bg_fill = Color32::from_rgb(49, 88, 72);
        style.visuals.widgets.inactive.weak_bg_fill = Color32::from_rgb(38, 50, 60);
        style.visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(48, 73, 76);
        style.visuals.widgets.active.weak_bg_fill = Color32::from_rgb(43, 92, 74);
        style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1., visual::LINE);
        style.visuals.widgets.inactive.corner_radius = egui::CornerRadius::same(7);
        style.visuals.widgets.hovered.corner_radius = egui::CornerRadius::same(7);
        style.visuals.widgets.active.corner_radius = egui::CornerRadius::same(7);
        style.visuals.widgets.inactive.bg_stroke =
            egui::Stroke::new(1., Color32::from_rgb(53, 67, 78));
        style.spacing.item_spacing = Vec2::new(10.0, 8.0);
        style.spacing.button_padding = Vec2::new(13.0, 8.0);
        style.text_styles.insert(
            egui::TextStyle::Heading,
            egui::FontId::new(30.0, egui::FontFamily::Name("InterfaceBold".into())),
        );
        style
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(16.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, egui::FontId::proportional(16.0));
        style
            .text_styles
            .insert(egui::TextStyle::Small, egui::FontId::proportional(13.));
        context.set_style(style);
        let loaded = Settings::load(&data).map(|mut settings| {
            if settings.library.is_none() {
                settings.library = Some(suggested_library(&data));
            }
            settings
        });
        let settings_error = loaded.is_err();
        let status = match &loaded { Ok(_) => "Choose a source folder or add an existing installation.".into(), Err(_) => "Settings could not be read. The existing file was preserved; choose another data folder or repair it before saving.".into() };
        let mut app = Self {
            data,
            settings: loaded.unwrap_or_default(),
            page: Page::Home,
            builds: Vec::new(),
            previous_build: None,
            discovery: None,
            keys_discovery: None,
            releases: None,
            game_update_target: None,
            sizes: Vec::new(),
            build_sizes: Vec::new(),
            cleanup_sizes: Vec::new(),
            storage_focus: None,
            cleanup_focus: false,
            storage_scanned: false,
            storage_scan_count: 0,
            receiver: None,
            cancel: Arc::new(AtomicBool::new(false)),
            status,
            activity: Vec::new(),
            settings_error,
            child: None,
            child_version: None,
            launch_receiver: None,
            build_progress: None,
            smoke,
            started: Instant::now(),
            smoke_frames: 0,
            visited,
            progress_events: None,
            selection: None,
            key_validation: None,
            inspection_started: false,
            save_report: None,
            save_candidates: Vec::new(),
            save_stage: None,
            confirm_save_import: None,
            save_bundles: Value::Null,
            save_preview_key: None,
            save_preview_textures: Default::default(),
            save_bundle_library: None,
            selected_save_bundle: None,
            delete_save_bundle: None,
            progress: None,
            work_started: None,
            progress_timing: None,
            release_started: None,
            checked_at_start: false,
            release_receiver: None,
            release_error: None,
            release_checked: None,
            interaction_targets: [None; 6],
            launcher_receiver: None,
            launcher_request: None,
            launcher_update: None,
            launcher_checked: false,
            launcher_downloading: false,
            companion_update_target: None,
            launcher_error: None,
            update_check_test: false,
            update_target: None,
            launcher_staged: None,
            setup_step: 0,
            update_from: None,
            confirmation: None,
            capture: None,
            capture_requested: false,
            interaction_test: false,
            interaction_tick: 0,
            workflow_test: String::new(),
            workflow_targets: [None; 6],
            home_card_height: 250.,
            home_card_rects: [None; 2],
            build_progress_target: None,
            build_navigation_checks: 0,
        };
        if let Some(library) = app.settings.library.clone() {
            if library.join("versions").is_dir() {
                app.work("Reading installed builds", move |_| {
                    Ok(Done::Builds(library.clone(), builds(&library)?))
                });
            }
        }
        app
    }
    fn work(
        &mut self,
        label: &str,
        job: impl FnOnce(Arc<AtomicBool>) -> anyhow::Result<Done> + Send + 'static,
    ) {
        if self.receiver.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.cancel = Arc::new(AtomicBool::new(false));
        let cancel = self.cancel.clone();
        self.receiver = Some(rx);
        self.work_started = Some(Instant::now());
        self.progress = None;
        self.progress_timing = None;
        self.status = label.into();
        std::thread::spawn(move || {
            let _ = tx.send(job(cancel));
        });
    }
    fn save(&mut self) {
        if self.settings_error {
            return;
        }
        self.settings.schema = 1;
        if self.settings.save(&self.data).is_err() {
            self.status = "Could not save settings. Check application-folder permissions.".into();
        }
    }
    fn poll(&mut self) {
        if let Some(rx) = &self.launcher_receiver {
            let result = match rx.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(anyhow::anyhow!(
                    "Companion update check stopped; try again"
                ))),
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = result {
                self.launcher_receiver = None;
                if self.launcher_request.take()
                    != Some((
                        self.settings.launcher_channel,
                        self.settings.update_feed.clone(),
                    ))
                {
                    self.check_launcher_updates();
                } else {
                    self.launcher_checked = true;
                    match result {
                        Ok(update) => {
                            self.launcher_update = update;
                            self.launcher_error = None;
                        }
                        Err(error) => {
                            self.launcher_error = Some(error.to_string());
                        }
                    }
                }
            }
        }
        if let Some(rx) = &self.release_receiver {
            match rx.try_recv() {
                Ok(result) => {
                    self.release_receiver = None;
                    self.release_checked = Some(Instant::now());
                    match result {
                        Ok(found) => {
                            self.releases = Some(found);
                            if self.receiver.is_none() {
                                self.status = self.game_update_status();
                            }
                        }
                        Err(error) => {
                            self.release_error = Some(error.to_string());
                            if self.receiver.is_none() {
                                self.status = self.game_update_status();
                            }
                        }
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.release_receiver = None;
                    self.release_checked = Some(Instant::now());
                    self.release_error = Some("The release service stopped. Try again.".into());
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        let events: Vec<Value> = self
            .progress_events
            .as_ref()
            .map(|rx| rx.try_iter().collect())
            .unwrap_or_default();
        for event in events {
            if let Some(run) = &mut self.build_progress {
                run.event(&event);
            }
            match event["event"].as_str().unwrap_or_default() {
                "key-validation" => {
                    self.key_validation = Some(event.clone());
                }
                "selection" => {
                    self.settings.remember_selection(&event["selection"]);
                    self.save();
                    self.selection = Some(event["selection"].clone());
                }
                "save-candidates" => {
                    self.save_candidates = event["profiles"]
                        .as_array()
                        .map(|p| {
                            p.iter()
                                .filter_map(|p| p.as_str().map(PathBuf::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    self.save_report = None;
                    self.save_stage = None;
                }
                "save-preview" => {
                    self.save_report = Some(event["report"].clone());
                }
                "save-bundles" => {
                    self.save_bundles = event["report"].clone();
                    self.selected_save_bundle = self.save_bundles["active"]
                        .as_str()
                        .map(str::to_owned)
                        .or_else(|| {
                            self.save_bundles["bundles"]
                                .as_array()
                                .and_then(|b| b.first())
                                .and_then(|b| b["id"].as_str())
                                .map(str::to_owned)
                        });
                }
                "save-stage" => {
                    self.save_report = Some(event["report"].clone());
                    self.save_stage = event["report"]["stage"].as_str().map(PathBuf::from);
                }
                _ => {}
            }
            if let Some(message) = event["message"].as_str() {
                self.status = message.to_owned();
            } else if event["event"] == "step" {
                let step = event["step"].as_str().unwrap_or_default();
                let label = match step {
                    "copy-base" => "Preparing base game",
                    "copy-update" => "Preparing update",
                    "copy-dlc1" | "copy-dlc2" => "Preparing DLC",
                    "extract-exefs" | "extract-romfs" => "Preparing game files",
                    "extract-aoc1" | "extract-aoc2" => "Preparing DLC files",
                    "prepare" => "Building game",
                    "remote-package" => "Staging transfer to Steam Deck",
                    "remote-prepare" => "Transferring and preparing on Steam Deck",
                    "copy" => "Installing build",
                    "fingerprint-prepared" => "Verifying prepared game files",
                    _ => "Verifying setup",
                };
                self.status = format!(
                    "{label}{}",
                    if event["state"] == "done" || event["state"] == "skipped" {
                        " · Complete"
                    } else {
                        "…"
                    }
                );
            }
            let fraction = event["fraction"].as_f64().map(|n| n.clamp(0.0, 1.0) as f32);
            if event["event"] == "step"
                || (event["event"] == "progress" && fraction.is_none())
                || fraction.is_some_and(|n| self.progress.is_some_and(|old| n < old))
            {
                self.progress_timing = None;
            }
            if let Some(n) = fraction {
                let timing = self.progress_timing.get_or_insert((Instant::now(), n, 0));
                timing.2 += 1;
            }
            if fraction.is_some() || event["event"] == "step" || event["event"] == "progress" {
                self.progress = fraction;
            }
        }
        if let Some(rx) = &self.receiver {
            match rx.try_recv() {
                Ok(result) => {
                    self.receiver = None;
                    if let Some(run) = self
                        .build_progress
                        .as_mut()
                        .filter(|run| run.outcome == build_progress::Outcome::Running)
                    {
                        let (outcome, message) = match &result {
                            Ok(Done::SetupComplete(..)) => (
                                build_progress::Outcome::Complete,
                                "Build completed and verified. Your new build is ready to play."
                                    .into(),
                            ),
                            Err(error) => (
                                if self.cancel.load(Ordering::Relaxed) {
                                    build_progress::Outcome::Cancelled
                                } else {
                                    build_progress::Outcome::Failed
                                },
                                format!("{error:#}"),
                            ),
                            _ => (
                                build_progress::Outcome::Failed,
                                "Setup stopped without a verified build.".into(),
                            ),
                        };
                        run.finish(outcome, message);
                        if outcome == build_progress::Outcome::Complete {
                            let _ = atomic_json(
                                &self.data.join("build-timings.json"),
                                &run.history_record(),
                            );
                        }
                    }
                    match result {
                        Ok(Done::Discovery(found)) => {
                            self.status = format!(
                                "Found {} package candidates. Use Check files to validate content.",
                                found.packages.len()
                            );
                            self.discovery = Some(found);
                            if self.settings.keys_folder.is_some() {
                                self.start_worker("inspect", json!({}));
                            }
                        }
                        Ok(Done::Keys(found)) => {
                            self.status = format!(
                                "Found {} key files in the selected keys folder.",
                                found.keys.len()
                            );
                            self.keys_discovery = Some(found);
                            if self.settings.source.is_some() {
                                self.start_worker("inspect", json!({}));
                            }
                        }
                        Ok(Done::Builds(library, found)) => {
                            if self.settings.library.as_ref() != Some(&library) {
                                self.save_report = None;
                                self.save_stage = None;
                            }
                            self.invalidate_storage();
                            self.previous_build =
                                read_json::<Pointer>(&library.join("current.json"))
                                    .ok()
                                    .and_then(|p| p.previous);
                            self.settings.library = Some(library);
                            self.status = format!(
                                "Found {} installed builds. Verification runs before launch.",
                                found.len()
                            );
                            if self
                                .settings
                                .selected
                                .as_ref()
                                .is_none_or(|v| !found.iter().any(|b| &b.version == v))
                            {
                                self.settings.selected = found.first().map(|b| b.version.clone());
                            }
                            self.builds = found;
                            self.save();
                        }
                        Ok(Done::Operation(command)) => {
                            self.status = match command.as_str() {
                                "inspect" => {
                                    "Game content identified. Review the selections and install."
                                }
                                "fetch-releases" => "Upstream packages downloaded and verified. Game preparation is still required on the target device.",
                                "remote-probe" => "SSH connection and remote build storage checked.",
                                "remote-setup" => "Linux build verified and deployed on the remote device. The local default was preserved.",
                                "save-list" => "Save bundles loaded.",
                                "save-backup" => "Backup retained as a save bundle.",
                                "save-bundle-delete" => "Save bundle deleted.",
                                "save-bundle-stage" | "save-stage" => {
                                    "Save files prepared. Review and confirm the import."
                                }
                                "save-install" => {
                                    "Save files imported. Previous saves were retained as a backup."
                                }
                                "save-preview" => {
                                    "Save backup inspected. Review the detected format."
                                }
                                _ => "Operation completed.",
                            }
                            .into();
                            if command == "save-install" {
                                self.save_stage = None;
                                self.save_report = None;
                                self.confirm_save_import = None;
                            }
                            if ["build-change", "rollback", "repair"].contains(&command.as_str()) {
                                if let Some(library) = self.settings.library.clone() {
                                    self.work("Reading installed builds", move |_| {
                                        Ok(Done::Builds(library.clone(), builds(&library)?))
                                    });
                                }
                            }
                            self.save();
                        }
                        Ok(Done::SetupComplete(library, found, version, action)) => {
                            self.settings.selected = Some(version);
                            self.update_from = None;
                            self.previous_build =
                                read_json::<Pointer>(&library.join("current.json"))
                                    .ok()
                                    .and_then(|p| p.previous);
                            self.settings.library = Some(library);
                            self.builds = found;
                            self.page = Page::Home;
                            self.save();
                            self.status =
                                "Build completed and verified. Choose Configure & Play or Play."
                                    .into();
                            if let Some(configuration) = action.configuration().filter(|_| {
                                self.child_version.is_none() && self.launch_receiver.is_none()
                            }) {
                                self.launch_selected(configuration);
                            }
                        }
                        Ok(Done::Storage(sizes, build_sizes, cleanup_sizes)) => {
                            self.sizes = sizes;
                            self.build_sizes = build_sizes;
                            self.cleanup_sizes = cleanup_sizes;
                            self.status = "Storage scan completed.".into();
                        }
                        Ok(Done::Cleaned(bytes)) => {
                            self.status = format!(
                                "Cleanup completed: {} removed. Installed builds, source files and saves were kept.",
                                format_bytes(bytes)
                            );
                        }
                        Ok(Done::Exported(path)) => {
                            self.status = format!("Save files exported: {}", path.display());
                        }
                        Ok(Done::Verified(version)) => {
                            self.status = format!("Build verified: {version}");
                        }
                        Ok(Done::LauncherStaged(path, package)) => {
                            self.status = format!(
                                "Launcher {} is ready. Restart to apply it.",
                                package.version
                            );
                            self.launcher_downloading = false;
                            self.launcher_staged = Some((path, package));
                            self.confirm_companion_update();
                        }
                        Ok(Done::Installed(path, shortcut)) => {
                            self.status=if shortcut { "Companion installed. A Start menu shortcut was created." } else { "Companion installed. An existing or unavailable shortcut was left unchanged." }.into();
                            let _ = open_folder(path.parent().unwrap());
                        }
                        Ok(Done::Launched(child, configuration)) => {
                            self.child = Some(child);
                            self.status = if configuration { "Savage Wind Configuration opened. Choose Play there to start the game." } else { "Game started directly." }.into();
                        }
                        Err(error) => {
                            self.launcher_downloading = false;
                            self.status = format!("Operation stopped: {error:#}");
                        }
                    }
                    self.activity.insert(0, self.status.clone());
                    self.activity.truncate(5);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.receiver = None;
                    self.status = "Background task stopped unexpectedly.".into();
                    if let Some(run) = self
                        .build_progress
                        .as_mut()
                        .filter(|run| run.outcome == build_progress::Outcome::Running)
                    {
                        run.finish(build_progress::Outcome::Failed, self.status.clone());
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.launch_receiver {
            match rx.try_recv() {
                Ok(result) => {
                    self.launch_receiver = None;
                    match result {
                        Ok(Done::Launched(child, configuration)) => {
                            self.child = Some(child);
                            if self.receiver.is_none() {
                                self.status = if configuration {
                                    "Game configuration opened."
                                } else {
                                    "Game started."
                                }
                                .into();
                            }
                        }
                        Err(error) => {
                            self.child_version = None;
                            self.status = format!("Could not launch game: {error:#}");
                            self.activity.insert(0, self.status.clone());
                        }
                        _ => unreachable!(),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.launch_receiver = None;
                    self.child_version = None;
                    self.status = "Game launch task stopped unexpectedly.".into();
                }
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(child) = &mut self.child {
            if let Ok(Some(code)) = child.try_wait() {
                self.status = format!("Savage Wind closed ({code}).");
                self.child = None;
                self.child_version = None;
            }
        }
    }
    fn start_worker(&mut self, command: &str, extra: Value) {
        self.start_worker_with_completion(command, extra, false);
    }
    fn reuse_selected_inputs(&mut self) -> bool {
        if let Some(build) = self.selected() {
            match self.settings.reuse_build_inputs(&build) {
                Ok(true) => {
                    self.selection = None;
                    self.inspection_started = false;
                    self.save();
                }
                Ok(false) => {}
                Err(error) => {
                    self.status = format!("Cannot restore this build's source choices: {error:#}");
                    return false;
                }
            }
        }
        true
    }
    fn new_build(&mut self) {
        let target = self.selected_game_release().map(|r| r.tag_name);
        if !self.reuse_selected_inputs() {
            return;
        }
        self.update_from = None;
        self.settings.release_version = target;
        self.setup_step = 0;
        self.page = Page::Setup;
        self.status =
            "Create a new build using the remembered game files, or choose different files.".into();
    }
    fn update_build(&mut self, version: String) {
        if self.receiver.is_some() || self.child_version.as_deref() == Some(&version) {
            return;
        }
        let Some(release) = self.newer_release_for(&version) else {
            self.status =
                "Choose a newer supported target version in Updates before updating this build."
                    .into();
            return;
        };
        self.confirmation = Some(Confirmation {
            title: "Update game build".into(),
            message: format!(
                "Update {} to {}?\n\nCompanion will use this build's remembered inputs, prepare and verify the selected version, then make it the default. The previous working build, original inputs, saves and settings are retained.",
                display_version(&version),
                release_choice_label(&release)
            ),
            action: ConfirmAction::UpdateBuild(version, release.tag_name),
        });
    }
    fn begin_build_update(&mut self, version: String, target: String) {
        if self.receiver.is_some() || self.child_version.as_deref() == Some(&version) {
            return;
        }
        let release = self.releases.as_ref().and_then(|releases| {
            releases
                .iter()
                .find(|r| {
                    r.tag_name == target
                        && !r.draft
                        && reviewed_game_release(r)
                        && game_release_version(r)
                            .is_some_and(|v| is_newer_game_release(&version, &v))
                })
                .cloned()
        });
        let Some(release) = release else {
            self.status = "The confirmed target is unavailable or unsupported. Check releases and choose a target again.".into();
            return;
        };
        self.settings.selected = Some(version.clone());
        if !self.reuse_selected_inputs() {
            return;
        }
        self.update_from = Some(version);
        self.settings.remote_build = false;
        self.settings.game_channel = if release.prerelease {
            Channel::Preview
        } else {
            Channel::Stable
        };
        self.game_update_target = Some(target.clone());
        self.settings.release_version = Some(target);
        self.save();
        if self.settings.source.as_ref().is_some_and(|p| p.is_dir())
            && self
                .settings
                .keys_folder
                .as_ref()
                .is_some_and(|p| p.is_dir())
            && self.settings.base.as_ref().is_none_or(|p| p.is_file())
            && self.settings.update.as_ref().is_none_or(|p| p.is_file())
            && self.settings.dlc.iter().all(|p| p.is_file())
        {
            self.start_setup();
        } else {
            self.setup_step = 0;
            self.page = Page::Setup;
            self.status =
                "Select source folders once; Companion will remember them for this build.".into();
        }
    }
    fn start_setup(&mut self) {
        if self.settings.remote_build
            && (self.settings.remote_host.trim().is_empty()
                || self.settings.remote_root.trim().is_empty())
        {
            self.status =
                "Enter the Deck's SSH alias and dedicated remote folder in Build options first."
                    .into();
            return;
        }
        if let Some(release) = self.selected_game_release() {
            let target = if self.settings.remote_build {
                "linux-x64"
            } else {
                "windows-x64"
            };
            if !reviewed_game_release_for(&release, target) {
                self.status =
                    "Choose a reviewed preparation version for this target before continuing."
                        .into();
                return;
            }
        }
        if let Some(version) = &self.update_from {
            let candidate = self.selected_game_release().map(|r| r.tag_name);
            if !candidate
                .as_deref()
                .and_then(|tag| self.releases.as_ref()?.iter().find(|r| &r.tag_name == tag))
                .and_then(game_release_version)
                .is_some_and(|target| is_newer_game_release(version, &target))
            {
                self.status = "Choose a newer release to update this build. Use Verify files to check the installed version.".into();
                return;
            }
        }
        let activate =
            self.child_version.is_none() && (self.update_from.is_some() || self.builds.is_empty());
        self.start_worker_with_completion("setup", json!({"activate": activate}), true);
    }
    fn start_worker_with_completion(&mut self, command: &str, extra: Value, interactive: bool) {
        if self.receiver.is_some()
            || (self.child_version.is_some()
                && match command {
                    "inspect" => false,
                    "setup" => self.update_from == self.child_version,
                    _ => true,
                })
        {
            return;
        }
        if command == "inspect" {
            self.inspection_started = true;
        }
        if command == "inspect" || command == "setup" {
            self.selection = None;
            self.key_validation = None;
        }
        if command != "inspect" {
            self.invalidate_storage();
        }
        let mut job = serde_json::to_value(&self.settings).unwrap();
        job["channel"] = json!(self.settings.game_channel.label().to_lowercase());
        let release = self.selected_game_release();
        job["release"] = json!(
            release
                .as_ref()
                .map(|r| &r.tag_name)
                .or(self.settings.release_version.as_ref())
        );
        if let Some(release) = release {
            job["channel"] = json!(if release.prerelease {
                "preview"
            } else {
                "stable"
            });
        }
        if let Some(folder) = &self.settings.working_folder {
            job["work"] = json!(folder);
        }
        if let Some(extra) = extra.as_object() {
            for (key, value) in extra {
                job[key] = value.clone();
            }
        }
        let remote_build = job["remote_build"].as_bool().unwrap_or(false);
        if command == "setup" && remote_build {
            job["target"] = json!("linux-x64");
        }
        let data = self.data.clone();
        let library = self.settings.library.clone();
        let action = self.settings.after_first_build.for_setup(
            library
                .as_ref()
                .is_some_and(|p| !p.join("current.json").exists()),
            interactive,
        );
        let command = command.to_owned();
        if command == "setup" && !remote_build {
            let target = self.update_from.clone().or_else(|| {
                (!interactive)
                    .then(|| self.settings.selected.clone())
                    .flatten()
            });
            let mut run = build_progress::BuildProgress::new(target);
            run.load_history(&self.data, self.settings.library.as_deref());
            self.build_progress = Some(run);
        }
        let (tx, rx) = mpsc::channel();
        self.progress_events = Some(rx);
        self.work("Preparing managed tools", move |cancel| {
            let completed_version = engine::run(&data, &command, job, tx, cancel.clone())?;
            if command == "setup" && remote_build {
                return Ok(Done::Operation("remote-setup".into()));
            }
            if command == "setup" {
                let library = library
                    .ok_or_else(|| anyhow::anyhow!("The completed build location is missing"))?;
                let found = builds(&library)?;
                let version = completed_version.ok_or_else(|| {
                    anyhow::anyhow!("The worker did not report a completed build")
                })?;
                anyhow::ensure!(
                    found.iter().any(|b| b.version == version),
                    "The completed build was not found after setup"
                );
                Ok(Done::SetupComplete(
                    library,
                    found,
                    version,
                    if cancel.load(Ordering::Relaxed) {
                        AfterBuild::Stay
                    } else {
                        action
                    },
                ))
            } else {
                Ok(Done::Operation(command))
            }
        });
    }
    fn pick_source(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose game source folder")
            .pick_folder()
        {
            if self.settings.source.as_ref() != Some(&folder) {
                self.settings.base = None;
                self.settings.update = None;
                self.settings.dlc.clear();
            }
            self.settings.source = Some(folder.clone());
            self.save();
            self.discovery = None;
            self.selection = None;
            self.inspection_started = false;
            self.work("Scanning source folder", move |cancel| {
                Ok(Done::Discovery(discover(&folder, &cancel)?))
            });
        }
    }
    fn pick_keys(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose keys folder")
            .pick_folder()
        {
            self.settings.keys_folder = Some(folder.clone());
            self.save();
            self.keys_discovery = None;
            self.selection = None;
            self.inspection_started = false;
            self.work("Scanning keys folder", move |cancel| {
                Ok(Done::Keys(discover(&folder, &cancel)?))
            });
        }
    }
    fn pick_library(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose existing companion installation")
            .pick_folder()
        {
            self.work("Reading installation", move |_| {
                Ok(Done::Builds(folder.clone(), builds(&folder)?))
            });
        }
    }
    fn check_updates(&mut self) {
        if self.release_receiver.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.release_error = None;
        self.release_started = Some(Instant::now());
        self.status = "Checking game releases…".into();
        self.release_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(releases(&AtomicBool::new(false)));
        });
    }
    fn check_startup_updates(&mut self) {
        if self.checked_at_start || self.smoke {
            return;
        }
        self.checked_at_start = true;
        if self.settings.check_updates_on_start {
            self.check_updates();
            self.check_launcher_updates();
        }
    }
    fn game_update_status(&self) -> String {
        if self.release_receiver.is_some() {
            return "Checking game releases…".into();
        }
        if self.release_error.is_some() {
            return "Could not check releases. Check your connection or try again later.".into();
        }
        if let Some(releases) = &self.releases {
            return match self.selected_game_release() {
                Some(release) => {
                    if !reviewed_game_release(&release) {
                        return "This snapshot needs compatibility review; choose a supported version".into();
                    }
                    let version = display_version(&game_release_version(&release).unwrap());
                    if self
                        .builds
                        .iter()
                        .any(|b| display_version(&b.version) == version)
                    {
                        format!("Selected version · {version} · Installed")
                    } else {
                        format!("Available · {version}")
                    }
                }
                None => {
                    if releases.is_empty() {
                        "No releases published".into()
                    } else {
                        "Choose a supported version above".into()
                    }
                }
            };
        }
        "Not checked".into()
    }
    fn newer_release_for(&self, version: &str) -> Option<Release> {
        if self.release_receiver.is_some() || self.release_error.is_some() {
            return None;
        }
        let release = self.selected_game_release()?;
        (reviewed_game_release(&release)
            && game_release_version(&release).is_some_and(|v| is_newer_game_release(version, &v)))
        .then_some(release)
    }
    fn selected_game_release(&self) -> Option<Release> {
        let releases = self.releases.as_ref()?;
        if let Some(tag) = self
            .game_update_target
            .as_ref()
            .or(self.settings.release_version.as_ref())
        {
            releases
                .iter()
                .find(|r| !r.draft && &r.tag_name == tag)
                .cloned()
        } else {
            let kind = if self.settings.game_channel == Channel::Stable {
                "release"
            } else {
                "pre-release"
            };
            releases
                .iter()
                .filter(|r| !r.draft && game_release_kind(r) == kind && reviewed_game_release(r))
                .filter_map(|r| Some((semver::Version::parse(&game_release_version(r)?).ok()?, r)))
                .max_by(|a, b| a.0.cmp(&b.0))
                .map(|(_, r)| r.clone())
        }
    }
    fn navigate(&mut self, page: Page) {
        self.page = page;
        if let Some(run) = &mut self.build_progress {
            run.expanded = false;
        }
    }
    fn companion_update_status(&self) -> String {
        if self.launcher_downloading {
            "Downloading update…".into()
        } else if let Some((_, package)) = &self.launcher_staged {
            format!("{} ready to install", package.version)
        } else if let Some(update) = &self.launcher_update {
            format!("{} update available", update.version)
        } else if self.launcher_receiver.is_some() {
            "Checking for updates…".into()
        } else if self.launcher_error.is_some() {
            "Update check failed · retry".into()
        } else if self.launcher_checked {
            "Up to date".into()
        } else {
            "Updates not checked".into()
        }
    }

    fn companion_updates(&mut self, ui: &mut egui::Ui) {
        let status_text = self.companion_update_status();
        let width = ui.fonts(|fonts| {
            fonts
                .layout_no_wrap(
                    status_text.clone(),
                    egui::TextStyle::Small.resolve(ui.style()),
                    MUTED,
                )
                .size()
                .x
                .ceil()
                .max(175.)
        });
        let available = self.launcher_update.is_some() || self.launcher_staged.is_some();
        let label = if self.launcher_downloading {
            "Downloading…"
        } else if available {
            "Update now"
        } else if self.launcher_receiver.is_some() {
            "Checking…"
        } else {
            "Check for updates"
        };
        let enabled = if available {
            self.receiver.is_none() && self.child_version.is_none()
        } else {
            self.launcher_receiver.is_none()
        };
        // Reserve only the compact group's width in the right-aligned header.
        // Keep the button beside the version, with status on a separate line below.
        let action = ui.allocate_ui_with_layout(
            egui::vec2(width, 40.), egui::Layout::top_down(egui::Align::Max), |ui| {
                let action = ui.allocate_ui_with_layout(egui::vec2(width, 22.), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().interact_size.y = 22.;
                    ui.spacing_mut().button_padding = egui::vec2(7., 3.);
                    ui.label(RichText::new(format!("v{}", env!("CARGO_PKG_VERSION"))).color(MUTED).small());
                    ui.add_enabled(enabled, egui::Button::new(RichText::new(label).size(12.)))
                        .on_hover_text("Check Companion releases. Updates require your confirmation before restarting.")
                        .on_disabled_hover_text("Wait for the current operation or game to finish.")
                }).inner;
                let status = ui.label(RichText::new(status_text).small().color(MUTED));
                if let Some(error) = &self.launcher_error {
                    status.on_hover_text(error);
                }
                action
            },
        ).inner;
        self.companion_update_target = Some(action.rect.center());
        if action.clicked() {
            if self.launcher_staged.is_some() {
                self.confirm_companion_update();
            } else if available {
                self.download_companion_update();
            } else {
                self.check_launcher_updates();
            }
        }
    }

    fn check_launcher_updates(&mut self) {
        if self.launcher_receiver.is_some() {
            return;
        }
        self.launcher_update = None;
        self.launcher_checked = false;
        self.launcher_error = None;
        let feed = self.settings.update_feed.clone();
        let channel = self.settings.launcher_channel;
        self.launcher_request = Some((channel, feed.clone()));
        let (tx, rx) = mpsc::channel();
        self.launcher_receiver = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(updater::check_updates(feed.as_deref(), channel));
        });
    }

    fn download_companion_update(&mut self) {
        let Some(update) = self.launcher_update.clone() else {
            return;
        };
        self.launcher_downloading = true;
        let data = self.data.clone();
        self.work("Downloading Companion update", move |_| {
            let archive = updater::download(&update, &data)?;
            let (path, package) = updater::stage(&archive, &data)?;
            anyhow::ensure!(
                package.version.trim_start_matches('v') == update.version.trim_start_matches('v'),
                "Release and package versions differ"
            );
            Ok(Done::LauncherStaged(path, package))
        });
    }

    fn confirm_companion_update(&mut self) {
        if let Some((path, package)) = self.launcher_staged.clone() {
            self.confirmation = Some(Confirmation {
                title: "Update Companion".into(),
                message: format!(
                    "Install Companion {} and restart? The previous launcher will be retained.",
                    package.version
                ),
                action: ConfirmAction::LauncherUpdate(path, package),
            });
        }
    }

    fn selected(&self) -> Option<Build> {
        self.builds
            .iter()
            .find(|b| Some(&b.version) == self.settings.selected.as_ref())
            .cloned()
    }
    fn launch_selected(&mut self, configuration: bool) {
        if let Some(build) = self.selected() {
            self.launch_build(build, configuration);
        }
    }
    fn launch_build(&mut self, build: Build, configuration: bool) {
        if !self.can_launch_build(&build.version) {
            return;
        }
        if let Some(library) = self.settings.library.clone() {
            let (tx, rx) = mpsc::channel();
            self.launch_receiver = Some(rx);
            self.child_version = Some(build.version.clone());
            if self.receiver.is_none() {
                self.status = "Verifying game files before launch…".into();
            }
            std::thread::spawn(move || {
                let result = (|| {
                    verify_build(&build, false, &AtomicBool::new(false))?;
                    Ok(Done::Launched(
                        launch(&build, &library, configuration)?,
                        configuration,
                    ))
                })();
                let _ = tx.send(result);
            });
        }
    }
    fn can_launch_build(&self, version: &str) -> bool {
        build_progress::can_launch(
            self.receiver.is_some(),
            self.build_progress.as_ref(),
            self.child_version.is_some(),
            version,
        )
    }
    fn build_details(&mut self, ctx: &egui::Context) {
        let Some(run) = &self.build_progress else {
            return;
        };
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(visual::BG).inner_margin(24))
            .show(ctx, |ui| {
                let title = match run.outcome {
                    build_progress::Outcome::Running => "Building Savage Wind",
                    build_progress::Outcome::Complete => "Build ready",
                    build_progress::Outcome::Cancelled => "Build cancelled",
                    build_progress::Outcome::Failed => "Build needs attention",
                };
                ui.heading(title);
                if let Some(target) = &run.target {
                    ui.label(RichText::new(format!("Updating {}", display_version(target))).color(MUTED));
                }
                ui.label(RichText::new("Choose another sidebar page to collapse these details. Return here with Build progress.").color(MUTED));
                ui.add_space(12.);
                visual::surface(ui, true, |ui| {
                    ui.label(RichText::new(&run.message).size(18.).strong());
                    let completed = run.stages.iter().filter(|s| s.complete).count();
                    ui.label(format!("{completed} of {} stages complete · Elapsed {}", build_progress::STAGES.len(), clock_label(run.elapsed().as_secs())));
                    if run.outcome == build_progress::Outcome::Running {
                        ui.label(RichText::new(Self::build_eta_label(run)).color(MUTED));
                        if let Some(fraction) = run.fraction {
                            ui.add(egui::ProgressBar::new(fraction).fill(MINT)
                                .desired_width(ui.available_width()).show_percentage());
                            let eta = run.timing.and_then(|(start, first, samples)| {
                                remaining_seconds(start.elapsed().as_secs_f64(), first, fraction, samples)
                            });
                            ui.label(RichText::new(eta.map(|seconds| format!("Current operation · About {} remaining", clock_label(seconds)))
                                .unwrap_or_else(|| "Current operation · Estimating remaining time…".into())).small().color(MUTED));
                        } else {
                            visual::waiting_bar(ui);
                            ui.label(RichText::new("Waiting for measurable progress for this operation…").small().color(MUTED));
                        }
                    } else if run.outcome != build_progress::Outcome::Complete {
                        ui.label("Completed stages and the working installation were preserved. You can retry setup from Home.");
                    }
                });
                ui.add_space(12.);
                if ui.button("Open build logs").clicked() {
                    let path = self.settings.working_folder.clone()
                        .unwrap_or_else(|| self.data.join("work")).join("logs");
                    let _ = open_folder(&path);
                }
                egui::ScrollArea::vertical().id_salt("build-stage-details").show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    for (index, ((title, description), stage)) in build_progress::STAGES.iter().zip(&run.stages).enumerate() {
                        let active = index == run.current;
                        let state = if stage.complete { "Complete" }
                            else if active { match run.outcome {
                                build_progress::Outcome::Running => "In progress",
                                build_progress::Outcome::Cancelled => "Cancelled",
                                _ => "Stopped",
                            }} else { "Pending" };
                        let elapsed = stage.elapsed + stage.started.map(|s| s.elapsed()).unwrap_or_default();
                        let timing = if stage.started.is_some() || !stage.elapsed.is_zero() {
                            format!(" · {}", clock_label(elapsed.as_secs()))
                        } else { String::new() };
                        egui::CollapsingHeader::new(RichText::new(format!("{}. {title} · {state}{timing}", index + 1))
                            .size(16.).color(if active || stage.complete { MINT } else { MUTED }))
                            .id_salt(("build-stage", run.started, index, run.current))
                            .default_open(active)
                            .show(ui, |ui| {
                                ui.label(*description);
                                for detail in &stage.details {
                                    ui.label(RichText::new(detail).small().color(MUTED));
                                }
                            });
                        ui.add_space(5.);
                    }
                });
            });
    }
    fn build_eta_label(run: &build_progress::BuildProgress) -> String {
        match run.historical_remaining() {
            Some((_, true)) => "Taking longer than the previous build; recalculating total time…".into(),
            Some((seconds, false)) => format!("About {} remaining overall · Based on the previous completed build; cache and storage changes affect timing", clock_label(seconds)),
            None => "Overall estimate will be available after a completed build. Current-operation progress appears below.".into(),
        }
    }
    fn title(ui: &mut egui::Ui, title: &str, subtitle: &str) {
        ui.heading(title);
        if !subtitle.is_empty() {
            ui.label(RichText::new(subtitle).color(MUTED));
        }
        ui.add_space(12.0);
    }
    fn card(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
        visual::surface(ui, false, content);
    }
    fn primary(ui: &mut egui::Ui, text: &str, enabled: bool) -> bool {
        ui.add_enabled_ui(enabled, |ui| {
            let (rect, _) = ui.allocate_exact_size(
                Vec2::new(if text.len() > 12 { 180. } else { 148. }, 44.),
                egui::Sense::hover(),
            );
            let response = ui.interact(
                rect,
                ui.make_persistent_id(("primary-action", text)),
                egui::Sense::click(),
            );
            let hover = ui.ctx().animate_bool_with_time(
                response.id.with("hover"),
                response.hovered() && enabled,
                0.16,
            );
            let pressed = ui.ctx().animate_bool_with_time(
                response.id.with("down"),
                response.is_pointer_button_down_on(),
                0.08,
            );
            let rect = rect.translate(Vec2::new(0., pressed));
            if enabled {
                ui.painter().add(
                    egui::epaint::Shadow {
                        offset: [0, 3],
                        blur: (8. + hover * 12.) as u8,
                        spread: 0,
                        color: Color32::from_rgba_unmultiplied(
                            65,
                            232,
                            155,
                            (18. + hover * 30.) as u8,
                        ),
                    }
                    .as_shape(rect, 8.),
                );
            }
            ui.painter().rect_filled(
                rect,
                8.,
                if !enabled {
                    Color32::from_rgb(48, 69, 60)
                } else if response.hovered() {
                    Color32::from_rgb(146, 240, 190)
                } else {
                    MINT
                },
            );
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                text,
                egui::FontId::new(19., egui::FontFamily::Name("InterfaceBold".into())),
                if enabled {
                    Color32::from_rgb(12, 30, 22)
                } else {
                    MUTED
                },
            );
            if enabled {
                ui.painter().line_segment(
                    [
                        rect.left_top() + Vec2::new(9., 1.),
                        rect.right_top() + Vec2::new(-9., 1.),
                    ],
                    egui::Stroke::new(1., Color32::from_white_alpha(85)),
                );
            }
            visual::button_light(ui, &response);
            response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        })
        .inner
    }
    fn game_card(&mut self, ui: &mut egui::Ui) -> f32 {
        let height = self.home_card_height;
        let rect = visual::surface(ui, true, |ui| {
            ui.set_min_height((height - 36.).max(0.));
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("SELECTED BUILD")
                        .size(12.)
                        .strong()
                        .color(MINT),
                );
                if self.child_version.as_ref() == self.settings.selected.as_ref()
                    && self.child_version.is_some()
                {
                    visual::badge(ui, "Running", true);
                }
            });
            ui.add_space(10.);
            ui.label(RichText::new("Savage Wind").font(egui::FontId::new(
                38.,
                egui::FontFamily::Name("InterfaceBold".into()),
            )));
            if let Some(build) = self.selected() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(display_version(&build.version)).size(18.));
                    visual::badge(ui, "Windows x64", false);
                });
                ui.add_space(20.);
                let ready = self.can_launch_build(&build.version);
                ui.horizontal_wrapped(|ui| {
                    if Self::primary(
                        ui,
                        if self.receiver.is_some() && !ready {
                            "Updating…"
                        } else if self.child.is_some() {
                            "Running"
                        } else {
                            "Configure & Play"
                        },
                        ready,
                    ) {
                        self.launch_selected(true);
                    }
                    if visual::action(ui, "Play", ready)
                        .on_hover_text("Start the selected build directly")
                        .clicked()
                    {
                        self.launch_selected(false);
                    }
                });
                ui.add_space(8.);
                ui.label(RichText::new("Installed build").small().color(MUTED));
            } else {
                ui.label(RichText::new("No build selected").color(MUTED));
                ui.add_space(12.);
                ui.label("Choose your game files and keys to get started.");
                ui.add_space(16.);
                ui.horizontal_wrapped(|ui| {
                    if Self::primary(ui, "Set up game", self.receiver.is_none()) {
                        self.page = Page::Setup;
                    }
                    if ui
                        .add_enabled(
                            self.receiver.is_none(),
                            egui::Button::new("Add installation"),
                        )
                        .clicked()
                    {
                        self.pick_library();
                    }
                });
            }
        });
        self.home_card_rects[0] = Some(rect);
        rect.height()
    }
    fn game_release_picker(&mut self, ui: &mut egui::Ui, target: &str) {
        let releases = self.releases.clone().unwrap_or_default();
        let requested_kind = if self.settings.release_version.as_deref() == Some("nightly") {
            "nightly"
        } else if self.settings.game_channel == Channel::Stable {
            "release"
        } else {
            "pre-release"
        };
        let kinds: Vec<_> = [
            ("release", "Release"),
            ("pre-release", "Pre-release"),
            ("nightly", "Nightly"),
        ]
        .into_iter()
        .filter(|(kind, _)| {
            releases
                .iter()
                .any(|r| !r.draft && game_release_kind(r) == *kind)
        })
        .collect();
        let mut kind = requested_kind;
        ui.label(RichText::new("Build type").small().color(MUTED));
        let type_selector = egui::ComboBox::from_id_salt("game-build-type")
            .selected_text(
                kinds
                    .iter()
                    .find(|(k, _)| *k == kind)
                    .map(|(_, label)| *label)
                    .unwrap_or(if kind == "release" {
                        "Release (unavailable)"
                    } else {
                        "Pre-release"
                    }),
            )
            .show_ui(ui, |ui| {
                for (value, label) in &kinds {
                    let response = ui.selectable_value(&mut kind, *value, *label);
                    if *value == "nightly" {
                        self.workflow_targets[3] = Some(response.rect.center());
                    }
                }
            });
        self.workflow_targets[2] = Some(type_selector.response.rect.center());
        if kind != requested_kind {
            self.settings.game_channel = if kind == "release" {
                Channel::Stable
            } else {
                Channel::Preview
            };
            self.settings.release_version = if kind == "nightly" {
                Some("nightly".into())
            } else {
                None
            };
            self.game_update_target = self.settings.release_version.clone();
            self.save();
        }
        let mut choices: Vec<_> = releases
            .iter()
            .filter(|r| {
                !r.draft && game_release_kind(r) == kind && reviewed_game_release_for(r, target)
            })
            .cloned()
            .collect();
        choices.sort_by_key(|r| {
            std::cmp::Reverse(game_release_version(r).and_then(|v| semver::Version::parse(&v).ok()))
        });
        let chosen = self.selected_game_release();
        let explicit = self.settings.release_version.is_some();
        let label = if explicit {
            chosen
                .as_ref()
                .map(release_choice_label)
                .unwrap_or_else(|| "Choose a supported version".into())
        } else {
            chosen
                .as_ref()
                .map(|r| {
                    format!(
                        "Latest on channel · {}",
                        game_release_version(r).unwrap_or_default()
                    )
                })
                .unwrap_or_else(|| "Latest on channel (unavailable)".into())
        };
        ui.label(RichText::new("Version").small().color(MUTED));
        let mut change = None;
        let selector = egui::ComboBox::from_id_salt("game-version")
            .width(ui.available_width().min(340.))
            .selected_text(label)
            .show_ui(ui, |ui| {
                if kind != "nightly"
                    && !choices.is_empty()
                    && ui
                        .selectable_label(!explicit, "Latest on channel")
                        .clicked()
                {
                    change = Some(None);
                }
                for release in &choices {
                    let response = ui.selectable_label(
                        chosen
                            .as_ref()
                            .is_some_and(|r| r.tag_name == release.tag_name)
                            && explicit,
                        release_choice_label(release),
                    );
                    if release.tag_name == "v0.7.0-beta.1" {
                        self.workflow_targets[1] = Some(response.rect.center());
                    }
                    if response.clicked() {
                        change = Some(Some(release.tag_name.clone()));
                    }
                }
                if choices.is_empty() {
                    ui.label("No reviewed preparation version available for this type and target.");
                }
            });
        self.workflow_targets[0] = Some(selector.response.rect.center());
        if let Some(tag) = change {
            self.settings.release_version = tag.clone();
            self.game_update_target = tag;
            self.save();
        }
        if kind == "nightly" {
            ui.label(RichText::new("Nightly is an upstream pre-release. Only the reviewed, timestamped package snapshot can be prepared; changed packages require review.").small().color(MUTED));
        } else if releases.iter().any(|r| {
            !r.draft && game_release_kind(r) == kind && !reviewed_game_release_for(r, target)
        }) {
            ui.label(RichText::new("Versions without a compatible automated preparation contract are omitted.").small().color(MUTED))
                .on_hover_text("Alpha 5 and earlier lack the required headless preparation interface or use a different input contract. They cannot be enabled by changing a compatibility ID.");
        }
    }

    fn updates_card(&mut self, ui: &mut egui::Ui) -> f32 {
        let height: f32 = 300.;
        let rect = visual::surface(ui, false, |ui| {
            ui.set_min_height((height - 34.).max(0.));
            ui.label(RichText::new("Updates").size(21.).strong());
            ui.add_space(10.);
            self.game_release_picker(ui, "windows-x64");
            ui.horizontal_wrapped(|ui| {
                if self.release_receiver.is_some() {
                    ui.spinner();
                }
                let result = ui.label(RichText::new(self.game_update_status()).color(
                    if self.release_error.is_some() {
                        Color32::from_rgb(255, 183, 134)
                    } else {
                        MINT
                    },
                ));
                if let Some(detail) = &self.release_error {
                    result.on_hover_text(detail);
                }
            });
            if let Some(checked) = self
                .release_checked
                .filter(|_| self.release_receiver.is_none())
            {
                let minutes = checked.elapsed().as_secs() / 60;
                ui.label(
                    RichText::new(if minutes == 0 {
                        "Checked just now".into()
                    } else {
                        format!("Checked {minutes} min ago")
                    })
                    .small()
                    .color(MUTED),
                );
            }
            ui.add_space(10.);
            ui.horizontal_wrapped(|ui| {
                let check = visual::action(
                    ui,
                    if self.release_receiver.is_some() {
                        "Checking…"
                    } else {
                        "Check game updates"
                    },
                    self.release_receiver.is_none(),
                ).on_hover_text("Check game releases. Companion updates are checked beside the app version in the header.");
                self.update_target = Some(check.rect.center());
                if check.clicked() {
                    self.check_updates();
                }
                let add = visual::action(ui, "Add build", self.receiver.is_none())
                    .on_hover_text("Create a separate build from the selected version. Your existing builds and default stay available.")
                    .on_disabled_hover_text("Wait for the current operation to finish before adding another build.");
                self.interaction_targets[5] = Some(add.rect.center());
                if add.clicked() {
                    self.new_build();
                }
            });
        });
        self.home_card_rects[1] = Some(rect);
        rect.height()
    }
    fn home(&mut self, ui: &mut egui::Ui) {
        Self::title(ui, "Home", "");
        if ui.available_width() >= 780. {
            ui.columns(2, |columns| {
                self.home_card_height = self.updates_card(&mut columns[1]);
                self.game_card(&mut columns[0]);
            });
        } else {
            self.home_card_height = 300.;
            self.game_card(ui);
            ui.add_space(12.);
            self.updates_card(ui);
        }
        ui.add_space(14.);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Builds").size(22.).strong());
            visual::badge(ui, &self.builds.len().to_string(), false);
        });
        ui.add_space(8.);
        if self.builds.is_empty() {
            Self::card(ui, |ui| {
                ui.label(
                    RichText::new("No installed builds. Set up a game or add an installation.")
                        .color(MUTED),
                );
            });
        }
        self.build_list(ui);
    }
    fn setup(&mut self, ui: &mut egui::Ui) {
        if self.selection.is_none()
            && !self.inspection_started
            && self.receiver.is_none()
            && self.settings.source.is_some()
            && self.settings.keys_folder.is_some()
            && !self.smoke
        {
            self.start_worker("inspect", json!({}));
        }
        Self::title(
            ui,
            if self.update_from.is_some() {
                "Update build"
            } else {
                "Create new build"
            },
            "",
        );
        if let Some(version) = &self.update_from {
            ui.label(format!(
                "Updating {}. The previous version is retained for rollback.",
                display_version(version)
            ));
        } else if !self.builds.is_empty() {
            ui.label("The new build is added alongside your existing builds. Your default build is kept.");
        }
        ui.horizontal(|ui| {
            for (index, label) in ["Files", "Location", "Install"].iter().enumerate() {
                let active = self.setup_step == index;
                let color = if active { MINT } else { MUTED };
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(30.), egui::Sense::hover());
                ui.painter().circle_filled(
                    rect.center(),
                    15.,
                    if active {
                        MINT
                    } else {
                        Color32::from_rgb(53, 62, 71)
                    },
                );
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    (index + 1).to_string(),
                    egui::FontId::proportional(17.),
                    if active { visual::BG } else { Color32::WHITE },
                );
                ui.label(RichText::new(*label).size(19.).color(color));
                if index < 2 {
                    ui.add_space(12.);
                    ui.label(RichText::new("—").color(visual::LINE));
                    ui.add_space(12.);
                }
            }
        });
        ui.add_space(30.);
        let can_inspect = self.receiver.is_none()
            && self.settings.source.is_some()
            && self.settings.keys_folder.is_some();
        if self.setup_step == 0 {
            ui.label(RichText::new("Choose the game folder containing the base game, update and DLC. Subfolders are scanned automatically.").small().color(MUTED));
            ui.add_space(6.);
            for (label, keys) in [("Game files", false), ("Keys", true)] {
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(0, 7))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_sized(
                                [110.0, 32.0],
                                egui::Label::new(RichText::new(label).strong()),
                            );
                            let path = if keys {
                                &self.settings.keys_folder
                            } else {
                                &self.settings.source
                            };
                            let (icon, _) =
                                ui.allocate_exact_size(Vec2::splat(22.), egui::Sense::hover());
                            visual::icon(ui.painter(), icon, visual::Icon::Folder, MUTED);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(
                                        path.as_ref()
                                            .and_then(|p| p.file_name())
                                            .map(|n| n.to_string_lossy().into_owned())
                                            .unwrap_or_else(|| {
                                                if keys {
                                                    "Keys folder".into()
                                                } else {
                                                    "Game folder".into()
                                                }
                                            }),
                                    )
                                    .color(MUTED),
                                )
                                .truncate(),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_enabled(
                                            self.receiver.is_none(),
                                            egui::Button::new("Choose folder"),
                                        )
                                        .clicked()
                                    {
                                        if keys {
                                            self.pick_keys();
                                        } else {
                                            self.pick_source();
                                        }
                                    }
                                },
                            );
                        });
                    });
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Detected content").size(22.0).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(can_inspect, egui::Button::new("Check files"))
                        .clicked()
                    {
                        self.start_worker("inspect", json!({}));
                    }
                });
            });
            ui.separator();
            let validation = self
                .key_validation
                .as_ref()
                .filter(|_| self.inspection_started);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Keys").size(21.).strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let state = validation.and_then(|v| v["state"].as_str());
                    ui.label(
                        RichText::new(match state {
                            Some("verified") => "Verified for selected content",
                            Some("checking") => "Checking…",
                            Some("failed") => "Validation failed",
                            _ => "Not checked",
                        })
                        .color(if state == Some("verified") {
                            MINT
                        } else {
                            MUTED
                        }),
                    );
                });
            });
            if let Some(detail) = validation.filter(|v| v["state"] == "failed") {
                ui.label(
                    detail["message"]
                        .as_str()
                        .unwrap_or("Check the selected keys and game files."),
                );
            }
            ui.separator();
            for (label, role) in [("Base game", "base"), ("Update", "update"), ("DLC", "dlc")] {
                let found = self.selection.is_some();
                let state = egui::collapsing_header::CollapsingState::load_with_default_open(
                    ui.ctx(),
                    ui.make_persistent_id(("content", role)),
                    false,
                );
                state
                    .show_header(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.label(RichText::new(label).font(egui::FontId::new(
                            21.,
                            egui::FontFamily::Name("InterfaceBold".into()),
                        )));
                        if let Some(selection) = &self.selection {
                            ui.label(RichText::new(content_summary(selection, role)).color(MUTED));
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let status = if found {
                                match role {
                                    "dlc" => "2 found",
                                    "update" => "Compatible",
                                    _ => "Found",
                                }
                            } else {
                                "Not checked"
                            };
                            ui.label(RichText::new(status).size(16.).color(if found {
                                MINT
                            } else {
                                MUTED
                            }));
                        });
                    })
                    .body(|ui| {
                        let manual = match role {
                            "base" => self.settings.base.iter().collect::<Vec<_>>(),
                            "update" => self.settings.update.iter().collect(),
                            _ => self.settings.dlc.iter().collect(),
                        };
                        for path in &manual {
                            ui.label(format!(
                                "Selected: {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ));
                        }
                        if !manual.is_empty()
                            && ui.small_button("Use automatic selection").clicked()
                        {
                            match role {
                                "base" => self.settings.base = None,
                                "update" => self.settings.update = None,
                                _ => self.settings.dlc.clear(),
                            }
                            self.selection = None;
                            self.inspection_started = false;
                            self.save();
                        }
                        let roles = if role == "dlc" {
                            vec!["dlc1", "dlc2"]
                        } else {
                            vec![role]
                        };
                        for key in roles {
                            if let Some(path) =
                                self.selection.as_ref().and_then(|s| s[key].as_str())
                            {
                                ui.label(format!(
                                    "Identified: {}",
                                    std::path::Path::new(path)
                                        .file_name()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                ));
                            } else if match role {
                                "base" => self.settings.base.is_none(),
                                "update" => self.settings.update.is_none(),
                                _ => self.settings.dlc.is_empty(),
                            } {
                                ui.label(RichText::new("Automatic selection").color(MUTED));
                            }
                        }
                        if ui
                            .add_enabled(self.receiver.is_none(), egui::Button::new("Choose files"))
                            .clicked()
                        {
                            let dialog = rfd::FileDialog::new()
                                .set_title(label)
                                .add_filter("Game packages", &["xci", "nsp"]);
                            if role == "dlc" {
                                if let Some(files) = dialog.pick_files() {
                                    self.settings.dlc = files;
                                    self.selection = None;
                                    self.inspection_started = false;
                                    self.save();
                                }
                            } else if let Some(file) = dialog.pick_file() {
                                if role == "base" {
                                    self.settings.base = Some(file);
                                } else {
                                    self.settings.update = Some(file);
                                }
                                self.selection = None;
                                self.inspection_started = false;
                                self.save();
                            }
                        }
                    });
                ui.separator();
            }
        }
        if self.setup_step == 1 {
            ui.label(RichText::new("Build options").size(24.).strong());
            ui.add_space(16.0);
            let target = if self.settings.remote_build {
                "linux-x64"
            } else {
                "windows-x64"
            };
            self.game_release_picker(ui, target);
            ui.collapsing("Steam Deck remote preparation", |ui| {
                let mut changed = ui.checkbox(&mut self.settings.remote_build, "Prepare and deploy on Steam Deck over SSH").changed();
                ui.label("Extracts locally and transfers verified game files, then compiles on the Deck. Keys stay on this PC. Pair SSH first, including its trusted host key; SteamOS Devkit Client pairing can supply access.");
                ui.horizontal(|ui| {
                    ui.label("SSH host alias");
                    changed |= ui.text_edit_singleline(&mut self.settings.remote_host).changed();
                    ui.label("Port");
                    changed |= ui.add(egui::DragValue::new(&mut self.settings.remote_port).range(1..=65535)).changed();
                });
                ui.horizontal(|ui| {
                    ui.label("Dedicated remote folder");
                    changed |= ui.text_edit_singleline(&mut self.settings.remote_root).changed();
                });
                ui.horizontal(|ui| {
                    ui.label(if self.settings.remote_identity.is_some() { "SSH identity selected" } else { "Use SSH config / agent identity" });
                    if ui.button("Choose identity file").clicked() {
                        if let Some(path) = rfd::FileDialog::new().set_title("Choose SSH identity file").pick_file() {
                            self.settings.remote_identity = Some(path); changed = true;
                        }
                    }
                    if self.settings.remote_identity.is_some() && ui.button("Clear").clicked() {
                        self.settings.remote_identity = None; changed = true;
                    }
                });
                ui.label(RichText::new("Remote host: Linux x64, Python 3.12+, 75 GiB free, Vulkan support for preparation. Uses existing OpenSSH; no password prompts or root installation.").small().color(MUTED));
                if changed { self.save(); }
                if ui.add_enabled(self.receiver.is_none(), egui::Button::new("Test SSH connection")).clicked() {
                    self.start_worker_with_completion("remote-probe", json!({}), true);
                }
            });
            ui.collapsing("Packages for other devices", |ui| {
                ui.label("Download upstream runtimes for transfer. Linux game preparation runs on the destination device; Steam Deck uses Linux x64. These downloads contain no prepared game library.");
                let previous = self.settings.package_target.clone();
                egui::ComboBox::from_id_salt("package-target")
                    .selected_text(match self.settings.package_target.as_str() {
                        "windows-x64" => "Windows x64",
                        "linux-arm64" => "Linux ARM64 (experimental)",
                        "macos-arm64" => "macOS Apple Silicon",
                        _ => "Linux x64 / Steam Deck",
                    })
                    .show_ui(ui, |ui| {
                        for (target, label) in [
                            ("windows-x64", "Windows x64"),
                            ("linux-x64", "Linux x64 / Steam Deck"),
                            ("linux-arm64", "Linux ARM64 (experimental)"),
                            ("macos-arm64", "macOS Apple Silicon"),
                        ] {
                            ui.selectable_value(&mut self.settings.package_target, target.into(), label);
                        }
                    });
                if previous != self.settings.package_target { self.save(); }
                ui.label(RichText::new("Windows and Linux packages: SHA-256 and upstream signature. macOS: published SHA-256 only; managed preparation is unavailable.").small().color(MUTED));
                ui.horizontal_wrapped(|ui| {
                    for (label, all) in [("Download selected target", false), ("Download all available targets", true)] {
                        if ui.add_enabled(self.receiver.is_none(), egui::Button::new(label)).clicked() {
                            if let Some(folder) = rfd::FileDialog::new().set_title("Choose package download folder").pick_folder() {
                                let targets = if all {
                                    self.selected_game_release().map(|r| json!(available_package_targets(&r))).unwrap_or(Value::Null)
                                } else { json!([self.settings.package_target]) };
                                self.start_worker_with_completion("fetch-releases", json!({"package_directory":folder,"targets":targets}), true);
                            }
                        }
                    }
                });
            });
            if self.settings.remote_build {
                ui.label(format!(
                    "Remote installation: {}/library",
                    self.settings.remote_root.trim_end_matches('/')
                ));
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Install location");
                    ui.label(
                        self.settings
                            .library
                            .as_ref()
                            .map(|p| {
                                p.file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned()
                            })
                            .unwrap_or_else(|| "Not selected".into()),
                    )
                    .on_hover_text(
                        self.settings
                            .library
                            .as_ref()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default(),
                    );
                    if ui
                        .add_enabled(
                            self.receiver.is_none(),
                            egui::Button::new("Choose location"),
                        )
                        .clicked()
                    {
                        if let Some(folder) = rfd::FileDialog::new()
                            .set_title("Choose game installation folder")
                            .pick_folder()
                        {
                            self.settings.library = Some(folder);
                            self.save();
                        }
                    }
                });
            }
        }
        if self.setup_step == 2 {
            ui.label(RichText::new("Ready to install").size(26.).strong());
            ui.add_space(16.);
            for (label, value) in [
                (
                    "Content",
                    "Base game, update and two DLC packages".to_owned(),
                ),
                (
                    "Release",
                    self.selected_game_release()
                        .as_ref()
                        .map(release_choice_label)
                        .unwrap_or_else(|| "Choose a supported version".into()),
                ),
                (
                    "Platform",
                    if self.settings.remote_build {
                        "Steam Deck via SSH".into()
                    } else {
                        "Windows x64".into()
                    },
                ),
                (
                    "Location",
                    if self.settings.remote_build {
                        format!(
                            "{}/library",
                            self.settings.remote_root.trim_end_matches('/')
                        )
                    } else {
                        self.settings
                            .library
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .map(|p| p.to_string_lossy().into_owned())
                            .unwrap_or_default()
                    },
                ),
            ] {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [110., 30.],
                        egui::Label::new(RichText::new(label).color(MUTED)),
                    );
                    ui.label(value);
                });
                ui.separator();
            }
            self.after_build_options(ui);
            ui.add_space(18.);
            ui.label(RichText::new("Tools download automatically. Build details open automatically; interrupted setup can be resumed.").color(MUTED));
            if self.receiver.is_some() {
                ui.add_space(18.);
                Self::card(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(&self.status).color(MINT));
                    });
                    if let Some(value) = self.progress {
                        ui.add(
                            egui::ProgressBar::new(value)
                                .desired_width(ui.available_width())
                                .show_percentage(),
                        );
                    }
                });
            }
        }
        ui.add_space(12.0);
        egui::CollapsingHeader::new("Advanced").show(ui, |ui| {
            ui.label("Tools and build files are managed automatically.");
            if let Some(path) = &self.settings.library {
                ui.label(format!("Install location: {}", path.display()));
            }
            if let Some(path) = &self.settings.source {
                ui.label(format!("Game files: {}", path.display()));
            }
            if let Some(path) = &self.settings.keys_folder {
                ui.label(format!("Keys: {}", path.display()));
            }
            if ui.button("Reset individual package choices").clicked() {
                self.settings.base = None;
                self.settings.update = None;
                self.settings.dlc.clear();
                self.selection = None;
                self.inspection_started = false;
                self.save();
            }
        });
        ui.add_space(20.0);
    }
    fn after_build_options(&mut self, ui: &mut egui::Ui) {
        ui.add_enabled_ui(self.receiver.is_none(), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label("After first build");
                let before = self.settings.after_first_build;
                egui::ComboBox::from_id_salt("after-first-build")
                    .selected_text(before.label())
                    .show_ui(ui, |ui| {
                        for action in [
                            AfterBuild::Configuration,
                            AfterBuild::Play,
                            AfterBuild::Stay,
                        ] {
                            ui.selectable_value(
                                &mut self.settings.after_first_build,
                                action,
                                action.label(),
                            );
                        }
                    });
                if self.settings.after_first_build != before {
                    self.save();
                }
            });
        });
    }
    fn setup_actions(&mut self, ui: &mut egui::Ui) {
        let can_inspect = self.receiver.is_none()
            && self.settings.source.is_some()
            && self.settings.keys_folder.is_some();
        ui.horizontal(|ui| {
            if self.setup_step > 0 && ui.button("Back").clicked() {
                self.setup_step -= 1;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.setup_step < 2 {
                    let ready = self.receiver.is_none()
                        && if self.setup_step == 0 {
                            self.selection.is_some()
                                && self
                                    .key_validation
                                    .as_ref()
                                    .is_some_and(|v| v["state"] == "verified")
                        } else {
                            self.settings.library.is_some()
                        };
                    if Self::primary(ui, "Continue", ready) {
                        self.setup_step += 1;
                    }
                } else if Self::primary(
                    ui,
                    if self.update_from.is_some() {
                        "Update / resume"
                    } else {
                        "Create / resume"
                    },
                    can_inspect
                        && self.settings.library.is_some()
                        && (self.child_version.is_none() || self.update_from != self.child_version),
                ) {
                    self.start_setup();
                }
            });
        });
    }
    fn build_list(&mut self, ui: &mut egui::Ui) {
        let previous = self
            .previous_build
            .as_ref()
            .filter(|version| self.builds.iter().any(|b| &b.version == *version));
        let restore_tip = previous.map(|version| format!("Verify {} and make it the default again. This switches back to the previously active build and keeps your other builds, saves and settings.", display_version(version)))
            .unwrap_or_else(|| "No previous default is recorded. Use Make default on a retained build to select that version instead.".into());
        let has_previous = previous.is_some();
        let can_restore = has_previous && self.receiver.is_none() && self.child_version.is_none();
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    self.receiver.is_none(),
                    egui::Button::new("Add installation"),
                )
                .on_hover_text("Open an existing Companion-managed game library containing a versions folder. This switches the library shown here; it does not download, copy or create a build.")
                .on_disabled_hover_text("Wait for the current operation to finish before switching libraries.")
                .clicked()
            {
                self.pick_library();
            }
            if ui
                .add_enabled(
                    can_restore,
                    egui::Button::new("Restore previous build"),
                )
                .on_hover_text(&restore_tip)
                .on_disabled_hover_text(if has_previous { "Close the game and wait for the current operation to finish before restoring the previous default." } else { &restore_tip })
                .clicked()
            {
                let library = self.settings.library.clone().unwrap();
                self.work("Restoring previous build", move |cancel| {
                    management::rollback(&library, &cancel)?;
                    Ok(Done::Operation("build-change".into()))
                });
            }
        });
        if self.builds.is_empty() {
            ui.label("No builds found.");
        } else {
            ui.label(RichText::new("Select for play chooses the build for the Play buttons above. Make default sets the library's default.").small().color(MUTED));
        }
        let storage_focus = self.storage_focus.take();
        for build in self.builds.clone() {
            let selected = self.settings.selected.as_deref() == Some(&build.version);
            visual::surface(ui, selected, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let selection = visual::build_selector(ui, selected)
                        .on_hover_text("Use this build for the main Configure & Play and Play buttons.");
                    if self.workflow_test == "build-select" && build.version == "0.6.0-alpha.6-abcdef012345" {
                        self.workflow_targets[5] = Some(selection.rect.center());
                    }
                    if selection.clicked() && !selected {
                        self.settings.selected = Some(build.version.clone());
                        self.save();
                    }
                    ui.label(RichText::new(display_version(&build.version)).strong().size(18.));
                    if build.current {
                        ui.label(RichText::new("Default").color(MINT))
                            .on_hover_text("The library's default version. Selecting another build for play does not change this default.");
                    }
                    if let Some(channel) = &build.channel {
                        visual::badge(ui, if build.version.contains("-nightly.") { "Nightly" } else { match channel.as_str() { "preview" | "Preview" => "Pre-release", "stable" | "Stable" => "Release", _ => channel } }, false);
                    }
                    ui.label(format!("{} installed files", format_bytes(build.bytes)));
                });
                let idle = self.receiver.is_none() && self.child_version.is_none();
                let update = self.newer_release_for(&build.version);
                let update_tip = update.as_ref().map(|release| format!("Build and verify {} using this build's remembered inputs. The completed update becomes the default and the previous default is retained for rollback.", release.tag_name))
                    .unwrap_or_else(|| "Choose a newer supported target in Updates. Use Verify files to check this version for corruption.".into());
                ui.horizontal_wrapped(|ui| {
                    let update_button = visual::action(ui, "Update build", update.is_some() && self.receiver.is_none() && self.child_version.as_deref() != Some(&build.version))
                        .on_hover_text(&update_tip).on_disabled_hover_text(&update_tip);
                    if (self.workflow_test == "build-update" && build.version == "0.6.0-alpha.6-abcdef012345") || (self.workflow_test == "build-nightly" && build.version == "0.7.0-beta.1-0123456789ab") {
                        self.workflow_targets[5] = Some(update_button.rect.center());
                    }
                    if update_button.clicked() {
                        self.update_build(build.version.clone());
                    }
                    if visual::action(ui, "Configure & Play", self.can_launch_build(&build.version)).on_hover_text("Open this build's game configuration, where you can adjust options and start playing.").clicked() {
                        self.launch_build(build.clone(), true);
                    }
                    if visual::action(ui, "Play", self.can_launch_build(&build.version)).on_hover_text("Verify required launch files and start this build directly with the shared saves and settings.").clicked() {
                        self.launch_build(build.clone(), false);
                    }
                    if ui
                        .add_enabled(idle, egui::Button::new("Verify files"))
                        .on_hover_text("Check every installed file against this build's recorded hashes. Reports missing or changed files without downloading a release or rewriting your saves.")
                        .clicked()
                    {
                        let b = build.clone();
                        self.work("Verifying build", move |cancel| {
                            verify_build(&b, true, &cancel)?;
                            Ok(Done::Verified(b.version))
                        });
                    }
                    if ui
                        .add_enabled(idle && !build.current, egui::Button::new("Make default"))
                        .on_hover_text("Verify this installed build and make it the library's default. The old default stays installed and becomes the rollback choice.")
                        .on_disabled_hover_text(if build.current { "This build is already the default." } else { "Close the game and wait for the current operation to finish first." })
                        .clicked()
                    {
                        let b = build.clone();
                        let library = self.settings.library.clone().unwrap();
                        self.work("Selecting default build", move |cancel| {
                            management::activate(&library, &b.version, &cancel)?;
                            Ok(Done::Operation("build-change".into()))
                        });
                    }
                    if ui.add_enabled(idle && !build.current, egui::Button::new("Remove this build"))
                        .on_hover_text("Remove only this version's runtime and prepared game files after confirmation. Shared saves, settings and other builds are kept.")
                        .on_disabled_hover_text(if build.current { "Make another build the default before removing this one." } else { "Close the game and wait for the current operation to finish first." }).clicked() {
                        self.confirmation = Some(Confirmation {
                            title: format!("Remove {}", display_version(&build.version)),
                            message: format!("Remove only build {} and its runtime and prepared game files? Shared saves, settings, caches and other builds are kept.\n\nFolder: {}", build.version, build.root.display()),
                            action: ConfirmAction::RemoveBuild(build.clone(), self.settings.library.clone().unwrap()),
                        });
                    }
                });
                if build.current {
                    ui.label(
                        RichText::new(
                            "To remove this default build, make another build the default first.",
                        )
                        .small()
                        .color(MUTED),
                    );
                }
                let focus = storage_focus.as_deref() == Some(&build.version);
                let storage = egui::CollapsingHeader::new("Storage")
                    .id_salt(("build-storage", &build.version))
                    .open(if focus { Some(true) } else { None })
                    .show(ui, |ui| {
                        let measured = self.build_sizes.iter()
                            .find(|(path, _)| path == &build.root).map(|(_, size)| *size);
                        ui.label(match measured {
                            Some(bytes) => format!("{} on disk · this build only", format_bytes(bytes)),
                            None => format!("{} in installed files · refresh usage for disk total", format_bytes(build.bytes)),
                        });
                        ui.label(RichText::new("Includes this version’s runtime and prepared game files. Saves and runtime caches are shared across builds.").color(MUTED));
                        ui.horizontal_wrapped(|ui| {
                            if ui.add_enabled(self.receiver.is_none(), egui::Button::new("Refresh usage")).clicked() {
                                self.measure_storage();
                            }
                            if ui.button("Open build folder").clicked() {
                                let _ = open_folder(&build.root);
                            }
                        });
                    });
                if focus {
                    storage
                        .header_response
                        .scroll_to_me(Some(egui::Align::Center));
                }
                egui::CollapsingHeader::new("Details")
                    .id_salt(&build.version)
                    .show(ui, |ui| {
                        ui.label(&build.version);
                        ui.label("Target: Windows x64");
                    });
            });
            ui.add_space(8.0);
        }
    }
    fn export_saves(&mut self, source: PathBuf) {
        if let Some(output) = rfd::FileDialog::new()
            .set_title("Export save files to folder")
            .pick_folder()
        {
            self.work("Exporting save files", move |cancel| {
                Ok(Done::Exported(backup_saves(&source, &output, &cancel)?))
            });
        }
    }
    fn save_bundle_card(&mut self, ui: &mut egui::Ui, idle: bool) {
        let bundles = self.save_bundles["bundles"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let active = self.save_bundles["active"].as_str().map(str::to_owned);
        Self::card(ui, |ui| {
            ui.label(RichText::new("Save bundles").size(22.).strong());
            if bundles.is_empty() {
                ui.label("Imported saves and backups appear here.");
                if self.receiver.is_none() && ui.button("Refresh bundles").clicked() {
                    self.start_worker("save-list", json!({}));
                }
                return;
            }
            let label = |b: &Value| {
                format!(
                    "{} · {}{}",
                    b["kind"].as_str().unwrap_or("Saves"),
                    b["created"].as_str().unwrap_or(""),
                    if b["id"].as_str() == active.as_deref() {
                        " · Active"
                    } else {
                        ""
                    }
                )
            };
            let selected = bundles
                .iter()
                .find(|b| b["id"].as_str() == self.selected_save_bundle.as_deref());
            egui::ComboBox::from_id_salt("save-bundle-selector")
                .width(ui.available_width().min(460.))
                .selected_text(
                    selected
                        .map(&label)
                        .unwrap_or_else(|| "Select save bundle".into()),
                )
                .show_ui(ui, |ui| {
                    for bundle in &bundles {
                        if let Some(id) = bundle["id"].as_str() {
                            if ui
                                .selectable_value(
                                    &mut self.selected_save_bundle,
                                    Some(id.to_owned()),
                                    label(bundle),
                                )
                                .changed()
                            {
                                self.delete_save_bundle = None;
                                self.confirm_save_import = None;
                            }
                        }
                    }
                });
            if let Some(bundle) = bundles
                .iter()
                .find(|b| b["id"].as_str() == self.selected_save_bundle.as_deref())
            {
                let id = bundle["id"].as_str().unwrap().to_owned();
                ui.label(format!(
                    "{} files · {}",
                    bundle["files"],
                    format_bytes(bundle["bytes"].as_u64().unwrap_or(0))
                ));
                if let Some(library) = &self.settings.library {
                    let root = library
                        .join("userdata/save-bundles")
                        .join(&id)
                        .join("files");
                    if self.save_preview_key.as_ref() != Some(&root) {
                        self.save_preview_textures.clear();
                        self.save_preview_key = Some(root.clone());
                    }
                    ui.label(RichText::new("Saved slots in this bundle").strong());
                    ui.label("Snapshot previews. Restore loads the complete bundle.");
                    if let Some(previews) = bundle["previews"].as_array().filter(|p| !p.is_empty())
                    {
                        egui::ScrollArea::vertical()
                            .id_salt("save-slot-previews")
                            .max_height(320.)
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for slot in previews {
                                        ui.vertical(|ui| {
                                            ui.set_width(200.);
                                            let caption = slot["caption"].as_str().unwrap_or("");
                                            let texture = self
                                                .save_preview_textures
                                                .entry(caption.to_owned())
                                                .or_insert_with(|| {
                                                    save_preview::texture(ui.ctx(), &root, caption)
                                                });
                                            let (rect, _) = ui.allocate_exact_size(
                                                Vec2::new(192., 108.),
                                                egui::Sense::hover(),
                                            );
                                            ui.painter().rect_filled(
                                                rect,
                                                4.,
                                                Color32::from_rgb(20, 27, 34),
                                            );
                                            if let Some(texture) = texture {
                                                let size = texture.size_vec2();
                                                let image_rect = egui::Rect::from_center_size(
                                                    rect.center(),
                                                    size,
                                                );
                                                ui.painter().image(
                                                    texture.id(),
                                                    image_rect,
                                                    egui::Rect::from_min_max(
                                                        egui::Pos2::ZERO,
                                                        egui::pos2(1., 1.),
                                                    ),
                                                    Color32::WHITE,
                                                );
                                            } else {
                                                ui.painter().text(
                                                    rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    "No screenshot available",
                                                    egui::FontId::proportional(14.),
                                                    MUTED,
                                                );
                                            }
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} · Slot {}",
                                                    slot["profile"].as_str().unwrap_or("Save"),
                                                    slot["slot"].as_str().unwrap_or("?")
                                                ))
                                                .strong(),
                                            );
                                            ui.label(format!(
                                                "Save file: {}",
                                                slot["modified"].as_str().unwrap_or("Unknown date")
                                            ));
                                        });
                                    }
                                });
                            });
                    } else {
                        ui.label("No slot previews available for this bundle.");
                    }
                }
                if Some(&id) == active.as_ref() {
                    ui.label(
                        RichText::new(
                            "Active save bundle. Export save files includes your latest progress.",
                        )
                        .color(MINT),
                    );
                }
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(idle, egui::Button::new("Restore bundle"))
                        .clicked()
                    {
                        self.confirm_save_import = None;
                        self.start_worker("save-bundle-stage", json!({"bundle_id":id}));
                    }
                    if ui
                        .add_enabled(idle, egui::Button::new("Export bundle"))
                        .clicked()
                    {
                        if let Some(library) = &self.settings.library {
                            self.export_saves(
                                library
                                    .join("userdata/save-bundles")
                                    .join(&id)
                                    .join("files"),
                            );
                        }
                    }
                    if ui
                        .add_enabled(
                            idle && Some(&id) != active.as_ref(),
                            egui::Button::new("Delete"),
                        )
                        .on_hover_text("Restore another bundle before deleting the active bundle.")
                        .clicked()
                    {
                        self.delete_save_bundle = Some(id.clone());
                    }
                });
                if self.delete_save_bundle.as_deref() == Some(&id) {
                    ui.label("Delete this saved bundle? Current save files will stay in place.");
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(idle, egui::Button::new("Delete bundle"))
                            .clicked()
                        {
                            self.delete_save_bundle = None;
                            self.start_worker("save-bundle-delete", json!({"bundle_id":id}));
                        }
                        if ui.button("Cancel").clicked() {
                            self.delete_save_bundle = None;
                        }
                    });
                }
            }
        });
    }
    fn saves(&mut self, ui: &mut egui::Ui) {
        Self::title(ui, "Save files", "Import, backups and restore");
        let source = self
            .settings
            .library
            .as_ref()
            .map(|p| p.join("userdata/saves"));
        let idle = self.receiver.is_none() && self.child_version.is_none();
        if self.save_bundle_library != self.settings.library && idle && !self.smoke {
            self.save_bundle_library = self.settings.library.clone();
            self.save_bundles = Value::Null;
            if self.settings.library.is_some() {
                self.start_worker("save-list", json!({}));
            }
        }
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    source.as_ref().is_some_and(|p| p.is_dir()),
                    egui::Button::new("Open active saves"),
                )
                .clicked()
            {
                if let Some(path) = &source {
                    if let Err(error) = open_folder(path) {
                        self.status = format!("Could not open active saves: {error:#}");
                    }
                }
            }
            if ui
                .add_enabled(
                    source.as_ref().is_some_and(|p| p.is_dir()) && idle,
                    egui::Button::new("Create backup"),
                )
                .clicked()
            {
                self.start_worker("save-backup", json!({}));
            }
            if ui
                .add_enabled(
                    source.as_ref().is_some_and(|p| p.is_dir()) && idle,
                    egui::Button::new("Export save files"),
                )
                .clicked()
            {
                if let Some(path) = source.clone() {
                    self.export_saves(path);
                }
            }
        });
        ui.add_space(12.0);
        self.save_bundle_card(ui, idle);
        ui.add_space(12.0);
        ui.label(RichText::new("Import save folder").size(22.0).strong());
        ui.label("Switch saves are copied directly. Wii U saves are converted when needed.");
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    idle && !self.builds.is_empty(),
                    egui::Button::new("Choose folder"),
                )
                .clicked()
            {
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("Choose BotW save backup")
                    .pick_folder()
                {
                    self.settings.save_source = Some(folder);
                    self.save_candidates.clear();
                    self.save_report = None;
                    self.save_stage = None;
                    self.confirm_save_import = None;
                    self.save();
                    self.start_worker("save-preview", json!({}));
                }
            }
            if ui
                .add_enabled(
                    idle && self.settings.library.is_some(),
                    egui::Button::new("Restore backup ZIP"),
                )
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose save backup")
                    .add_filter("Save backup", &["zip"])
                    .pick_file()
                {
                    self.start_worker("save-stage", json!({"save_archive":path}));
                }
            }
        });
        if !self.save_candidates.is_empty() {
            ui.label("Multiple save bundles found. Select one to import.");
            for profile in self.save_candidates.clone() {
                let label = self
                    .settings
                    .save_source
                    .as_ref()
                    .and_then(|base| profile.strip_prefix(base).ok())
                    .unwrap_or(&profile)
                    .display()
                    .to_string();
                if ui.add_enabled(idle, egui::Button::new(label)).clicked() {
                    self.settings.save_source = Some(profile);
                    self.save_candidates.clear();
                    self.save();
                    self.start_worker("save-preview", json!({}));
                }
            }
        }
        if let Some(report) = self.save_report.clone() {
            Self::card(ui, |ui| {
                ui.label(format!(
                    "Source format: {}",
                    report["format"].as_str().unwrap_or("Detected")
                ));
                ui.label(format!(
                    "Save slots: {}",
                    report["slots"].as_array().map_or(0, Vec::len)
                ));
                ui.label(format!("Files: {}", report["files"]));
                ui.label(if report["conversion"].as_bool() == Some(true) {
                    "Wii U conversion required"
                } else {
                    "Native Switch saves · direct copy"
                });
                if let Some(stage) = self.save_stage.clone() {
                    if self.confirm_save_import.as_ref() == Some(&stage) {
                        ui.add_space(12.);
                        ui.label(RichText::new("Confirm save import").strong().color(MINT));
                        ui.label("Current save files will be backed up before importing. Close the game first.");
                        ui.horizontal_wrapped(|ui| {
                            if Self::primary(ui, "Confirm import", idle) {
                                self.confirm_save_import = None;
                                self.start_worker("save-install", json!({"save_stage":stage}));
                            }
                            let cancel = ui.add_enabled(idle, egui::Button::new("Cancel"));
                            self.workflow_targets[4] = Some(cancel.rect.center());
                            if cancel.clicked() {
                                self.confirm_save_import = None;
                            }
                        });
                    } else {
                        self.workflow_targets[3] =
                            Some(ui.next_widget_position() + Vec2::new(90., 22.));
                        if Self::primary(ui, "Import save files", idle) {
                            self.confirm_save_import = Some(stage);
                        }
                    }
                } else if Self::primary(ui, "Prepare import", idle) {
                    self.start_worker("save-stage", json!({}));
                }
            });
        }
        ui.add_space(12.0);
        ui.label(
            RichText::new(
                "Close games started outside the launcher before importing or restoring.",
            )
            .color(MUTED),
        );
    }
    fn invalidate_storage(&mut self) {
        self.sizes.clear();
        self.build_sizes.clear();
        self.cleanup_sizes.clear();
        self.storage_scanned = false;
    }
    fn shared_cleanup(&mut self, ui: &mut egui::Ui) {
        let idle = self.receiver.is_none() && self.child_version.is_none();
        let measured = !self.cleanup_sizes.is_empty();
        let total = self
            .cleanup_sizes
            .iter()
            .fold(0u64, |sum, row| sum.saturating_add(row.bytes));
        let blocked = self.cleanup_sizes.iter().any(|row| row.blocked.is_some());
        let groups: &[(&str, &[&str], &str)] = &[
            (
                "Working copies",
                &["work/ncas", "work/built/extracted"],
                "Recreated from your original packages and keys. The next setup will need to extract and prepare the game again.",
            ),
            (
                "Preparation caches",
                &[
                    "work/built/cache/gamecode",
                    "work/built/cache/spirv",
                    "work/built/cache/xlate",
                ],
                "Regenerated during setup. Preparation can take longer after cleanup.",
            ),
            (
                "Release files and downloads",
                &["work/release", "work/downloads", "downloads"],
                "Unpacked or downloaded again when needed. Internet access may be required.",
            ),
        ];
        let summary: Vec<_> = groups
            .iter()
            .map(|(label, categories, explanation)| {
                let size = self
                    .cleanup_sizes
                    .iter()
                    .filter(|row| categories.contains(&row.category))
                    .fold(0u64, |sum, row| sum.saturating_add(row.bytes));
                (*label, size, *explanation)
            })
            .collect();
        ui.label(
            RichText::new(if measured {
                format!("{} in rebuildable setup data", format_bytes(total))
            } else {
                "Refresh usage to calculate reclaimable space".into()
            })
            .size(26.)
            .strong()
            .color(MINT),
        );
        ui.label("Cleanup keeps installed builds, original packages and keys, saves, settings and runtime caches.");
        ui.horizontal_wrapped(|ui| {
            if ui.add_enabled(idle && measured && !blocked && total > 0,
                egui::Button::new("Clean setup data")).clicked() {
                let mut message = String::from("Remove these shared setup files?\n\n");
                for (label, bytes, _) in &summary {
                    if *bytes > 0 { message.push_str(&format!("{label}: {}\n", format_bytes(*bytes))); }
                }
                message.push_str(&format!("\nLast measured total: {}.\n\nInstalled builds, original packages and keys, saves, settings, runtime caches, logs and unknown files are kept.\n\nThe next setup may need to copy and extract the original packages, compile again, and download release files. This can take substantial time. All targets and original-file availability are checked again before deletion.", format_bytes(total)));
                self.confirmation = Some(Confirmation { title: "Clean setup data".into(), message,
                    action: ConfirmAction::Cleanup("rebuildable") });
            }
            if ui.add_enabled(self.receiver.is_none(), egui::Button::new("Refresh estimate")).clicked() {
                self.measure_storage();
            }
        });
        if blocked {
            let reasons: std::collections::BTreeSet<_> = self
                .cleanup_sizes
                .iter()
                .filter_map(|row| row.blocked.as_deref())
                .collect();
            for reason in reasons {
                ui.label(
                    RichText::new(format!("Cleanup unavailable: {reason}"))
                        .small()
                        .color(MUTED),
                );
            }
        }
        for (label, bytes, explanation) in &summary {
            if *bytes >= 1024 * 1024 {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(*label).strong());
                    ui.label(format_bytes(*bytes));
                });
                ui.label(RichText::new(*explanation).small().color(MUTED));
            }
        }
        let small: Vec<_> = summary
            .iter()
            .filter(|(_, bytes, _)| *bytes > 0 && *bytes < 1024 * 1024)
            .collect();
        if !small.is_empty() {
            let bytes = small
                .iter()
                .fold(0u64, |sum, (_, n, _)| sum.saturating_add(*n));
            egui::CollapsingHeader::new(format!(
                "Small items (under 1 MiB each) · {}",
                format_bytes(bytes)
            ))
            .id_salt("cleanup-small-items")
            .show(ui, |ui| {
                for (label, bytes, _) in small {
                    ui.label(format!("{label}: {}", format_bytes(*bytes)));
                }
            });
        }
        if measured {
            let workspace = self
                .sizes
                .iter()
                .find(|(label, _)| label == "Build files")
                .map(|(_, bytes)| *bytes)
                .unwrap_or(0);
            let classified = self
                .cleanup_sizes
                .iter()
                .filter(|row| row.category.starts_with("work/"))
                .fold(0u64, |sum, row| sum.saturating_add(row.bytes));
            let kept = workspace.saturating_sub(classified);
            if kept >= 1024 * 1024 {
                ui.label(
                    RichText::new(format!(
                        "Other workspace files kept: {}",
                        format_bytes(kept)
                    ))
                    .small()
                    .color(MUTED),
                );
            }
        }
    }
    fn measure_storage(&mut self) {
        if self.receiver.is_some() {
            return;
        }
        self.storage_scanned = true;
        self.storage_scan_count += 1;
        let data = self.data.clone();
        let library = self.settings.library.clone();
        let working = self.settings.working_folder.clone();
        let runtime = self.settings.worker_runtime_folder.clone();
        let installed = self.builds.clone();
        let settings = self.settings.clone();
        self.work("Measuring storage", move |cancel| {
            let mut rows = Vec::new();
            let mut build_sizes = Vec::new();
            for build in installed {
                build_sizes.push((build.root.clone(), tree_size(&build.root, &cancel)?));
            }
            if let Some(library) = library {
                for (label, folder) in [
                    ("Installed builds", "versions"),
                    ("Save files", "userdata/saves"),
                    ("Runtime caches", "userdata/cache"),
                    ("Save import backups", "userdata/save-backups"),
                    ("Save bundles", "userdata/save-bundles"),
                ] {
                    rows.push((label.into(), tree_size(&library.join(folder), &cancel)?));
                }
            }
            for (label, folder) in [
                ("Tools", "tools"),
                ("Build files", "work"),
                ("Downloads", "downloads"),
                ("Backups", "backups"),
            ] {
                let path = if folder == "work" {
                    working.clone().unwrap_or_else(|| data.join(folder))
                } else {
                    data.join(folder)
                };
                rows.push((label.into(), tree_size(&path, &cancel)?));
            }
            if let Some(runtime) = runtime {
                if runtime != data.join("tools") {
                    rows.push(("Worker runtime".into(), tree_size(&runtime, &cancel)?));
                }
            }
            let mut interrupted = 0u64;
            for entry in std::fs::read_dir(&data)? {
                let entry = entry?;
                if entry.file_name().to_string_lossy().starts_with(".cleanup-") {
                    interrupted = interrupted
                        .checked_add(tree_size(&entry.path(), &cancel)?)
                        .ok_or_else(|| anyhow::anyhow!("Storage size overflow"))?;
                }
            }
            if interrupted > 0 {
                rows.push(("Interrupted cleanup".into(), interrupted));
            }
            let cleanup_sizes = management::cleanup_usage(&data, &settings, &cancel)?;
            Ok(Done::Storage(rows, build_sizes, cleanup_sizes))
        });
    }
    fn storage(&mut self, ui: &mut egui::Ui) {
        Self::title(ui, "Storage", "Builds, save files and reusable tools");
        if self.builds.is_empty() {
            ui.label("No installed builds. Shared setup files are listed below.");
        } else {
            ui.label(RichText::new("Storage by build").size(22.).strong());
            let builds = self.builds.clone();
            egui::ComboBox::from_id_salt("storage-build-selector")
                .selected_text(
                    self.selected()
                        .map(|b| b.version)
                        .unwrap_or_else(|| "Select build".into()),
                )
                .show_ui(ui, |ui| {
                    for build in &builds {
                        if ui
                            .selectable_value(
                                &mut self.settings.selected,
                                Some(build.version.clone()),
                                &build.version,
                            )
                            .changed()
                        {
                            self.save();
                        }
                    }
                });
            if let Some(build) = self.selected() {
                let measured = self
                    .build_sizes
                    .iter()
                    .find(|(path, _)| path == &build.root)
                    .map(|(_, bytes)| *bytes);
                let total = self
                    .sizes
                    .iter()
                    .fold(0u64, |sum, (_, bytes)| sum.saturating_add(*bytes));
                ui.add_space(8.);
                Self::card(ui, |ui| {
                    ui.label(
                        RichText::new("SELECTED BUILD · SHARE OF MANAGED STORAGE")
                            .small()
                            .color(MINT),
                    );
                    if let Some(bytes) = measured.filter(|_| !self.sizes.is_empty()) {
                        let fraction = if total == 0 {
                            0.
                        } else {
                            (bytes as f64 / total as f64).clamp(0., 1.) as f32
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format_bytes(bytes))
                                    .font(egui::FontId::new(
                                        36.,
                                        egui::FontFamily::Name("InterfaceBold".into()),
                                    ))
                                    .color(MINT),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "of {} across all builds and shared storage",
                                    format_bytes(total)
                                ))
                                .size(23.),
                            );
                        });
                        ui.add_space(6.);
                        ui.add(
                            egui::ProgressBar::new(fraction)
                                .desired_width(ui.available_width())
                                .fill(MINT)
                                .text(format!("{:.1}% of total managed storage", fraction * 100.)),
                        );
                        let installed = self
                            .sizes
                            .iter()
                            .find(|(label, _)| label == "Installed builds")
                            .map(|(_, size)| *size)
                            .unwrap_or(0);
                        let workspace = self
                            .sizes
                            .iter()
                            .find(|(label, _)| label == "Build files")
                            .map(|(_, size)| *size)
                            .unwrap_or(0);
                        let shared = self
                            .sizes
                            .iter()
                            .filter(|(label, _)| {
                                label != "Installed builds" && label != "Build files"
                            })
                            .fold(0u64, |sum, (_, size)| sum.saturating_add(*size));
                        ui.add_space(8.);
                        egui::Grid::new("storage-total-breakdown")
                            .num_columns(2)
                            .spacing([24., 6.])
                            .show(ui, |ui| {
                                for (label, size, color) in [
                                    ("Selected installed build", bytes, MINT),
                                    (
                                        "Other installed builds",
                                        installed.saturating_sub(bytes),
                                        MUTED,
                                    ),
                                    ("Shared setup workspace", workspace, MUTED),
                                    (
                                        "Saves, runtime caches, tools and other shared files",
                                        shared,
                                        MUTED,
                                    ),
                                ] {
                                    ui.label(RichText::new(label).color(color));
                                    ui.label(RichText::new(format_bytes(size)).color(color));
                                    ui.end_row();
                                }
                                ui.label(RichText::new("Total across managed folders").strong());
                                ui.label(RichText::new(format_bytes(total)).strong());
                                ui.end_row();
                            });
                        ui.add_space(6.);
                        ui.label(RichText::new("The setup workspace includes extracted working copies, downloaded releases and compiler caches, in addition to installed builds.").small().color(MUTED));
                        ui.label(RichText::new("This total adds the file sizes in the managed folders listed below, which may be on different drives. It is not drive capacity or free space.").small().color(MUTED));
                    } else {
                        ui.label(RichText::new("Usage not measured").size(28.).strong());
                        ui.label(
                            RichText::new(
                                "Refresh usage to compare this build with total managed storage.",
                            )
                            .color(MUTED),
                        );
                    }
                });
                if ui.button("Manage this build’s storage").clicked() {
                    self.storage_focus = Some(build.version);
                    self.page = Page::Home;
                }
            }
        }
        if !self.cleanup_sizes.is_empty() {
            let reclaimable = self
                .cleanup_sizes
                .iter()
                .fold(0u64, |sum, row| sum.saturating_add(row.bytes));
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} rebuildable setup data",
                        format_bytes(reclaimable)
                    ))
                    .color(MINT),
                );
                if ui.button("Review cleanup").clicked() {
                    self.cleanup_focus = true;
                }
            });
        }
        ui.add_space(14.);
        if !self.storage_scanned && self.receiver.is_none() && !self.smoke {
            self.measure_storage();
        }
        let refresh = ui.add_enabled(self.receiver.is_none(), egui::Button::new("Refresh usage"));
        self.workflow_targets[2] = Some(refresh.rect.center());
        if refresh.clicked() {
            self.measure_storage();
        }
        ui.label(
            RichText::new("Cached for this session. Refresh usage to update totals.")
                .small()
                .color(MUTED),
        );
        ui.add_space(14.);
        if self.sizes.is_empty() {
            ui.label(
                RichText::new(if self.receiver.is_some() {
                    "Measuring storage…"
                } else {
                    "Refresh usage to measure storage."
                })
                .color(MUTED),
            );
        } else {
            let total = self
                .sizes
                .iter()
                .fold(0u64, |a, (_, n)| a.saturating_add(*n));
            ui.label(RichText::new("Usage by category").size(22.).strong());
            ui.label(
                RichText::new(format!("{} in all managed folders · installed builds, setup workspace and shared files", format_bytes(total)))
                    .color(MUTED),
            );
            ui.add_space(12.);
            let colors = [
                MINT,
                Color32::from_rgb(128, 176, 222),
                Color32::from_rgb(175, 157, 214),
                Color32::from_rgb(218, 181, 122),
            ];
            let (bar, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.), egui::Sense::hover());
            ui.painter().rect_filled(bar, 4., CARD);
            let mut x = bar.left();
            for (index, (_, bytes)) in self.sizes.iter().enumerate() {
                let width = bar.width() * (*bytes as f32 / total.max(1) as f32);
                if width > 0. {
                    ui.painter().rect_filled(
                        egui::Rect::from_min_size(
                            egui::pos2(x, bar.top()),
                            Vec2::new(width, bar.height()),
                        ),
                        0.,
                        colors[index % colors.len()],
                    );
                }
                x += width;
            }
            ui.add_space(16.);
            for (index, (label, bytes)) in self.sizes.clone().into_iter().enumerate() {
                if bytes < 1024 * 1024 {
                    continue;
                }
                ui.horizontal(|ui| {
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.), egui::Sense::hover());
                    ui.painter()
                        .circle_filled(dot.center(), 4., colors[index % colors.len()]);
                    ui.vertical(|ui| {
                        ui.set_max_width((ui.available_width() - 120.).max(120.));
                        ui.label(&label);
                        ui.label(RichText::new(match label.as_str() {
                            "Installed builds" => "All installed versions · select a build above to manage its files",
                            "Save files" => "Current saves · shared by all builds in this library",
                            "Runtime caches" => "Runtime and shader caches · shared by builds in this library",
                            "Save import backups" => "Retained before save imports · shared by this library",
                            "Save bundles" => "Imported and backup snapshots · manage in Save files",
                            "Tools" | "Worker runtime" => "Setup dependencies · reused across builds",
                            "Build files" => "Shared setup workspace · includes extraction, release downloads and compiler cache",
                            "Downloads" => "Downloaded setup dependencies · reused across builds",
                            "Backups" => "Companion backups · separate from installed build files",
                            "Interrupted cleanup" => "Files retained after incomplete cleanup · open Application data under Advanced locations to review",
                            _ => "",
                        }).small().color(MUTED));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format_bytes(bytes)).color(MUTED));
                    });
                });
                ui.separator();
            }
            let small: Vec<_> = self
                .sizes
                .iter()
                .filter(|(_, bytes)| *bytes > 0 && *bytes < 1024 * 1024)
                .collect();
            if !small.is_empty() {
                let total = small
                    .iter()
                    .fold(0u64, |sum, (_, bytes)| sum.saturating_add(*bytes));
                egui::CollapsingHeader::new(format!(
                    "Small items (under 1 MiB each) · {}",
                    format_bytes(total)
                ))
                .id_salt("storage-small-items")
                .show(ui, |ui| {
                    for (label, bytes) in small {
                        ui.label(format!("{label}: {}", format_bytes(*bytes)));
                    }
                });
            }
        }
        ui.add_space(16.);
        Self::card(ui, |ui| {
            if self.cleanup_focus && !self.cleanup_sizes.is_empty() {
                ui.scroll_to_cursor(Some(egui::Align::TOP));
                self.cleanup_focus = false;
            }
            ui.label(RichText::new("Reclaimable setup data").size(22.).strong());
            ui.label(
                RichText::new("What can be recreated, how much it uses, and what cleanup changes.")
                    .color(MUTED),
            );
            self.shared_cleanup(ui);
        });
        ui.add_space(16.);
        egui::CollapsingHeader::new("Storage locations").show(ui, |ui| {
            ui.label(format!("Application data: {}", self.data.display()));
            if ui.button("Open application data").clicked() {
                let _ = open_folder(&self.data);
            }
            if ui
                .add_enabled(
                    self.receiver.is_none(),
                    egui::Button::new("Change worker runtime location"),
                )
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose managed worker runtime storage")
                    .pick_folder()
                {
                    self.settings.worker_runtime_folder = Some(path);
                    self.save();
                }
            }
            if let Some(path) = &self.settings.worker_runtime_folder {
                ui.label(path.display().to_string());
            }
            if ui
                .add_enabled(
                    self.receiver.is_none(),
                    egui::Button::new("Change build-file location"),
                )
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose working storage")
                    .pick_folder()
                {
                    self.settings.working_folder = Some(path);
                    self.save();
                }
            }
            if let Some(path) = &self.settings.working_folder {
                ui.label(path.display().to_string());
            }
            if let Some(path) = &self.settings.library {
                ui.label(format!("Game library: {}", path.display()));
            }
        });
    }
    fn show_confirmation(&mut self, ctx: &egui::Context) {
        let Some(confirmation) = &self.confirmation else {
            return;
        };
        let mut accept = false;
        let mut cancel = false;
        let response = egui::Modal::new(egui::Id::new("companion-confirmation")).show(ctx, |ui| {
            ui.set_width(420.);
            ui.heading(&confirmation.title);
            ui.add_space(12.);
            ui.label(&confirmation.message);
            ui.add_space(16.);
            ui.horizontal(|ui| {
                cancel = ui.button("Cancel").clicked();
                accept = visual::action(
                    ui,
                    if matches!(&confirmation.action, ConfirmAction::UpdateBuild(_, _)) {
                        "Confirm update"
                    } else {
                        "Confirm"
                    },
                    self.receiver.is_none() && self.child_version.is_none(),
                )
                .clicked();
            });
        });
        if cancel || response.should_close() {
            self.confirmation = None;
        } else if accept {
            let action = self.confirmation.take().unwrap().action;
            self.invalidate_storage();
            match action {
                ConfirmAction::Cleanup(category) => {
                    let data = self.data.clone();
                    let settings = self.settings.clone();
                    self.work("Cleaning managed storage", move |cancel| {
                        let bytes = management::cleanup(&data, category, &settings, &cancel)?;
                        Ok(Done::Cleaned(bytes))
                    });
                }
                ConfirmAction::UpdateBuild(from, target) => self.begin_build_update(from, target),
                ConfirmAction::RemoveBuild(build, library) => {
                    self.work("Removing build", move |cancel| {
                        management::remove_build(&library, &build.version, &cancel)?;
                        Ok(Done::Operation("build-change".into()))
                    });
                }
                ConfirmAction::Install(destination) => {
                    let mut settings = self.settings.clone();
                    if self.builds.is_empty()
                        && settings.library.as_ref() == Some(&self.data.join("games/Savage Wind"))
                    {
                        settings.library =
                            Some(destination.join("companion-data/games/Savage Wind"));
                    }
                    self.work("Installing Companion", move |_| {
                        let source = std::env::current_exe()?;
                        let path = install::copy_release(
                            source.parent().unwrap(),
                            &destination,
                            &settings,
                        )?;
                        let shortcut = install::shortcut(&path).is_ok();
                        Ok(Done::Installed(path, shortcut))
                    });
                }
                ConfirmAction::LauncherUpdate(path, package) => {
                    match updater::apply(&path, &package, &self.data) {
                        Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                        Err(error) => self.status = format!("Launcher update stopped: {error}"),
                    }
                }
            }
        }
    }
    fn settings_page(&mut self, ui: &mut egui::Ui) {
        Self::title(ui, "Settings", "Release channels and application settings");
        if ui
            .add_enabled(
                self.receiver.is_none() && self.child_version.is_none(),
                egui::Button::new("Install Companion"),
            )
            .clicked()
        {
            if let Some(parent) = rfd::FileDialog::new()
                .set_title("Choose a parent folder for Companion")
                .pick_folder()
            {
                let destination = parent.join("Savage Wind Companion");
                self.confirmation = Some(Confirmation {
                    title: "Install Companion".into(),
                    message: format!(
                        "Install Companion to {}? Existing application folders are preserved.",
                        destination.display()
                    ),
                    action: ConfirmAction::Install(destination),
                });
            }
        }
        ui.add_space(12.0);
        Self::card(ui, |ui| {
            self.after_build_options(ui);
            ui.separator();
            ui.label("Game releases");
            ui.horizontal(|ui| {
                let mut changed = false;
                changed |= ui
                    .selectable_value(&mut self.settings.game_channel, Channel::Stable, "Release")
                    .changed();
                changed |= ui
                    .selectable_value(
                        &mut self.settings.game_channel,
                        Channel::Preview,
                        "Pre-release",
                    )
                    .changed();
                if changed {
                    self.game_update_target = None;
                    self.settings.release_version = None;
                    self.save();
                }
            });
            ui.separator();
            ui.label("Companion releases");
            ui.horizontal(|ui| {
                let mut changed = false;
                changed |= ui
                    .selectable_value(
                        &mut self.settings.launcher_channel,
                        Channel::Stable,
                        "Release",
                    )
                    .changed();
                changed |= ui
                    .selectable_value(
                        &mut self.settings.launcher_channel,
                        Channel::Preview,
                        "Pre-release",
                    )
                    .changed();
                if changed {
                    self.save();
                    self.check_launcher_updates();
                }
            });
            ui.label(
                RichText::new("Companion updates are separate from game updates. Checks never install updates automatically.").color(MUTED),
            );
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        self.receiver.is_none(),
                        egui::Button::new("Choose launcher update package"),
                    )
                    .clicked()
                {
                    if let Some(package) = rfd::FileDialog::new()
                        .add_filter("Launcher package", &["zip"])
                        .pick_file()
                    {
                        let data = self.data.clone();
                        self.work("Verifying launcher update", move |_| {
                            let (path, package) = updater::stage(&package, &data)?;
                            Ok(Done::LauncherStaged(path, package))
                        });
                    }
                }
            });
            ui.label(
                RichText::new(
                    "Check and install Companion updates beside the version in the header.",
                )
                .small()
                .color(MUTED),
            );
        });
        ui.add_space(12.0);
        if ui
            .checkbox(
                &mut self.settings.check_updates_on_start,
                "Check for Companion and game updates at startup",
            )
            .changed()
        {
            self.save();
        }
        egui::CollapsingHeader::new("Advanced").show(ui, |ui| {
            ui.label("Optional Companion release feed (HTTPS; leave blank for project releases)");
            let mut feed = self.settings.update_feed.clone().unwrap_or_default();
            if ui.text_edit_singleline(&mut feed).lost_focus() {
                let selected = if feed.trim().is_empty() {
                    None
                } else {
                    Some(feed.trim().into())
                };
                if self.settings.update_feed != selected {
                    self.settings.update_feed = selected;
                    self.save();
                    self.check_launcher_updates();
                }
            }
            if ui
                .add_enabled(
                    self.receiver.is_none(),
                    egui::Button::new("Compiler override"),
                )
                .clicked()
            {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose reviewed Clang compiler")
                    .add_filter("Compiler", &["exe"])
                    .pick_file()
                {
                    self.settings.compiler = Some(path);
                    self.save();
                }
            }
            if ui.button("Use recommended tools").clicked() {
                self.settings.compiler = None;
                self.save();
            }
            if ui.button("Open operation logs").clicked() {
                let path = self
                    .settings
                    .working_folder
                    .clone()
                    .unwrap_or_else(|| self.data.join("work"))
                    .join("logs");
                let _ = open_folder(&path);
            }
        });
        ui.add_space(20.0);
        ui.label(format!(
            "Savage Wind Companion {}",
            env!("CARGO_PKG_VERSION")
        ));
        ui.hyperlink_to(
            "Savage Wind Recomp",
            "https://github.com/Revivedx/SavageWindRecomp",
        );
        ui.label(RichText::new("Unofficial companion. Not affiliated with or endorsed by Savage Wind's maintainers or Nintendo.").small().color(MUTED));
        ui.collapsing("About & credits", |ui| {
            ui.label("Independent launcher and build manager. Original Companion source is MIT licensed.");
            ui.hyperlink_to("TotK Recomp · installer inspiration", "https://github.com/valentderah/totk-pc-recomp");
            ui.label("Includes licensed MacNativeGames container helpers, Savage Wind's save converter and verification key, hactool patches, and Source Sans 3. Complete source credits and licenses accompany the package.");
            if ui.button("Open application folder").clicked() {
                if let Ok(executable) = std::env::current_exe() {
                    let _ = open_folder(executable.parent().unwrap());
                }
            }
        });
    }
}
impl eframe::App for Launcher {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        if !(self.interaction_test || self.update_check_test || !self.workflow_test.is_empty())
            || self.started.elapsed() < Duration::from_millis(600)
            || self.receiver.is_some()
        {
            return;
        }
        // Exercise the actual widgets through egui input without moving the
        // desktop cursor or taking focus away from another application.
        if self.workflow_test == "channel"
            && (self.releases.is_none() || self.release_receiver.is_some())
        {
            return;
        }
        let clicks = if self.workflow_test == "build-navigation" {
            [
                self.interaction_targets[4],
                self.build_progress_target,
                self.interaction_targets[2],
                self.build_progress_target,
                self.interaction_targets[4],
                None,
            ]
        } else if self.workflow_test == "build-nightly" {
            [
                self.workflow_targets[2],
                self.workflow_targets[3],
                self.workflow_targets[5],
                None,
                None,
                None,
            ]
        } else if ["build-select", "build-update"].contains(&self.workflow_test.as_str()) {
            [self.workflow_targets[5], None, None, None, None, None]
        } else if self.workflow_test.starts_with("build-") {
            [None; 6]
        } else if self.workflow_test.starts_with("storage") {
            [
                self.interaction_targets[2],
                self.interaction_targets[4],
                self.interaction_targets[2],
                self.interaction_targets[4],
                self.interaction_targets[2],
                if self.workflow_test == "storage-refresh" {
                    self.workflow_targets[2]
                } else {
                    None
                },
            ]
        } else if self.workflow_test.starts_with("save-confirm") {
            [
                self.workflow_targets[3],
                if self.workflow_test == "save-confirm-cancel" {
                    self.workflow_targets[4]
                } else {
                    None
                },
                None,
                None,
                None,
                None,
            ]
        } else if self.workflow_test == "channel" {
            [
                self.workflow_targets[0],
                self.workflow_targets[1],
                None,
                None,
                None,
                None,
            ]
        } else if ["companion-check", "companion-ready"].contains(&self.workflow_test.as_str()) {
            [self.companion_update_target, None, None, None, None, None]
        } else if self.workflow_test == "companion-available" {
            [None; 6]
        } else if self.update_check_test {
            [self.update_target, None, None, None, None, None]
        } else {
            self.interaction_targets
        };
        let tick = self.interaction_tick;
        self.interaction_tick += 1;
        if tick < 8 {
            return;
        }
        let index = (tick - 8) / 4;
        let phase = (tick - 8) % 4;
        if self.workflow_test == "build-navigation" && index < 5 && phase == 3 {
            let expanded = self.build_progress.as_ref().is_some_and(|run| run.expanded);
            let expected_expanded = index == 1 || index == 3;
            if expanded == expected_expanded
                && (expanded
                    || self.page
                        == if index == 2 {
                            Page::Storage
                        } else {
                            Page::Home
                        })
            {
                self.build_navigation_checks |= 1 << index;
            }
        }
        if index < clicks.len() && phase < 2 {
            let Some(pos) = clicks[index] else { return };
            input.events.push(egui::Event::PointerMoved(pos));
            input.events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: phase == 0,
                modifiers: egui::Modifiers::default(),
            });
        }
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(path) = &self.capture {
            for event in ctx.input(|i| i.events.clone()) {
                if let egui::Event::Screenshot { image, .. } = event {
                    let rgba: Vec<u8> = image.pixels.iter().flat_map(|p| p.to_array()).collect();
                    if let Err(error) = image::save_buffer_with_format(
                        path,
                        &rgba,
                        image.width() as u32,
                        image.height() as u32,
                        image::ColorType::Rgba8,
                        image::ImageFormat::Png,
                    ) {
                        eprintln!("Screenshot failed: {error}");
                    }
                    let _ = atomic_json(
                        &path.with_extension("json"),
                        &json!({
                            "width": image.width(), "height": image.height(),
                            "companion_checked": self.launcher_checked,
                            "companion_error": self.launcher_error.is_some(),
                            "companion_status": self.companion_update_status(),
                            "companion_confirmation": self.confirmation.as_ref().is_some_and(|c| matches!(c.action, ConfirmAction::LauncherUpdate(..))),
                            "release_checked": self.release_checked.is_some(),
                            "release_pending": self.release_receiver.is_some(),
                            "release_error": self.release_error.is_some(),
                            "game_update_result": self.game_update_status(),
                            "game_channel": self.settings.game_channel.label(),
                            "game_build_type": if self.settings.release_version.as_deref() == Some("nightly") { "nightly" } else if self.settings.game_channel == Channel::Stable { "release" } else { "pre-release" },
                            "storage_scan_count": self.storage_scan_count,
                            "storage_rows": self.sizes.len(),
                            "save_bundles": self.save_bundles,
                            "save_import_confirmation": self.confirm_save_import.is_some(),
                            "build_navigation_checks": self.build_navigation_checks,
                            "build_progress_expanded": self.build_progress.as_ref().is_some_and(|run| run.expanded),
                            "build_progress_running": self.build_progress.as_ref().is_some_and(|run| run.outcome == build_progress::Outcome::Running),
                            "updatable_builds": self.builds.iter().filter(|b| self.newer_release_for(&b.version).is_some()).map(|b| &b.version).collect::<Vec<_>>(),
                            "selected_build": self.settings.selected,
                            "game_update_target": self.selected_game_release().map(|r| r.tag_name),
                            "update_confirmation": self.confirmation.as_ref().and_then(|c| match &c.action { ConfirmAction::UpdateBuild(from, to) => Some(json!({"from":from,"to":to})), _ => None }),
                            "default_build": self.builds.iter().find(|b| b.current).map(|b| &b.version),
                            "home_card_sizes": self.home_card_rects.map(|rect| rect.map(|r| [r.width(), r.height()])),
                        }),
                    );
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            if !self.capture_requested
                && self.started.elapsed() > Duration::from_secs(3)
                && self.receiver.is_none()
                && (!(self.interaction_test || !self.workflow_test.is_empty())
                    || self.interaction_tick >= 32)
                && (!self.update_check_test
                    || (self.release_checked.is_some() && self.release_receiver.is_none()))
            {
                self.capture_requested = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::default()));
            }
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.poll();
        self.check_startup_updates();
        if ctx.input(|i| i.viewport().close_requested()) && self.receiver.is_some() {
            self.cancel.store(true, Ordering::Relaxed);
            self.status = "Stopping the current operation. Close after it finishes.".into();
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if self.smoke {
            self.smoke_frames += 1;
            self.page = match self.smoke_frames / 4 {
                0 => Page::Home,
                1 => Page::Setup,
                2 => Page::Saves,
                3 => Page::Storage,
                _ => Page::Settings,
            };
            if self.smoke_frames > 26 && self.started.elapsed() > Duration::from_secs(2) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        egui::TopBottomPanel::top("header")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(visual::BG)
                    .inner_margin(egui::Margin::symmetric(18, 9)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    app_icon::header(ui);
                    ui.label(RichText::new("Savage Wind Companion").size(19.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.companion_updates(ui);
                    });
                });
            });
        let busy = self.receiver.is_some()
            || self.release_receiver.is_some()
            || self.launch_receiver.is_some()
            || self
                .build_progress
                .as_ref()
                .is_some_and(|run| run.outcome == build_progress::Outcome::Running);
        egui::TopBottomPanel::bottom("status")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(if busy {
                        Color32::from_rgb(30, 43, 53)
                    } else {
                        visual::BG
                    })
                    .inner_margin(egui::Margin::symmetric(18, if busy { 10 } else { 7 })),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if let Some(run) = &mut self.build_progress {
                        if ui
                            .button(if run.expanded {
                                "Collapse details"
                            } else {
                                "Build details"
                            })
                            .clicked()
                        {
                            run.expanded = !run.expanded;
                        }
                    }
                    if busy {
                        ui.spinner();
                    }
                    let message = if self
                        .build_progress
                        .as_ref()
                        .is_some_and(|run| run.outcome == build_progress::Outcome::Running)
                    {
                        if self.cancel.load(Ordering::Relaxed) {
                            "Stopping safely…"
                        } else {
                            &self.build_progress.as_ref().unwrap().message
                        }
                    } else if self.receiver.is_none() && self.release_receiver.is_some() {
                        "Checking game releases…"
                    } else {
                        &self.status
                    };
                    ui.label(
                        RichText::new(message)
                            .size(if busy { 15. } else { 13. })
                            .color(if busy { Color32::WHITE } else { MUTED }),
                    );
                    if self.receiver.is_some()
                        && visual::action(ui, "Cancel", !self.cancel.load(Ordering::Relaxed))
                            .clicked()
                    {
                        self.cancel.store(true, Ordering::Relaxed);
                        self.status =
                            "Stopping safely… Waiting for the current operation to finish.".into();
                    }
                });
                if busy && !self.build_progress.as_ref().is_some_and(|run| run.expanded) {
                    if let Some(run) = self
                        .build_progress
                        .as_ref()
                        .filter(|run| run.outcome == build_progress::Outcome::Running)
                    {
                        ui.label(
                            RichText::new(Self::build_eta_label(run))
                                .small()
                                .color(MUTED),
                        );
                    }
                    let started = if self.receiver.is_some() {
                        self.work_started
                    } else {
                        self.release_started
                    };
                    let elapsed = started.map(|s| s.elapsed().as_secs()).unwrap_or(0);
                    let fraction = self.progress.filter(|_| self.receiver.is_some());
                    let eta = fraction.and_then(|n| {
                        self.progress_timing.and_then(|(start, first, samples)| {
                            remaining_seconds(start.elapsed().as_secs_f64(), first, n, samples)
                        })
                    });
                    ui.label(
                        RichText::new(format!(
                            "Elapsed {} · {}",
                            clock_label(elapsed),
                            eta.map(|n| format!("Estimated time for this step {}", clock_label(n)))
                                .unwrap_or_else(|| if fraction.is_some() {
                                    "Estimating time for this step…".into()
                                } else {
                                    "Waiting for progress…".into()
                                })
                        ))
                        .small()
                        .color(MUTED),
                    );
                    if let Some(fraction) = fraction {
                        ui.add(
                            egui::ProgressBar::new(fraction)
                                .fill(MINT)
                                .desired_width(ui.available_width())
                                .desired_height(12.)
                                .show_percentage()
                                .animate(true),
                        );
                    } else {
                        visual::waiting_bar(ui);
                    }
                }
            });
        let compact = ctx.screen_rect().width() < 1000.;
        egui::SidePanel::left("navigation")
            .show_separator_line(false)
            .exact_width(if compact { 62. } else { 166. })
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(visual::RAIL)
                    .inner_margin(egui::Margin::symmetric(9, 16)),
            )
            .show(ctx, |ui| {
                ui.add_space(6.0);
                for (page, label, icon) in [
                    (Page::Home, "Home", visual::Icon::Home),
                    (Page::Saves, "Save files", visual::Icon::Saves),
                    (Page::Storage, "Storage", visual::Icon::Storage),
                    (Page::Settings, "Settings", visual::Icon::Settings),
                ] {
                    let response = visual::nav(ui, icon, label, self.page == page && !self.build_progress.as_ref().is_some_and(|run| run.expanded));
                    if page == Page::Home {
                        self.interaction_targets[0] = Some(response.rect.center());
                    }
                    self.interaction_targets[match page {
                        Page::Saves => 1,
                        Page::Storage => 2,
                        Page::Settings => 3,
                        _ => 4,
                    }] = Some(response.rect.center());
                    if response.clicked() {
                        self.navigate(page);
                    }
                }
                if let Some(run) = &mut self.build_progress {
                    ui.add_space(10.);
                    let response = visual::nav(ui, visual::Icon::Wind, "Build progress", run.expanded)
                        .on_hover_text("Review build stages, timings and the result. Choosing another page keeps the build running and collapses these details.");
                    self.build_progress_target = Some(response.rect.center());
                    if run.outcome == build_progress::Outcome::Running {
                        visual::activity_shimmer(ui, &response);
                    }
                    if response.clicked() {
                        run.expanded = true;
                    }
                }
            });
        if self.build_progress.as_ref().is_some_and(|run| run.expanded) {
            self.build_details(ctx);
            if self.receiver.is_some()
                || self.launch_receiver.is_some()
                || self.child.is_some()
                || self.release_receiver.is_some()
                || self.launcher_receiver.is_some()
            {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
            return;
        }
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(visual::BG)
                    .inner_margin(egui::Margin::symmetric(if compact { 16 } else { 22 }, 16)),
            )
            .show(ctx, |ui| {
                if self.page == Page::Setup {
                    egui::TopBottomPanel::bottom("setup-actions")
                        .frame(
                            egui::Frame::new()
                                .fill(visual::BG)
                                .inner_margin(egui::Margin::symmetric(0, 12)),
                        )
                        .show_inside(ui, |ui| self.setup_actions(ui));
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    match self.page {
                        Page::Home => self.home(ui),
                        Page::Setup => self.setup(ui),
                        Page::Saves => self.saves(ui),
                        Page::Storage => self.storage(ui),
                        Page::Settings => self.settings_page(ui),
                    }
                });
            });
        self.visited
            .fetch_or(1 << self.page as u8, Ordering::Relaxed);
        if self.receiver.is_some()
            || self.launch_receiver.is_some()
            || self.release_receiver.is_some()
            || self.launcher_receiver.is_some()
            || self.child.is_some()
            || self.smoke
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.show_confirmation(ctx);
    }
}
fn available_package_targets(release: &Release) -> Vec<&'static str> {
    [
        ("windows-x64", "-windows.zip"),
        ("linux-x64", "-x86_64.AppImage"),
        ("linux-arm64", "-aarch64.AppImage"),
        ("macos-arm64", "-macOS.dmg"),
    ]
    .into_iter()
    .filter(|(_, suffix)| release.assets.iter().any(|a| a.name.ends_with(suffix)))
    .map(|(target, _)| target)
    .collect()
}

fn game_release_kind(release: &Release) -> &'static str {
    if release.tag_name == "nightly" {
        "nightly"
    } else if release.prerelease {
        "pre-release"
    } else {
        "release"
    }
}

fn reviewed_game_release(release: &Release) -> bool {
    reviewed_game_release_for(release, "windows-x64")
}

fn release_choice_label(release: &Release) -> String {
    if release.tag_name == "nightly" {
        return game_release_version(release)
            .map(|v| format!("v{v}"))
            .unwrap_or_else(|| "Nightly (snapshot unavailable)".into());
    }
    format!(
        "{} · {}",
        game_release_version(release)
            .map(|v| format!("v{v}"))
            .unwrap_or_else(|| release.tag_name.clone()),
        if release.tag_name == "nightly" {
            "Nightly (Pre-release)"
        } else if release.prerelease {
            "Pre-release"
        } else {
            "Release"
        }
    )
}

fn content_summary(selection: &Value, role: &str) -> String {
    let roles: &[&str] = if role == "dlc" {
        &["dlc1", "dlc2"]
    } else {
        &[role]
    };
    roles
        .iter()
        .map(|key| {
            let metadata = &selection["content"][*key];
            let title = metadata["title_id"].as_str().unwrap_or("Unknown title");
            let revision = metadata["revision"]
                .as_u64()
                .map(|v| format!("Title revision {v}"))
                .unwrap_or_else(|| "Version unavailable".into());
            match metadata["version"].as_str() {
                Some(version) => format!("{version} · {title} · {revision}"),
                None => format!("{title} · {revision}"),
            }
        })
        .collect::<Vec<_>>()
        .join("  /  ")
}

#[cfg(test)]
mod progress_tests {
    use super::remaining_seconds;
    #[test]
    fn collapsed_content_summaries_use_verified_metadata_for_both_dlc() {
        let selection = serde_json::json!({"content": {
            "update": {"title_id": "01007EF00011E800", "revision": 65536, "version": "1.9.0"},
            "dlc1": {"title_id": "01007EF00011F001", "revision": 0},
            "dlc2": {"title_id": "01007EF00011F002", "revision": 65536}
        }});
        assert_eq!(
            super::content_summary(&selection, "update"),
            "1.9.0 · 01007EF00011E800 · Title revision 65536"
        );
        let summary = super::content_summary(&selection, "dlc");
        assert!(summary.contains("01007EF00011F001 · Title revision 0"));
        assert!(summary.contains("01007EF00011F002 · Title revision 65536"));
    }
    #[test]
    fn eta_requires_observed_progress_and_respects_partial_starts() {
        assert_eq!(remaining_seconds(10., 0., 0.5, 5), Some(10));
        assert_eq!(remaining_seconds(10., 0.4, 0.6, 5), Some(20));
        assert_eq!(remaining_seconds(1., 0., 0.5, 5), None);
        assert_eq!(remaining_seconds(10., 0., 0.5, 1), None);
        assert_eq!(remaining_seconds(10., 0.5, 0.5, 5), None);
        assert_eq!(remaining_seconds(10., 0.5, 0.2, 5), None);
        assert_eq!(remaining_seconds(10., 0., 1., 5), None);
    }
}

#[cfg(test)]
mod update_tests {
    use super::*;

    #[test]
    fn build_update_pins_the_chosen_version_and_waits_for_confirmation() {
        let data = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = Launcher::new(
            &context,
            data.path().to_path_buf(),
            false,
            Arc::new(AtomicU8::new(0)),
        );
        app.releases = Some(
            ["v0.6.0-alpha.6", "v0.7.0-beta.1", "v0.8.0-beta.1"]
                .into_iter()
                .map(|tag| Release {
                    tag_name: tag.into(),
                    prerelease: true,
                    draft: false,
                    html_url: String::new(),
                    assets: vec![],
                })
                .collect(),
        );
        app.game_update_target = Some("v0.7.0-beta.1".into());
        let from = "0.6.0-alpha.6-abcdef012345";
        app.update_build(from.into());
        assert!(app.receiver.is_none() && app.update_from.is_none());
        assert!(!data.path().join("jobs").exists());
        let confirmation = app.confirmation.take().unwrap();
        assert!(confirmation.message.contains("v0.7.0-beta.1"));
        app.game_update_target = Some("v0.8.0-beta.1".into());
        assert!(app.newer_release_for(from).is_none()); // No compatibility bypass.
        let ConfirmAction::UpdateBuild(source, target) = confirmation.action else {
            panic!("Expected app-native update confirmation")
        };
        assert_eq!(target, "v0.7.0-beta.1"); // Later selector changes cannot retarget consent.
        app.begin_build_update(source, target);
        assert_eq!(
            app.settings.release_version.as_deref(),
            Some("v0.7.0-beta.1")
        );
        assert!(app.page == Page::Setup && app.receiver.is_none()); // Missing inputs need review.
        let release = &app.releases.as_ref().unwrap()[1];
        assert_eq!(release_choice_label(release), "v0.7.0-beta.1 · Pre-release");
    }

    #[test]
    fn home_cards_match_and_stay_bounded_when_update_text_wraps() {
        let data = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = Launcher::new(
            &context,
            data.path().to_path_buf(),
            false,
            Arc::new(AtomicU8::new(0)),
        );
        app.launcher_error = Some(
            "Companion releases are unavailable; check your connection and try again later."
                .repeat(2),
        );
        let mut settled = 0.;
        for frame in 0..12 {
            let _ = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(920., 1100.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.home(ui));
                },
            );
            if frame == 4 {
                settled = app.home_card_height;
            }
        }
        let a = app.home_card_rects[0].unwrap();
        let b = app.home_card_rects[1].unwrap();
        assert!(
            (a.height() - b.height()).abs() <= 1.,
            "card heights: {} and {}",
            a.height(),
            b.height()
        );
        assert!((a.width() - b.width()).abs() <= 1.);
        assert!(
            (app.home_card_height - settled).abs() <= 0.5,
            "card sizing grew between frames"
        );
    }

    #[test]
    fn startup_companion_check_runs_while_the_library_is_busy() {
        let data = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = Launcher::new(
            &context,
            data.path().to_path_buf(),
            false,
            Arc::new(AtomicU8::new(0)),
        );
        // Invalid HTTPS configuration fails locally, so this exercises the real
        // scheduling and result handling without contacting a network service.
        app.settings.update_feed = Some("http://example.invalid/feed".into());
        let (_busy, rx) = mpsc::channel();
        app.receiver = Some(rx);
        let (_game, rx) = mpsc::channel();
        app.release_receiver = Some(rx);
        app.check_startup_updates();
        assert!(app.launcher_receiver.is_some());
        let deadline = Instant::now() + Duration::from_secs(2);
        while !app.launcher_checked && Instant::now() < deadline {
            app.poll();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(app.launcher_checked);
        assert!(app.launcher_error.is_some());
        assert!(app.receiver.is_some());
        assert!(app.release_receiver.is_some());
    }

    #[test]
    fn companion_header_reports_checks_and_waits_for_restart_confirmation() {
        let data = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = Launcher::new(
            &context,
            data.path().to_path_buf(),
            false,
            Arc::new(AtomicU8::new(0)),
        );
        assert_eq!(app.companion_update_status(), "Updates not checked");
        for _ in 0..3 {
            let _ = context.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1120., 800.),
                    )),
                    ..Default::default()
                },
                |ctx| {
                    egui::TopBottomPanel::top("test-header").show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Savage Wind Companion");
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| app.companion_updates(ui),
                            );
                        });
                    });
                },
            );
        }
        assert!(
            app.companion_update_target.unwrap().x > 800.,
            "Companion action must remain beside the right-hand version"
        );
        app.launcher_checked = true;
        assert_eq!(app.companion_update_status(), "Up to date");
        app.launcher_error = Some("offline".into());
        assert_eq!(app.companion_update_status(), "Update check failed · retry");
        app.launcher_error = None;
        let (tx, rx) = mpsc::channel();
        app.launcher_receiver = Some(rx);
        app.launcher_request = Some((
            app.settings.launcher_channel,
            app.settings.update_feed.clone(),
        ));
        assert_eq!(app.companion_update_status(), "Checking for updates…");
        // A repeated check must not discard a pending result or start a second request.
        app.check_launcher_updates();
        tx.send(Ok(None)).unwrap();
        app.poll();
        assert_eq!(app.companion_update_status(), "Up to date");
        let (tx, rx) = mpsc::channel();
        app.receiver = Some(rx);
        app.launcher_downloading = true;
        assert_eq!(app.companion_update_status(), "Downloading update…");
        tx.send(Ok(Done::LauncherStaged(
            data.path().join("synthetic-stage"),
            updater::Package {
                schema: 1,
                version: "1.0.0".into(),
                target: "windows-x64".into(),
                files: Default::default(),
            },
        )))
        .unwrap();
        app.poll();
        assert!(!app.launcher_downloading);
        assert_eq!(app.companion_update_status(), "1.0.0 ready to install");
        assert!(matches!(
            app.confirmation.as_ref().unwrap().action,
            ConfirmAction::LauncherUpdate(..)
        ));
        // Cancelling leaves the staged update available without applying it.
        app.confirmation = None;
        app.confirm_companion_update();
        assert!(app.confirmation.is_some());
        assert!(!data.path().join("update-result.json").exists());
    }

    #[test]
    fn startup_checks_can_be_disabled_and_notifications_never_install() {
        let data = tempfile::tempdir().unwrap();
        let context = egui::Context::default();
        let mut app = Launcher::new(
            &context,
            data.path().to_path_buf(),
            false,
            Arc::new(AtomicU8::new(0)),
        );
        app.settings.check_updates_on_start = false;
        app.settings.automatic_updates = true; // Older preferences cannot start a build.
        app.check_startup_updates();
        assert!(app.release_receiver.is_none() && app.launcher_receiver.is_none());
        app.launcher_update = Some(updater::Update {
            version: "1.0.0".into(),
            target: "windows-x64".into(),
            url: "https://example.invalid/companion.zip".into(),
            sha256: "ab".repeat(32),
        });
        app.releases = Some(vec![Release {
            tag_name: "v0.7.0-beta.1".into(),
            prerelease: true,
            draft: false,
            html_url: "https://example.invalid/game-release".into(),
            assets: vec![],
        }]);
        app.builds = vec![Build {
            version: "0.6.0-alpha.6-abcdef012345".into(),
            current: true,
            bytes: 0,
            root: data.path().join("synthetic-version"),
            channel: Some("preview".into()),
        }];
        let output = context.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.companion_updates(ui);
                app.updates_card(ui);
            });
        });
        let labels: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::epaint::Shape::Text(text) => Some(text.galley.job.text.clone()),
                _ => None,
            })
            .collect();
        assert!(labels.iter().any(|s| s.contains("1.0.0 update available")));
        assert!(labels.iter().any(|s| s == "Update now"));
        assert!(
            !labels
                .iter()
                .any(|s| s.contains("Game update available for"))
        );
        assert!(app.receiver.is_none() && app.launcher_staged.is_none());
        assert!(!data.path().join("jobs").exists());
    }
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let data = args
        .windows(2)
        .find(|s| s[0] == "--data-dir")
        .map(|s| PathBuf::from(&s[1]))
        .or_else(|| data_root().ok())
        .expect("Application data folder unavailable; specify --data-dir");
    if let Some(command) = args.windows(2).find(|s| s[0] == "--worker-command") {
        let config = args
            .windows(2)
            .find(|s| s[0] == "--job")
            .expect("--job is required");
        let job: Value =
            read_json(std::path::Path::new(&config[1])).expect("Job could not be read");
        let (tx, rx) = mpsc::channel();
        let output = std::thread::spawn(move || {
            for event in rx {
                println!("{event}");
            }
        });
        let result = engine::run(
            &data,
            &command[1],
            job,
            tx,
            Arc::new(AtomicBool::new(false)),
        );
        let _ = output.join();
        if let Err(error) = result {
            eprintln!("{error:#}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if let Some(destination) = args.windows(2).find(|s| s[0] == "--install-to") {
        let result = (|| -> anyhow::Result<PathBuf> {
            let current = std::env::current_exe()?;
            let executable = install::copy_release(
                current.parent().unwrap(),
                std::path::Path::new(&destination[1]),
                &Settings::load(&data)?,
            )?;
            let shortcut = install::shortcut(&executable).is_ok();
            println!("{}", json!({"installed":true,"shortcut":shortcut}));
            Ok(executable)
        })();
        if let Err(error) = result {
            eprintln!("Install failed: {error:#}");
            std::process::exit(1);
        }
        return Ok(());
    }
    let smoke = args.iter().any(|s| s == "--smoke-test");
    let preview_page =
        args.windows(2)
            .find(|s| s[0] == "--preview-page")
            .map(|s| match s[1].as_str() {
                "setup" => Page::Setup,
                "builds" => Page::Home,
                "saves" => Page::Saves,
                "storage" | "cleanup" => Page::Storage,
                "settings" => Page::Settings,
                _ => Page::Home,
            });
    let cleanup_preview = args
        .windows(2)
        .any(|pair| pair[0] == "--preview-page" && pair[1] == "cleanup");
    let capture = args
        .windows(2)
        .find(|s| s[0] == "--capture")
        .map(|s| PathBuf::from(&s[1]));
    let interaction_test = args.iter().any(|s| s == "--interaction-test");
    let workflow_test = args
        .windows(2)
        .find(|s| s[0] == "--workflow-test")
        .map(|s| s[1].clone())
        .unwrap_or_default();
    let window_size = args
        .windows(2)
        .find(|s| s[0] == "--window-size")
        .and_then(|s| s[1].split_once('x'))
        .and_then(|(w, h)| {
            Some([
                w.parse::<f32>().ok()?.clamp(760., 3840.),
                h.parse::<f32>().ok()?.clamp(600., 2160.),
            ])
        })
        .unwrap_or([1120., 760.]);
    let args_update_check = args.iter().any(|s| s == "--update-check-test");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(app_icon::window_icon())
            .with_inner_size(window_size)
            .with_min_inner_size([760.0, 600.0]),
        ..Default::default()
    };
    let visited = Arc::new(AtomicU8::new(0));
    let completed = visited.clone();
    let result = eframe::run_native(
        "Savage Wind Companion",
        options,
        Box::new(move |cc| {
            let mut app = Launcher::new(&cc.egui_ctx, data, smoke, visited);
            app.cleanup_focus = cleanup_preview;
            app.capture = capture;
            app.interaction_test = interaction_test;
            app.workflow_test = workflow_test;
            if app.workflow_test.starts_with("build-") {
                // Explicit UI-test mode: synthetic metadata only; never starts setup.
                app.checked_at_start = true;
                app.storage_scanned = true;
                app.settings.automatic_updates = false;
                app.settings.game_channel = Channel::Preview;
                app.releases = Some(vec![Release {
                    tag_name: "v0.7.0-beta.1".into(),
                    prerelease: true,
                    draft: false,
                    html_url: String::new(),
                    assets: vec![],
                }]);
                app.builds = ["0.7.0-beta.1-0123456789ab", "0.6.0-alpha.6-abcdef012345"]
                    .iter()
                    .enumerate()
                    .map(|(i, version)| Build {
                        version: (*version).into(),
                        current: i == 0,
                        bytes: 16 * 1024 * 1024 * 1024,
                        root: app.data.join("synthetic-library/versions").join(version),
                        channel: Some("preview".into()),
                    })
                    .collect();
                app.settings.selected = Some(app.builds[0].version.clone());
                app.previous_build = Some(app.builds[1].version.clone());
                if app.workflow_test == "build-nightly" {
                    let policy: Value =
                        serde_json::from_str(include_str!("../../recipes/game-releases.json"))
                            .unwrap();
                    app.releases.as_mut().unwrap().push(Release {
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
                    });
                }
                if ![
                    "build-home",
                    "build-select",
                    "build-update",
                    "build-nightly",
                ]
                .contains(&app.workflow_test.as_str())
                {
                    let mut run = build_progress::BuildProgress::new(None);
                    run.event(&json!({"event":"step","step":"prepare","state":"started"}));
                    run.event(&json!({"event":"progress","step":"prepare","fraction":0.43,"message":"Compiling game code…"}));
                    app.build_progress = Some(run);
                }
            }
            if app.workflow_test.starts_with("companion-") {
                // Explicit synthetic GUI workflow; never download or apply a package.
                app.checked_at_start = true;
                if app.workflow_test == "companion-check" {
                    app.settings.update_feed = Some("http://example.invalid/feed".into());
                } else if app.workflow_test == "companion-ready" {
                    app.launcher_staged = Some((
                        app.data.join("synthetic-stage"),
                        updater::Package {
                            schema: 1,
                            version: "1.0.0".into(),
                            target: "windows-x64".into(),
                            files: Default::default(),
                        },
                    ));
                } else {
                    app.launcher_update = Some(updater::Update {
                        version: "1.0.0".into(),
                        target: "windows-x64".into(),
                        url: "https://example.invalid/companion.zip".into(),
                        sha256: "ab".repeat(32),
                    });
                }
            }
            if app.workflow_test.starts_with("save-confirm") {
                if let Ok(report) = read_json::<Value>(&app.data.join("save-confirm-fixture.json"))
                {
                    app.save_stage = report["stage"].as_str().map(PathBuf::from);
                    app.save_report = Some(report);
                    app.save_bundle_library = app.settings.library.clone();
                }
            }
            app.update_check_test = args_update_check;
            if let Some(page) = preview_page {
                app.page = page;
                app.checked_at_start = app.workflow_test != "channel";
            }
            Ok(Box::new(app))
        }),
    );
    if result.is_ok() {
        if let Some(report) = args.windows(2).find(|s| s[0] == "--smoke-report") {
            let _ = atomic_json(
                std::path::Path::new(&report[1]),
                &serde_json::json!({"completed":completed.load(Ordering::Relaxed)==31,"pages":completed.load(Ordering::Relaxed).count_ones(),"visited":completed.load(Ordering::Relaxed)}),
            );
        }
    }
    result
}
