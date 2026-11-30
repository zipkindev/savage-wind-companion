//! Presentation state for a setup run. Percentages belong to individual operations,
//! never to the entire build (whose stages have very different durations).
use serde_json::Value;
use std::time::{Duration, Instant};

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct History {
    #[serde(default)]
    pub stages: Vec<f64>,
    pub total_seconds: f64,
}

pub const STAGES: &[(&str, &str)] = &[
    (
        "Prepare tools",
        "Download and verify managed build dependencies",
    ),
    (
        "Check inputs",
        "Validate keys, game content, paths and free space",
    ),
    (
        "Get release",
        "Download and authenticate the selected game release",
    ),
    (
        "Copy content",
        "Prepare verified copies of the base game, update and DLC",
    ),
    (
        "Extract files",
        "Extract executable, game assets and both DLC packs",
    ),
    (
        "Verify files",
        "Check completeness and fingerprint prepared content",
    ),
    (
        "Build game",
        "Verify the compiler, generate code, compile and link",
    ),
    (
        "Install build",
        "Copy and verify the new version before activation",
    ),
    (
        "Finish setup",
        "Retain shader caches and write build records",
    ),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Running,
    Complete,
    Cancelled,
    Failed,
}

#[derive(Default)]
pub struct Stage {
    pub started: Option<Instant>,
    pub elapsed: Duration,
    pub complete: bool,
    pub details: Vec<String>,
}

pub struct BuildProgress {
    pub expanded: bool,
    pub target: Option<String>,
    pub outcome: Outcome,
    pub message: String,
    pub stages: Vec<Stage>,
    pub current: usize,
    pub fraction: Option<f32>,
    pub timing: Option<(Instant, f32, u32)>,
    pub started: Instant,
    pub finished: Option<Instant>,
    pub history: Option<History>,
}

