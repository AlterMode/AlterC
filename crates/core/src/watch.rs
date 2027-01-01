// SPDX-License-Identifier: AGPL-3.0-or-later
//! Event-driven watchers used by idle task sessions. The engine is pure:
//! time comes from the caller, each poll performs at most one cheap probe, and
//! waiting never invokes a model or records microphone audio.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct WatchRect {
    /// Normalized window-relative coordinates (0..1).
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl WatchRect {
    pub fn is_valid(&self) -> bool {
        [self.x, self.y, self.w, self.h]
            .iter()
            .all(|value| value.is_finite() && *value >= 0.0 && *value <= 1.0)
            && self.w > 0.0
            && self.h > 0.0
            && self.x + self.w <= 1.0001
            && self.y + self.h <= 1.0001
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WatchCondition {
    WindowTitleMatches {
        app: String,
        pattern: String,
    },
    AxElement {
        app: String,
        role: Option<String>,
        label_contains: Option<String>,
        state: Option<String>,
    },
    AppFrontmost {
        app: String,
    },
    RegionStable {
        app: String,
        region: WatchRect,
        stable_ms: u64,
        threshold: f32,
    },
    RegionChanged {
        app: String,
        region: WatchRect,
        threshold: f32,
    },
    Timer {
        ms: u64,
    },
    Hotkey {
        combo: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WatchSpec {
    pub condition: WatchCondition,
    pub timeout_ms: u64,
    pub poll_ms: u64,
}

impl WatchSpec {
    pub fn validate(&self) -> Result<(), String> {
        if self.timeout_ms == 0 || self.timeout_ms > 24 * 60 * 60 * 1000 {
            return Err("watch timeout_ms must be between 1 and 86400000".to_owned());
        }
        if self.poll_ms < 20 || self.poll_ms > 10_000 {
            return Err("watch poll_ms must be between 20 and 10000".to_owned());
        }
        match &self.condition {
            WatchCondition::WindowTitleMatches { app, pattern } => {
                if app.trim().is_empty() {
                    return Err("window title watch requires an app".to_owned());
                }
                alterc_core_pattern(pattern)?;
            }
            WatchCondition::AxElement { app, .. } => {
                if app.trim().is_empty() {
                    return Err("AX element watch requires an app".to_owned());
                }
            }
            WatchCondition::AppFrontmost { app } => {
                if app.trim().is_empty() {
                    return Err("frontmost watch requires an app".to_owned());
                }
            }
            WatchCondition::RegionStable {
                app,
                region,
                stable_ms,
                threshold,
            } => {
                if app.trim().is_empty() || !region.is_valid() {
                    return Err(
                        "region watch requires an app and a valid normalized rect".to_owned()
                    );
                }
                if *stable_ms == 0 || !threshold.is_finite() || !(0.0..=1.0).contains(threshold) {
                    return Err("region stable watch has invalid stable_ms/threshold".to_owned());
                }
            }
            WatchCondition::RegionChanged {
                app,
                region,
                threshold,
            } => {
                if app.trim().is_empty() || !region.is_valid() {
                    return Err(
                        "region watch requires an app and a valid normalized rect".to_owned()
                    );
                }
                if !threshold.is_finite() || !(0.0..1.0).contains(threshold) {
                    return Err("region changed threshold must be within 0..1".to_owned());
                }
            }
            WatchCondition::Timer { ms } => {
                if *ms == 0 || *ms > 24 * 60 * 60 * 1000 {
                    return Err("timer watch ms must be between 1 and 86400000".to_owned());
                }
            }
            WatchCondition::Hotkey { combo } => {
                if combo.trim().is_empty() {
                    return Err("hotkey watch requires a combo".to_owned());
                }
            }
        }
        Ok(())
    }
}

fn alterc_core_pattern(pattern: &str) -> Result<(), String> {
    crate::pattern::regex_lite_matches(pattern, "").map(|_| ())
}

/// Cheap probe interface implemented by the app over `DesktopBackend`/AX.
/// `None` means the probe could not read that property this tick.
pub trait WatchProbe {
    fn window_title(&mut self, app: &str) -> Option<String>;
    fn ax_element(
        &mut self,
        app: &str,
        role: Option<&str>,
        label_contains: Option<&str>,
        state: Option<&str>,
    ) -> Option<bool>;
    fn frontmost_app(&mut self) -> Option<String>;
    /// Returns `(signature, difference_from_baseline)`. The first call passes
    /// `baseline=None`; later calls compare pixels in the normalized region.
    /// Returns `None` when Screen Recording is unavailable.
    fn region_signature(
        &mut self,
        app: &str,
        region: &WatchRect,
        baseline: Option<u64>,
    ) -> Option<(u64, f32)>;
    fn hotkey_pressed(&mut self, combo: &str) -> bool {
        let _ = combo;
        false
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchEvent {
    Pending,
    Triggered { detail: String, elapsed_ms: u64 },
    Timeout { elapsed_ms: u64 },
    Cancelled { elapsed_ms: u64 },
}

/// Pure polling engine. Call [`WatchEngine::tick`] at the caller's cadence
/// with a monotonic virtual clock (milliseconds since start).
pub struct WatchEngine {
    spec: WatchSpec,
    baselines: std::collections::HashMap<String, u64>,
    stable_since_ms: Option<u64>,
    last_signature: Option<u64>,
}

impl WatchEngine {
    pub fn new(spec: WatchSpec) -> Result<Self, String> {
        spec.validate()?;
        Ok(Self {
            spec,
            baselines: std::collections::HashMap::new(),
            stable_since_ms: None,
            last_signature: None,
        })
    }

    pub fn spec(&self) -> &WatchSpec {
        &self.spec
    }

    /// One cheap poll. `now_ms` is elapsed time since the watch started.
    pub fn tick(&mut self, probe: &mut dyn WatchProbe, now_ms: u64, cancelled: bool) -> WatchEvent {
        if cancelled {
            return WatchEvent::Cancelled { elapsed_ms: now_ms };
        }
        if now_ms >= self.spec.timeout_ms {
            return WatchEvent::Timeout { elapsed_ms: now_ms };
        }
        let triggered = match &self.spec.condition {
            WatchCondition::WindowTitleMatches { app, pattern } => probe
                .window_title(app)
                .map(|title| crate::pattern::regex_lite_matches_lenient(pattern, &title))
                .unwrap_or(false),
            WatchCondition::AxElement {
                app,
                role,
                label_contains,
                state,
            } => probe
                .ax_element(
                    app,
                    role.as_deref(),
                    label_contains.as_deref(),
                    state.as_deref(),
                )
                .unwrap_or(false),
            WatchCondition::AppFrontmost { app } => probe
                .frontmost_app()
                .map(|front| front.eq_ignore_ascii_case(app.trim()))
                .unwrap_or(false),
            WatchCondition::RegionStable {
                app,
                region,
                stable_ms,
                threshold,
            } => {
                let baseline = self.baselines.get(app).copied();
                match probe.region_signature(app, region, baseline) {
                    Some((signature, diff)) => {
                        self.baselines.entry(app.clone()).or_insert(signature);
                        self.last_signature = Some(signature);
                        if diff <= *threshold {
                            let since = *self.stable_since_ms.get_or_insert(now_ms);
                            now_ms.saturating_sub(since) >= *stable_ms
                        } else {
                            self.stable_since_ms = None;
                            false
                        }
                    }
                    None => {
                        self.stable_since_ms = None;
                        false
                    }
                }
            }
            WatchCondition::RegionChanged {
                app,
                region,
                threshold,
            } => {
                let baseline = self.baselines.get(app).copied();
                match probe.region_signature(app, region, baseline) {
                    Some((signature, diff)) => {
                        if self.baselines.insert(app.clone(), signature).is_none() {
                            false
                        } else {
                            diff >= *threshold
                        }
                    }
                    None => false,
                }
            }
            WatchCondition::Timer { ms } => now_ms >= *ms,
            WatchCondition::Hotkey { combo } => probe.hotkey_pressed(combo),
        };
        if triggered {
            WatchEvent::Triggered {
                detail: trigger_detail(&self.spec.condition, self.last_signature),
                elapsed_ms: now_ms,
            }
        } else {
            WatchEvent::Pending
        }
    }
}

fn trigger_detail(condition: &WatchCondition, signature: Option<u64>) -> String {
    match condition {
        WatchCondition::WindowTitleMatches { app, pattern } => {
            format!("window title matched `{pattern}` in {app}")
        }
        WatchCondition::AxElement {
            app,
            role,
            label_contains,
            ..
        } => format!(
            "AX element appeared in {app} (role={}, label={})",
            role.as_deref().unwrap_or("*"),
            label_contains.as_deref().unwrap_or("*")
        ),
        WatchCondition::AppFrontmost { app } => format!("{app} became frontmost"),
        WatchCondition::RegionStable { app, .. } => format!("region became stable in {app}"),
        WatchCondition::RegionChanged { app, .. } => format!(
            "region changed in {app} (signature={})",
            signature.unwrap_or(0)
        ),
        WatchCondition::Timer { ms } => format!("{ms} ms timer elapsed"),
        WatchCondition::Hotkey { combo } => format!("hotkey {combo} pressed"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeProbe {
        title: Option<String>,
        front: Option<String>,
        element: Option<bool>,
        region: Option<(u64, f32)>,
        hotkey: bool,
    }

    impl WatchProbe for FakeProbe {
        fn window_title(&mut self, _app: &str) -> Option<String> {
            self.title.clone()
        }
        fn ax_element(
            &mut self,
            _app: &str,
            _role: Option<&str>,
            _label: Option<&str>,
            _state: Option<&str>,
        ) -> Option<bool> {
            self.element
        }
        fn frontmost_app(&mut self) -> Option<String> {
            self.front.clone()
        }
        fn region_signature(
            &mut self,
            _app: &str,
            _region: &WatchRect,
            _baseline: Option<u64>,
        ) -> Option<(u64, f32)> {
            self.region
        }
        fn hotkey_pressed(&mut self, _combo: &str) -> bool {
            self.hotkey
        }
    }

    fn probe() -> FakeProbe {
        FakeProbe {
            title: Some("Game 1 | Bahmani - Computer   (Black to Move)".to_owned()),
            front: Some("Chess".to_owned()),
            element: Some(false),
            region: Some((1, 0.0)),
            hotkey: false,
        }
    }

    #[test]
    fn validates_specs_and_rejects_zero_timeout_or_bad_rect() {
        let spec = WatchSpec {
            condition: WatchCondition::Timer { ms: 500 },
            timeout_ms: 0,
            poll_ms: 200,
        };
        assert!(WatchSpec::validate(&spec).is_err());
        let bad_rect = WatchSpec {
            condition: WatchCondition::RegionChanged {
                app: "Chess".to_owned(),
                region: WatchRect {
                    x: 0.8,
                    y: 0.0,
                    w: 0.5,
                    h: 1.0,
                },
                threshold: 0.1,
            },
            timeout_ms: 1000,
            poll_ms: 200,
        };
        assert!(bad_rect.validate().is_err());
        let good = WatchSpec {
            condition: WatchCondition::WindowTitleMatches {
                app: "Chess".to_owned(),
                pattern: r"\(White to Move\)".to_owned(),
            },
            timeout_ms: 120_000,
            poll_ms: 200,
        };
        assert!(good.validate().is_ok());
    }

    #[test]
    fn title_watch_triggers_without_model_calls_and_times_out() {
        let spec = WatchSpec {
            condition: WatchCondition::WindowTitleMatches {
                app: "Chess".to_owned(),
                pattern: r"\(White to Move\)".to_owned(),
            },
            timeout_ms: 1000,
            poll_ms: 200,
        };
        let mut engine = WatchEngine::new(spec).unwrap();
        let mut p = probe();
        assert_eq!(engine.tick(&mut p, 0, false), WatchEvent::Pending);
        p.title = Some("Game 1 | Bahmani - Computer   (White to Move)".to_owned());
        let event = engine.tick(&mut p, 200, false);
        assert!(matches!(
            event,
            WatchEvent::Triggered {
                elapsed_ms: 200,
                ..
            }
        ));
        assert_eq!(
            engine.tick(&mut p, 1000, false),
            WatchEvent::Timeout { elapsed_ms: 1000 }
        );
        assert_eq!(
            engine.tick(&mut p, 10, true),
            WatchEvent::Cancelled { elapsed_ms: 10 }
        );
    }

    #[test]
    fn region_stable_needs_continuous_threshold_window() {
        let spec = WatchSpec {
            condition: WatchCondition::RegionStable {
                app: "Chess".to_owned(),
                region: WatchRect {
                    x: 0.1,
                    y: 0.1,
                    w: 0.8,
                    h: 0.8,
                },
                stable_ms: 400,
                threshold: 0.02,
            },
            timeout_ms: 2000,
            poll_ms: 200,
        };
        let mut engine = WatchEngine::new(spec).unwrap();
        let mut p = probe();
        assert_eq!(engine.tick(&mut p, 0, false), WatchEvent::Pending);
        p.region = Some((2, 0.5));
        assert_eq!(engine.tick(&mut p, 200, false), WatchEvent::Pending);
        p.region = Some((3, 0.0));
        assert_eq!(engine.tick(&mut p, 400, false), WatchEvent::Pending);
        assert_eq!(engine.tick(&mut p, 600, false), WatchEvent::Pending);
        assert!(matches!(
            engine.tick(&mut p, 800, false),
            WatchEvent::Triggered { .. }
        ));
    }

    #[test]
    fn region_changed_requires_screen_recording_probe_and_new_signature() {
        let spec = WatchSpec {
            condition: WatchCondition::RegionChanged {
                app: "Chess".to_owned(),
                region: WatchRect {
                    x: 0.1,
                    y: 0.1,
                    w: 0.8,
                    h: 0.8,
                },
                threshold: 0.1,
            },
            timeout_ms: 1000,
            poll_ms: 200,
        };
        let mut engine = WatchEngine::new(spec).unwrap();
        let mut p = probe();
        assert_eq!(engine.tick(&mut p, 0, false), WatchEvent::Pending);
        p.region = None;
        assert_eq!(engine.tick(&mut p, 200, false), WatchEvent::Pending);
        p.region = Some((2, 0.9));
        assert!(matches!(
            engine.tick(&mut p, 400, false),
            WatchEvent::Triggered { .. }
        ));
    }

    #[test]
    fn timer_ax_frontmost_and_hotkey_conditions_work() {
        let mut p = probe();
        let mut timer = WatchEngine::new(WatchSpec {
            condition: WatchCondition::Timer { ms: 300 },
            timeout_ms: 1000,
            poll_ms: 100,
        })
        .unwrap();
        assert_eq!(timer.tick(&mut p, 299, false), WatchEvent::Pending);
        assert!(matches!(
            timer.tick(&mut p, 300, false),
            WatchEvent::Triggered { .. }
        ));

        let mut ax = WatchEngine::new(WatchSpec {
            condition: WatchCondition::AxElement {
                app: "Notes".to_owned(),
                role: Some("AXButton".to_owned()),
                label_contains: Some("Save".to_owned()),
                state: None,
            },
            timeout_ms: 1000,
            poll_ms: 100,
        })
        .unwrap();
        assert_eq!(ax.tick(&mut p, 0, false), WatchEvent::Pending);
        p.element = Some(true);
        assert!(matches!(
            ax.tick(&mut p, 100, false),
            WatchEvent::Triggered { .. }
        ));

        let mut front = WatchEngine::new(WatchSpec {
            condition: WatchCondition::AppFrontmost {
                app: "Finder".to_owned(),
            },
            timeout_ms: 1000,
            poll_ms: 100,
        })
        .unwrap();
        p.front = None;
        assert_eq!(front.tick(&mut p, 0, false), WatchEvent::Pending);
        p.front = Some("Finder".to_owned());
        assert!(matches!(
            front.tick(&mut p, 100, false),
            WatchEvent::Triggered { .. }
        ));

        p.hotkey = true;
        let mut hotkey = WatchEngine::new(WatchSpec {
            condition: WatchCondition::Hotkey {
                combo: "cmd+shift+h".to_owned(),
            },
            timeout_ms: 1000,
            poll_ms: 100,
        })
        .unwrap();
        assert!(matches!(
            hotkey.tick(&mut p, 0, false),
            WatchEvent::Triggered { .. }
        ));
    }
}
