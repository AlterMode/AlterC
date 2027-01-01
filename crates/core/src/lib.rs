// SPDX-License-Identifier: AGPL-3.0-or-later
//! Platform-independent building blocks for AlterC.
//!
//! The GUI and the future CLI/MCP frontends use this crate for command parsing,
//! mode metadata, built-in recipes, settings, and text direction. Anything
//! that touches the OS lives outside this crate so it stays testable everywhere.

pub mod appmap;
pub mod budget;
pub mod chess;
pub mod config;
pub mod direction;
pub mod hotkey;
pub mod intent;
pub mod interaction;
pub mod judge;
pub mod learned;
pub mod pattern;
pub mod policy;
pub mod recipe;
pub mod reminder;
pub mod runner;
pub mod session;
pub mod skill;
pub mod slot;
pub mod tinyasr;
pub mod tts;
pub mod watch;
pub mod workflow;

pub use budget::{
    BudgetConfig, BudgetManager, BudgetVerdict, ErrorClass, PauseReason, UsageTotals,
};
pub use config::{
    AppConfig, McpConfig, MiniConfig, MiniCorner, MiniPosition, OnboardingConfig, PlannerTarget,
    PrivacyConfig, Protocol, ProviderConfig, ProviderKey, ProviderTuning, ThemeMode, UiLanguage,
    VoiceConfig, default_providers, migrate_legacy_config, should_attach_screenshot,
};
pub use direction::{TextDirection, detect_direction, estimate_lines, summarize};
pub use hotkey::{HotkeyConfig, MOD_ALT, MOD_CMD, MOD_CTRL, MOD_SHIFT, key_label};
pub use intent::{
    ContextPack, InputEnvelope, InputSource, IntentFrame, SlotValue, WorkflowIrResponse,
};
pub use interaction::{
    ActionLedger, ActionRecord, CapabilityRegistry, ChangeClass, ControlOwner, InteractionPhase,
    InteractionProbe, InteractionState, LedgerStatus, Prerequisite, PrerequisiteCheck, StateCard,
    WaitCondition, WaitEngine, WaitExpr, WaitOutcome, WaitSet, WaitState, WaitTick, WakeReason,
    WakeRecord, WindowTarget,
};
pub use learned::{
    SuccessfulTrace, TraceStep, compile_learned, export_workflow_json, import_workflow_json,
    normalize_t2_trace,
};
pub use policy::{
    Change, Evidence, OutcomeStatus, PermissionScope, Policy, SideEffect, TaskOutcome, Tier,
};
pub use recipe::{T0Match, WorkflowRegistry};
pub use runner::{Emitter, NoopEmitter, RunEvent, StepResult, WorkflowBackend, run_workflow};
pub use session::{
    HISTORY_LIMIT, HistoryFile, HistorySession, SessionState, SessionTurn, TaskSession,
};
pub use slot::{normalize_text, parse_number, parse_percent};
pub use tinyasr::{PackSelection, TinyAsrManifest, TinyFile, TinyKit, TinyPack, select_packs};
pub use tts::{TtsFile, TtsManifest};
pub use workflow::{LocalizedText, ParamSpec, Predicate, RecipeSource, Step, Workflow};

/// The four primary modes shown in the UI and on the site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppMode {
    Keys,
    Voice,
    Recipe,
    Agents,
}

impl AppMode {
    pub const ALL: [AppMode; 4] = [
        AppMode::Keys,
        AppMode::Voice,
        AppMode::Recipe,
        AppMode::Agents,
    ];

    /// Stable order index: 0..=3.
    pub const fn index(self) -> usize {
        match self {
            AppMode::Keys => 0,
            AppMode::Voice => 1,
            AppMode::Recipe => 2,
            AppMode::Agents => 3,
        }
    }