impl BuildProgress {
    pub fn new(target: Option<String>) -> Self {
        let mut stages: Vec<Stage> = STAGES.iter().map(|_| Stage::default()).collect();
        stages[0].started = Some(Instant::now());
        Self {
            expanded: true,
            target,
            outcome: Outcome::Running,
            message: "Preparing managed tools…".into(),
            stages,
            current: 0,
            fraction: None,
            timing: None,
            started: Instant::now(),
            finished: None,
            history: None,
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.finished
            .unwrap_or_else(Instant::now)
            .duration_since(self.started)
    }

    pub fn load_history(&mut self, data: &std::path::Path, library: Option<&std::path::Path>) {
        let load = |path: &std::path::Path| -> Option<History> {
            let history: History = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
            (history.total_seconds.is_finite()
                && history.total_seconds > 0.
                && history.stages.iter().all(|n| n.is_finite() && *n >= 0.))
            .then_some(history)
        };
        self.history = load(&data.join("build-timings.json")).or_else(|| {
            library.and_then(|root| {
                // Worker manifests store detailed stage records as an object,
                // rather than GUI-stage durations. Only their total is comparable.
                let value: Value =
                    serde_json::from_slice(&std::fs::read(root.join("last-setup.json")).ok()?)
                        .ok()?;
                let total_seconds = value["total_seconds"].as_f64()?;
                (total_seconds.is_finite() && total_seconds > 0.).then_some(History {
                    stages: vec![],
                    total_seconds,
                })
            })
        });
    }

    pub fn history_record(&self) -> History {
        History {
            total_seconds: self.elapsed().as_secs_f64(),
            stages: self
                .stages
                .iter()
                .map(|s| s.elapsed.as_secs_f64())
                .collect(),
        }
    }

    /// Historical estimates are explicitly approximate; never count down to a
    /// false zero when the current operation exceeds the previous duration.
    pub fn historical_remaining(&self) -> Option<(u64, bool)> {
        let history = self.history.as_ref()?;
        if history.stages.len() != self.stages.len() {
            let remaining = history.total_seconds - self.elapsed().as_secs_f64();
            return Some((remaining.max(0.).ceil() as u64, remaining <= 0.));
        }
        let stage = &self.stages[self.current];
        let elapsed = stage.elapsed + stage.started.map(|s| s.elapsed()).unwrap_or_default();
        let current = history.stages[self.current] - elapsed.as_secs_f64();
        let remaining = self
            .stages
            .iter()
            .enumerate()
            .filter(|(i, s)| !s.complete && *i != self.current)
            .map(|(i, _)| history.stages[i])
            .sum::<f64>()
            + current.max(0.);
        Some((remaining.ceil() as u64, current <= 0.))
    }

    pub fn event(&mut self, event: &Value) {
        if self.outcome != Outcome::Running {
            return;
        }
        let kind = event["event"].as_str().unwrap_or_default();
        let step = event["step"].as_str().unwrap_or_default();
        let next = match step {
            "managed-tools" => Some(0),
            "preflight" => Some(1),
            "download" | "release-authentication" => Some(2),
            "copy-base" | "copy-update" | "copy-dlc1" | "copy-dlc2" | "copy-nca" => Some(3),
            "extract-exefs" | "extract-romfs" | "extract-aoc1" | "extract-aoc2" => Some(4),
            "validate-prepared" | "fingerprint-prepared" => Some(5),
            "verify-compiler" | "prepare" | "stage-local-game" => Some(6),
            "deploy" | "copy" => Some(7),
            "seed-shader-cache" => Some(8),
            _ if kind == "key-validation" || kind == "selection" => Some(1),
            _ if kind == "end" && event["ok"] == true => Some(8),
            _ => None,
        };
        if let Some(next) = next {
            if next != self.current {
                let now = Instant::now();
                let old = &mut self.stages[self.current];
                if let Some(started) = old.started.take() {
                    old.elapsed += now.duration_since(started);
                }
                old.complete = next > self.current;
                if next < self.current {
                    for stage in &mut self.stages[next..] {
                        stage.complete = false;
                    }
                }
                // A compiler fallback can restart the workflow. Reopen the stages
                // it visits rather than leaving stale checkmarks or percentages.
                self.current = next;
                self.stages[next].complete = false;
                self.stages[next].started = Some(now);
                self.fraction = None;
                self.timing = None;
            }
        }
        if !["step", "progress", "key-validation", "error", "end"].contains(&kind) {
            return;
        }
        let message = event["message"]
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| {
                if kind == "end" {
                    return "Finalizing verified build…".into();
                }
                format!(
                    "{} · {}",
                    step.replace('-', " "),
                    match event["state"].as_str() {
                        Some("skipped") => "Reused verified output / not needed",
                        Some("done") => "Complete",
                        Some("checking") => "Checking retained output",
                        _ => "In progress",
                    }
                )
            });
        self.message = message.clone();
        let details = &mut self.stages[self.current].details;
        // Keep lifecycle milestones visible even when a copy emits thousands of
        // filenames. The latest live progress message is displayed separately.
        if (kind != "progress" || matches!(step, "managed-tools" | "download" | "prepare"))
            && details.last() != Some(&message)
        {
            details.push(message);
            if details.len() > 80 {
                details.remove(0);
            }
        }
        let fraction = event["fraction"]
            .as_f64()
            .filter(|n| n.is_finite())
            .map(|n| n.clamp(0., 1.) as f32);
        if kind == "step"
            || fraction.is_none()
            || fraction.is_some_and(|n| self.fraction.is_some_and(|old| n < old))
        {
            self.timing = None;
        }
        if let Some(n) = fraction {
            self.timing.get_or_insert((Instant::now(), n, 0)).2 += 1;
        }
        self.fraction = fraction;
    }

    pub fn finish(&mut self, outcome: Outcome, message: String) {
        let now = Instant::now();
        let stage = &mut self.stages[self.current];
        if let Some(started) = stage.started.take() {
            stage.elapsed += now.duration_since(started);
        }
        if outcome == Outcome::Complete {
            for stage in &mut self.stages {
                stage.complete = true;
            }
        }
        self.outcome = outcome;
        self.message = message;
        self.finished = Some(now);
        self.fraction = None;
        self.timing = None;
    }
}