    /// Short name used on mode keys.
    pub const fn label(self) -> &'static str {
        match self {
            AppMode::Keys => "Keys",
            AppMode::Voice => "Voice",
            AppMode::Recipe => "Recipe",
            AppMode::Agents => "Agents",
        }
    }

    /// Counter shown in the console header, e.g. `02 / 04`.
    pub fn counter(self) -> String {
        format!("{:02} / 04", self.index() + 1)
    }

    /// Readout label, e.g. `Mode 02 — Voice`.
    pub fn headline(self) -> String {
        format!("Mode {:02} — {}", self.index() + 1, self.label())
    }

    /// One-sentence description shown in the mode console and result panel.
    pub const fn description(self) -> &'static str {
        match self {
            AppMode::Keys => {
                "Press a shortcut, type a line, click what you see. The keyboard comes first, and every step stays local."
            }
            AppMode::Voice => {
                "Speak an instruction and let a small local model turn it into text. Nothing large downloads until you ask."
            }
            AppMode::Recipe => {
                "Save a sequence once. Scan, click, wait, and confirm in a single call, without sending a screenshot anywhere."
            }
            AppMode::Agents => {
                "Turn on the optional MCP server and let an agent harness call the same skills. Off by default, never required."
            }
        }
    }

    /// Human name used in commands, e.g. `mode voice`.
    pub const fn command_name(self) -> &'static str {
        match self {
            AppMode::Keys => "keys",
            AppMode::Voice => "voice",
            AppMode::Recipe => "recipe",
            AppMode::Agents => "agents",
        }
    }

    pub fn from_command_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "keys" | "key" | "keyboard" => Some(AppMode::Keys),
            "voice" | "speech" => Some(AppMode::Voice),
            "recipe" | "recipes" => Some(AppMode::Recipe),
            "agents" | "agent" | "mcp" => Some(AppMode::Agents),
            _ => None,
        }
    }

    /// Cycle forward, wrapping around.
    pub const fn next(self) -> Self {
        match self {
            AppMode::Keys => AppMode::Voice,
            AppMode::Voice => AppMode::Recipe,
            AppMode::Recipe => AppMode::Agents,
            AppMode::Agents => AppMode::Keys,
        }
    }

    /// Cycle backward, wrapping around.
    pub const fn previous(self) -> Self {
        match self {
            AppMode::Keys => AppMode::Agents,
            AppMode::Voice => AppMode::Keys,
            AppMode::Recipe => AppMode::Voice,
            AppMode::Agents => AppMode::Recipe,
        }
    }
}

/// A parsed command from the command bar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    About,
    Scan { app: String },
    Open { target: String },
    Mode { mode: AppMode },
    Recipe { name: Option<String> },
    Unknown(String),
}

/// Parse one line of input. Parsing never touches the OS; it only decides what
/// the caller should do.
pub fn parse_command(input: &str) -> Command {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Command::Help;
    }

    let (head, rest) = match trimmed.split_once(char::is_whitespace) {
        Some((head, rest)) => (head.to_ascii_lowercase(), rest.trim()),
        None => (trimmed.to_ascii_lowercase(), ""),
    };

    match head.as_str() {
        "help" | "?" => Command::Help,
        "about" | "version" => Command::About,
        "scan" | "look" => Command::Scan {
            app: if rest.is_empty() {
                "Finder".to_owned()
            } else {
                rest.to_owned()
            },
        },
        "open" => {
            if rest.is_empty() {
                Command::Unknown("open".to_owned())
            } else {
                Command::Open {
                    target: rest.to_owned(),
                }
            }
        }
        "mode" => match AppMode::from_command_name(rest) {
            Some(mode) => Command::Mode { mode },
            None => Command::Unknown(trimmed.to_owned()),
        },
        "keys" | "keyboard" => Command::Mode {
            mode: AppMode::Keys,
        },
        "voice" | "speech" => Command::Mode {
            mode: AppMode::Voice,
        },
        "recipe" | "recipes" => {
            let name = rest.trim();
            match name {
                "" | "list" | "all" => Command::Recipe { name: None },
                other => Command::Recipe {
                    name: Some(other.to_owned()),
                },
            }
        }
        "agent" | "agents" | "mcp" => Command::Mode {
            mode: AppMode::Agents,
        },
        _ => Command::Unknown(trimmed.to_owned()),
    }
}

/// Turn a user-typed target into an http(s) URL, if it looks safe to hand to
/// `open`. We only auto-open web URLs from the command bar in this build.
pub fn normalize_open_target(target: &str) -> Option<String> {
    let t = target.trim();
    if t.is_empty() || t.chars().any(char::is_whitespace) {
        return None;
    }
    if t.starts_with("https://") || t.starts_with("http://") {
        return Some(t.to_owned());
    }
    // Never turn another scheme (x-apple.systempreferences:, mailto:, file:)
    // into an https URL just because it contains dots.
    if t.contains(':') {
        return None;
    }
    if t.contains('.') {
        return Some(format!("https://{t}"));
    }
    None
}

/// A built-in demonstration recipe. Real multi-step recording lands later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Recipe {
    pub name: &'static str,
    pub summary: &'static str,
    pub steps: &'static [&'static str],
}

pub const BUILTIN_RECIPES: &[Recipe] = &[
    Recipe {
        name: "scan-front-window",
        summary: "Read a window into controls and text.",
        steps: &[
            "scan window \"Finder\"",
            "grep \"save|open|new\"",
            "done in one call",
        ],
    },
    Recipe {
        name: "publish-draft",
        summary: "Publish a draft from Notes (sketch).",
        steps: &[
            "when front window is \"Notes\"",
            "press cmd+shift+p",
            "type \"Publish\"",
            "click text \"Publish\"",
            "wait text \"Published\" 4s",
        ],
    },
    Recipe {
        name: "open-altermode",
        summary: "Open the AlterMode site.",
        steps: &["open https://altermode.xyz", "done"],
    },
];