/// A setup may run beside a different installed version, with one game process.
pub fn can_launch(busy: bool, setup: Option<&BuildProgress>, running: bool, version: &str) -> bool {
    !running
        && (!busy
            || setup.is_some_and(|run| {
                run.outcome == Outcome::Running && run.target.as_deref() != Some(version)
            }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn nested_progress_and_cached_steps_keep_stage_and_reset_operation_percentage() {
        let mut run = BuildProgress::new(None);
        run.event(&json!({"event":"step","step":"copy-base","state":"started"}));
        run.event(&json!({"event":"progress","step":"copy-nca","fraction":0.7}));
        assert_eq!(run.current, 3);
        assert_eq!(run.fraction, Some(0.7));
        run.event(&json!({"event":"step","step":"copy-base","state":"done"}));
        assert!(!run.stages[3].complete);
        assert_eq!(run.fraction, None);
        run.event(&json!({"event":"step","step":"copy-update","state":"skipped"}));
        assert!(run.stages[3].details.last().unwrap().contains("Reused"));
        run.event(&json!({"event":"step","step":"extract-exefs","state":"checking"}));
        assert!(run.stages[3].complete);
        assert_eq!(run.current, 4);
    }

    #[test]
    fn fallback_reopens_stages_and_failure_does_not_complete_pending_work() {
        let mut run = BuildProgress::new(Some("old".into()));
        run.event(&json!({"event":"step","step":"prepare","state":"started"}));
        run.event(
            &json!({"event":"progress","step":"managed-tools","message":"Compiler fallback"}),
        );
        assert_eq!(run.current, 0);
        assert!(!run.stages[0].complete);
        run.finish(Outcome::Failed, "Synthetic failure".into());
        assert!(!run.stages[8].complete);
        assert!(run.finished.is_some());
        run.event(&json!({"event":"step","step":"deploy","state":"started"}));
        assert_eq!(run.current, 0);
    }

    #[test]
    fn launches_only_allow_other_versions_during_setup() {
        let mut run = BuildProgress::new(Some("updating".into()));
        assert!(!can_launch(true, Some(&run), false, "updating"));
        assert!(can_launch(true, Some(&run), false, "retained"));
        assert!(!can_launch(true, Some(&run), true, "retained"));
        assert!(!can_launch(true, None, false, "retained"));
        run.finish(Outcome::Cancelled, "Cancelled".into());
        assert!(!can_launch(true, Some(&run), false, "retained"));
        assert!(can_launch(false, Some(&run), false, "updating"));
    }

    #[test]
    fn historical_estimate_excludes_completed_stages_and_flags_overruns() {
        let mut run = BuildProgress::new(None);
        run.history = Some(History {
            stages: vec![10.; STAGES.len()],
            total_seconds: 90.,
        });
        run.stages[0].started = None;
        assert_eq!(run.historical_remaining(), Some((90, false)));
        run.stages[0].complete = true;
        run.current = 1;
        run.stages[1].elapsed = Duration::from_secs(4);
        assert_eq!(run.historical_remaining(), Some((76, false)));
        run.stages[1].elapsed = Duration::from_secs(30);
        assert_eq!(run.historical_remaining(), Some((70, true)));
        run.history.as_mut().unwrap().stages.clear();
        run.started = Instant::now() - Duration::from_secs(100);
        assert_eq!(run.historical_remaining(), Some((0, true)));
    }

    #[test]
    fn imports_existing_worker_total_and_prefers_new_stage_measurements() {
        let data = tempfile::tempdir().unwrap();
        let library = tempfile::tempdir().unwrap();
        std::fs::write(
            library.path().join("last-setup.json"),
            r#"{"total_seconds":120,"stages":{"prepare":{"seconds":80}}}"#,
        )
        .unwrap();
        let mut run = BuildProgress::new(None);
        run.load_history(data.path(), Some(library.path()));
        assert_eq!(run.history.as_ref().unwrap().total_seconds, 120.);
        assert!(run.history.as_ref().unwrap().stages.is_empty());
        std::fs::write(
            data.path().join("build-timings.json"),
            serde_json::to_vec(&History {
                stages: vec![10.; STAGES.len()],
                total_seconds: 90.,
            })
            .unwrap(),
        )
        .unwrap();
        run.load_history(data.path(), Some(library.path()));
        assert_eq!(run.history.as_ref().unwrap().stages.len(), STAGES.len());
        assert_eq!(run.history.as_ref().unwrap().total_seconds, 90.);
    }

    #[test]
    fn success_requires_verified_completion_and_retains_copy_milestones() {
        let mut run = BuildProgress::new(None);
        for step in [
            "managed-tools",
            "preflight",
            "release-authentication",
            "copy-base",
        ] {
            run.event(&json!({"event":"step","step":step,"state":"started"}));
        }
        for index in 0..200 {
            run.event(&json!({"event":"progress","step":"copy-nca","fraction":0.5,"message":format!("file{index}")}));
        }
        assert!(run.stages[3].details[0].contains("copy base"));
        for step in [
            "extract-exefs",
            "fingerprint-prepared",
            "prepare",
            "deploy",
            "seed-shader-cache",
        ] {
            run.event(&json!({"event":"step","step":step,"state":"skipped"}));
        }
        run.event(&json!({"event":"end","ok":true}));
        assert_eq!(run.outcome, Outcome::Running);
        assert!(!run.stages[8].complete);
        run.finish(Outcome::Complete, "Verified".into());
        assert!(run.stages.iter().all(|s| s.complete));
        assert_eq!(run.history_record().stages.len(), STAGES.len());
    }
}