/// Look up a built-in recipe by name (case-insensitive).
pub fn find_recipe(name: &str) -> Option<&'static Recipe> {
    let needle = name.trim().to_ascii_lowercase();
    BUILTIN_RECIPES
        .iter()
        .find(|recipe| recipe.name.eq_ignore_ascii_case(&needle))
}

/// Lines shown for `help`.
pub fn help_lines() -> Vec<String> {
    vec![
        "Commands run locally in this build:".to_owned(),
        "  help                  show this list".to_owned(),
        "  scan <app>            scan a window with the macOS sidecar (default: Finder)".to_owned(),
        "  recipe list           list built-in recipes".to_owned(),
        "  recipe <name>         show one recipe's steps".to_owned(),
        "  open <url>            open an http(s) address in the default browser".to_owned(),
        "  mode <keys|voice|recipe|agents>   switch the console mode".to_owned(),
        "  about                 app and build information".to_owned(),
    ]
}

/// Lines shown for `about`.
pub fn about_lines() -> Vec<String> {
    vec![
        format!("AlterC {} — an AlterMode project", env!("CARGO_PKG_VERSION")),
        "https://altermode.xyz · https://github.com/AlterMode/alterc".to_owned(),
        "Local-first desktop command layer. Natural-language planning runs through the model you configure; the app stays useful without one for built-in commands and recipes.".to_owned(),
        "Autonomous mode: actions run after the planner chooses them. Use the Stop button or Esc to interrupt.".to_owned(),
        "No account, no telemetry, no bundled speech or language model.".to_owned(),
    ]
}

/// Lines shown for `recipe list`.
pub fn recipe_list_lines() -> Vec<String> {
    let mut lines = vec!["Built-in recipes:".to_owned()];
    for recipe in BUILTIN_RECIPES {
        lines.push(format!("  {:<20} {}", recipe.name, recipe.summary));
    }
    lines.push("Run `recipe <name>` to see its steps.".to_owned());
    lines
}

/// Lines shown for `recipe <name>`.
pub fn recipe_lines(recipe: &Recipe) -> Vec<String> {
    let mut lines = vec![
        format!("{} — {}", recipe.name, recipe.summary),
        String::new(),
    ];
    lines.extend(recipe.steps.iter().map(|step| format!("  {step}")));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_help_and_empty() {
        assert_eq!(parse_command(""), Command::Help);
        assert_eq!(parse_command("  help "), Command::Help);
        assert_eq!(parse_command("?"), Command::Help);
    }

    #[test]
    fn parses_scan_with_default_and_explicit_app() {
        assert_eq!(
            parse_command("scan"),
            Command::Scan {
                app: "Finder".to_owned()
            }
        );
        assert_eq!(
            parse_command("scan Google Chrome"),
            Command::Scan {
                app: "Google Chrome".to_owned()
            }
        );
    }

    #[test]
    fn parses_modes() {
        assert_eq!(
            parse_command("mode voice"),
            Command::Mode {
                mode: AppMode::Voice
            }
        );
        assert_eq!(
            parse_command("mode recipe"),
            Command::Mode {
                mode: AppMode::Recipe
            }
        );
        assert_eq!(parse_command("recipe"), Command::Recipe { name: None });
        assert_eq!(
            parse_command("agents"),
            Command::Mode {
                mode: AppMode::Agents
            }
        );
        assert!(matches!(
            parse_command("mode nonsense"),
            Command::Unknown(_)
        ));
    }

    #[test]
    fn parses_recipes() {
        assert_eq!(parse_command("recipe list"), Command::Recipe { name: None });
        assert_eq!(parse_command("recipe"), Command::Recipe { name: None });
        assert_eq!(
            parse_command("recipe publish-draft"),
            Command::Recipe {
                name: Some("publish-draft".to_owned())
            }
        );
    }

    #[test]
    fn normalizes_only_safe_open_targets() {
        assert_eq!(
            normalize_open_target("altermode.xyz"),
            Some("https://altermode.xyz".to_owned())
        );
        assert_eq!(
            normalize_open_target("https://github.com/AlterMode"),
            Some("https://github.com/AlterMode".to_owned())
        );
        assert_eq!(normalize_open_target("not a url"), None);
        assert_eq!(normalize_open_target("/tmp/file"), None);
        assert_eq!(
            normalize_open_target("x-apple.systempreferences:com.apple.Appearance"),
            None
        );
    }

    #[test]
    fn mode_cycles_and_metadata_are_consistent() {
        for (i, mode) in AppMode::ALL.iter().enumerate() {
            assert_eq!(mode.index(), i);
            assert_eq!(mode.next().previous(), *mode);
            assert!(!mode.description().is_empty());
            assert!(mode.counter().starts_with(&format!("{:02}", i + 1)));
        }
    }

    #[test]
    fn builtin_recipes_are_findable() {
        assert!(find_recipe("publish-draft").is_some());
        assert!(find_recipe("PUBLISH-DRAFT").is_some());
        assert!(find_recipe("missing").is_none());
        assert!(recipe_list_lines().len() >= 4);
    }
}
