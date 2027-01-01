// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cached, declarative application maps (menu actions, URL schemes, profile
//! binding). Mining walks an AX menu tree and stores the result as JSON under
//! `Application Support/AlterC/appmaps`; cache invalidation uses the app path,
//! bundle version and modification time rather than trusting a stale file.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const APPMAP_SCHEMA: u32 = 1;
pub const MAX_MENU_NODES: usize = 2_000;
pub const MAX_MENU_ACTIONS: usize = 400;
pub const MAX_ACTION_TITLE: usize = 160;
pub const MAX_QUERY_LIMIT: usize = 40;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSource {
    pub path: String,
    pub bundle_version: String,
    pub modified_epoch: u64,
}

impl Default for AppSource {
    fn default() -> Self {
        Self {
            path: String::new(),
            bundle_version: String::new(),
            modified_epoch: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuAction {
    pub id: String,
    pub title: String,
    pub menu_path: Vec<String>,
    pub shortcut: Option<String>,
    pub enabled: bool,
}

impl MenuAction {
    /// Compact, prompt-safe single-line rendering. Callers still fence it in
    /// `<ui-data>` because titles come from another application.
    pub fn compact_line(&self) -> String {
        let mut out = format!("{} | {}", self.id, sanitize(&self.title));
        if !self.menu_path.is_empty() {
            out.push_str(" | menu=");
            out.push_str(
                &self
                    .menu_path
                    .iter()
                    .map(|part| sanitize(part))
                    .collect::<Vec<_>>()
                    .join(" > "),
            );
        }
        if let Some(shortcut) = &self.shortcut {
            out.push_str(&format!(" | shortcut={}", sanitize(shortcut)));
        }
        if !self.enabled {
            out.push_str(" | disabled");
        }
        out
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppMap {
    pub schema: u32,
    pub bundle_id: String,
    pub app_name: String,
    /// Deterministic fingerprint over path/version/mtime; see [`fingerprint`].
    pub version_hash: String,
    pub source: AppSource,
    pub menus: Vec<MenuAction>,
    pub url_schemes: Vec<String>,
    pub profile_id: Option<String>,
    pub updated_at: u64,
}

impl Default for AppMap {
    fn default() -> Self {
        Self {
            schema: APPMAP_SCHEMA,
            bundle_id: String::new(),
            app_name: String::new(),
            version_hash: String::new(),
            source: AppSource::default(),
            menus: Vec::new(),
            url_schemes: Vec::new(),
            profile_id: None,
            updated_at: 0,
        }
    }
}

/// Small stable fingerprint (FNV-1a 64-bit) so cache files stay readable and
/// deterministic without pulling a crypto dependency into core.
pub fn fingerprint(source: &AppSource) -> String {
    let joined = format!(
        "{}|{}|{}",
        source.path.trim(),
        source.bundle_version.trim(),
        source.modified_epoch
    );
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in joined.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

/// Raw AX menu tree node. The macOS adapter fills this from AXMenuBar and
/// `mine_menu_actions` turns it into a bounded, sanitized AppMap.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RawMenuNode {
    pub title: Option<String>,
    pub role: Option<String>,
    /// AXMenuItemCmdChar, e.g. `s` for Save.
    pub shortcut_char: Option<String>,
    /// AXMenuItemCmdModifiers bitmap or a readable list (`cmd,shift`).
    pub shortcut_modifiers: Option<String>,
    pub enabled: bool,
    pub children: Vec<RawMenuNode>,
}

impl Default for RawMenuNode {
    fn default() -> Self {
        Self {
            title: None,
            role: None,
            shortcut_char: None,
            shortcut_modifiers: None,
            enabled: true,
            children: Vec::new(),
        }
    }
}

fn sanitize(input: &str) -> String {
    let mut out = String::with_capacity(input.chars().count().min(MAX_ACTION_TITLE) + 1);
    for ch in input.chars().take(MAX_ACTION_TITLE) {
        match ch {
            '\n' | '\r' | '\t' | '\0' => out.push(' '),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    if input.chars().count() > MAX_ACTION_TITLE {
        out.pop();
        out.push('…');
    }
    out
}

fn slug(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "item".to_owned()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn shortcut_label(char: &str, modifiers: Option<&str>) -> Option<String> {
    let key = char.trim();
    if key.is_empty() {
        return None;
    }
    let key = match key.to_ascii_lowercase().as_str() {
        "\r" | "return" => "return".to_owned(),
        " " => "space".to_owned(),
        "\t" => "tab".to_owned(),
        "\u{8}" => "backspace".to_owned(),
        "\u{1b}" => "escape".to_owned(),
        lower => lower.to_owned(),
    };
    let mut mods: Vec<&str> = Vec::new();
    if let Some(raw) = modifiers.map(str::trim).filter(|s| !s.is_empty()) {
        if raw.chars().all(|c| c.is_ascii_digit()) {
            // AXMenuItemCmdModifiers: 0=no modifiers, 1=shift, 2=option,
            // 4=control, 8=no command, 16=no function.
            let bits: u32 = raw.parse().unwrap_or(0);
            if bits & 8 == 0 {
                mods.push("cmd");
            }
            if bits & 4 != 0 {
                mods.push("ctrl");
            }
            if bits & 2 != 0 {
                mods.push("alt");
            }
            if bits & 1 != 0 {
                mods.push("shift");
            }
        } else {
            let mut want_cmd = false;
            let mut want_ctrl = false;
            let mut want_alt = false;
            let mut want_shift = false;
            for part in raw.split([',', '+', ' ']).map(str::trim) {
                match part.to_ascii_lowercase().as_str() {
                    "command" | "cmd" | "super" | "meta" => want_cmd = true,
                    "control" | "ctrl" => want_ctrl = true,
                    "option" | "alt" => want_alt = true,
                    "shift" => want_shift = true,
                    _ => {}
                }
            }
            if want_cmd {
                mods.push("cmd");
            }
            if want_ctrl {
                mods.push("ctrl");
            }
            if want_alt {
                mods.push("alt");
            }
            if want_shift {
                mods.push("shift");
            }
        }
    }
    if mods.is_empty() {
        Some(key)
    } else {
        Some(format!("{}+{key}", mods.join("+")))
    }
}

/// Flatten a rooted AX menu tree (root = AXMenuBar) into bounded actions.
/// Menu containers contribute path segments; AXMenuItem leaves become actions.
pub fn mine_menu_actions(root: &RawMenuNode) -> Vec<MenuAction> {
    let mut actions = Vec::new();
    let mut visited = 0usize;
    let mut path: Vec<String> = Vec::new();
    walk_menu(root, &mut path, &mut actions, &mut visited, true);
    actions.truncate(MAX_MENU_ACTIONS);
    actions
}

fn walk_menu(
    node: &RawMenuNode,
    path: &mut Vec<String>,
    actions: &mut Vec<MenuAction>,
    visited: &mut usize,
    is_root: bool,
) {
    if *visited >= MAX_MENU_NODES || actions.len() >= MAX_MENU_ACTIONS {
        return;
    }
    *visited += 1;
    let role = node.role.as_deref().unwrap_or("");
    let title = node
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty());
    // The Apple/system menu is global noise for app tasks; drop its subtree.
    if path.is_empty() && !is_root && title.is_some_and(|title| title.eq_ignore_ascii_case("Apple"))
    {
        return;
    }
    let is_item = role.eq_ignore_ascii_case("AXMenuItem") || node.shortcut_char.is_some();
    if is_item {
        if let Some(title) = title {
            if !title.eq_ignore_ascii_case("AXMenuBar") && title != "AXMenu" {
                let clean_title = sanitize(title);
                let clean_path: Vec<String> = path.iter().map(|p| sanitize(p)).collect();
                let id = format!(
                    "menu-{}",
                    slug(&format!("{}-{}", clean_path.join("-"), clean_title))
                );
                let shortcut = node
                    .shortcut_char
                    .as_deref()
                    .and_then(|ch| shortcut_label(ch, node.shortcut_modifiers.as_deref()));
                actions.push(MenuAction {
                    id,
                    title: clean_title,
                    menu_path: clean_path,
                    shortcut,
                    enabled: node.enabled,
                });
            }
        }
    } else if !is_root && let Some(title) = title {
        path.push(title.to_owned());
    }
    for child in &node.children {
        if *visited >= MAX_MENU_NODES || actions.len() >= MAX_MENU_ACTIONS {
            break;
        }
        walk_menu(child, path, actions, visited, false);
    }
    if !is_root && !is_item {
        path.pop();
    }
}

impl AppMap {
    pub fn new(bundle_id: &str, app_name: &str, source: AppSource) -> Self {
        let version_hash = fingerprint(&source);
        Self {
            schema: APPMAP_SCHEMA,
            bundle_id: bundle_id.to_owned(),
            app_name: app_name.to_owned(),
            version_hash,
            source,
            menus: Vec::new(),
            url_schemes: Vec::new(),
            profile_id: None,
            updated_at: 0,
        }
    }

    /// A cache entry is reusable only when the schema matches and all source
    /// fingerprint components are identical.
    pub fn is_current(&self, source: &AppSource) -> bool {
        self.schema == APPMAP_SCHEMA
            && self.source == *source
            && self.version_hash == fingerprint(source)
    }

    /// Low-token find-first query over title, menu path and shortcut. Results
    /// preserve menu order and are capped; an empty query returns enabled
    /// actions up to `limit`.
    pub fn query_actions(&self, query: &str, limit: usize) -> Vec<&MenuAction> {
        let needle = query.trim().to_lowercase();
        let limit = limit.clamp(1, MAX_QUERY_LIMIT);
        let mut scored: Vec<(u8, usize, &MenuAction)> = Vec::new();
        for (index, action) in self.menus.iter().enumerate() {
            if action
                .menu_path
                .first()
                .is_some_and(|top| top.eq_ignore_ascii_case("Apple"))
            {
                continue;
            }
            if needle.is_empty() && !action.enabled {
                continue;
            }
            let title = action.title.to_lowercase();
            let path_text = action
                .menu_path
                .iter()
                .map(|part| part.to_lowercase())
                .collect::<Vec<_>>()
                .join(" ");
            let shortcut = action.shortcut.as_deref().unwrap_or("").to_lowercase();
            let score = if needle.is_empty() {
                0
            } else if title == needle {
                0
            } else if title.starts_with(&needle) {
                1
            } else if title.contains(&needle) {
                2
            } else if path_text.contains(&needle) {
                3
            } else if shortcut.contains(&needle) {
                4
            } else {
                continue;
            };
            scored.push((score, index, action));
        }
        scored.sort_by_key(|(score, index, _)| (*score, *index));
        scored
            .into_iter()
            .take(limit)
            .map(|(_, _, action)| action)
            .collect()
    }

    /// Merge mined data while keeping bounds and de-duplicating ids.
    pub fn replace_mined(&mut self, menus: Vec<MenuAction>, url_schemes: Vec<String>) {
        let mut seen = std::collections::HashSet::new();
        self.menus = menus
            .into_iter()
            .filter(|action| seen.insert(action.id.clone()))
            .take(MAX_MENU_ACTIONS)
            .collect();
        self.url_schemes = url_schemes
            .into_iter()
            .map(|scheme| scheme.trim().trim_end_matches(':').to_lowercase())
            .filter(|scheme| {
                !scheme.is_empty()
                    && scheme
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
            })
            .take(32)
            .collect();
    }
}

/// Cache path for a bundle id (filesystem-safe).
pub fn appmap_path(dir: &Path, bundle_id: &str) -> std::path::PathBuf {
    let safe: String = bundle_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let safe = if safe.is_empty() {
        "unknown".to_owned()
    } else {
        safe
    };
    dir.join(format!("{safe}.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture_tree() -> RawMenuNode {
        RawMenuNode {
            role: Some("AXMenuBar".to_owned()),
            children: vec![
                RawMenuNode {
                    role: Some("AXMenuBarItem".to_owned()),
                    title: Some("File".to_owned()),
                    children: vec![RawMenuNode {
                        role: Some("AXMenu".to_owned()),
                        children: vec![
                            RawMenuNode {
                                role: Some("AXMenuItem".to_owned()),
                                title: Some("New Note".to_owned()),
                                shortcut_char: Some("n".to_owned()),
                                shortcut_modifiers: Some("0".to_owned()),
                                ..Default::default()
                            },
                            RawMenuNode {
                                role: Some("AXMenuItem".to_owned()),
                                title: Some("Save".to_owned()),
                                shortcut_char: Some("s".to_owned()),
                                shortcut_modifiers: Some("0".to_owned()),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                RawMenuNode {
                    role: Some("AXMenuBarItem".to_owned()),
                    title: Some("Edit".to_owned()),
                    children: vec![RawMenuNode {
                        role: Some("AXMenu".to_owned()),
                        children: vec![RawMenuNode {
                            role: Some("AXMenuItem".to_owned()),
                            title: Some("Find… <script>".to_owned()),
                            shortcut_char: Some("f".to_owned()),
                            shortcut_modifiers: Some("shift,cmd".to_owned()),
                            enabled: false,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn mines_nested_menu_paths_shortcuts_and_sanitizes_titles() {
        let actions = mine_menu_actions(&fixture_tree());
        assert_eq!(actions.len(), 3);
        assert_eq!(actions[0].title, "New Note");
        assert_eq!(actions[0].menu_path, vec!["File"]);
        assert_eq!(actions[0].shortcut.as_deref(), Some("cmd+n"));
        assert_eq!(actions[1].shortcut.as_deref(), Some("cmd+s"));
        assert_eq!(actions[2].menu_path, vec!["Edit"]);
        assert_eq!(actions[2].title, "Find… &lt;script&gt;");
        assert_eq!(actions[2].shortcut.as_deref(), Some("cmd+shift+f"));
        assert!(!actions[2].enabled);
    }

    #[test]
    fn caps_runaway_menu_trees() {
        let mut root = RawMenuNode::default();
        for i in 0..(MAX_MENU_ACTIONS + 100) {
            root.children.push(RawMenuNode {
                role: Some("AXMenuItem".to_owned()),
                title: Some(format!("Item {i}")),
                ..Default::default()
            });
        }
        let actions = mine_menu_actions(&root);
        assert_eq!(actions.len(), MAX_MENU_ACTIONS);
    }

    #[test]
    fn appmap_cache_invalidates_on_path_version_or_mtime() {
        let source = AppSource {
            path: "/Applications/Notes.app".to_owned(),
            bundle_version: "1.0".to_owned(),
            modified_epoch: 100,
        };
        let mut map = AppMap::new("com.apple.Notes", "Notes", source.clone());
        assert!(map.is_current(&source));
        let mut changed = source.clone();
        changed.modified_epoch += 1;
        assert!(!map.is_current(&changed));
        changed = source.clone();
        changed.bundle_version = "1.1".to_owned();
        assert!(!map.is_current(&changed));
        changed = source.clone();
        changed.path = "/Applications/Notes 2.app".to_owned();
        assert!(!map.is_current(&changed));
        map.menus = mine_menu_actions(&fixture_tree());
        let hits = map.query_actions("save", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].shortcut.as_deref(), Some("cmd+s"));
        assert_eq!(map.query_actions("edit", 5).len(), 1);
        assert_eq!(map.query_actions("cmd+shift+f", 5).len(), 1);
    }

    #[test]
    fn update_keeps_declared_profile_binding_and_dedups() {
        let mut map = AppMap::new("com.apple.Chess", "Chess", AppSource::default());
        map.profile_id = Some("chess".to_owned());
        let dup = MenuAction {
            id: "menu-file-save".to_owned(),
            title: "Save".to_owned(),
            menu_path: vec!["File".to_owned()],
            shortcut: Some("cmd+s".to_owned()),
            enabled: true,
        };
        map.replace_mined(
            vec![dup.clone(), dup],
            vec!["chess:".to_owned(), "x y".to_owned()],
        );
        assert_eq!(map.menus.len(), 1);
        assert_eq!(map.url_schemes, vec!["chess"]);
        assert_eq!(map.profile_id.as_deref(), Some("chess"));
    }
}

#[cfg(test)]
mod apple_noise_tests {
    use super::*;

    #[test]
    fn apple_menu_subtree_is_ignored_and_empty_query_returns_no_matches_when_empty() {
        let root = RawMenuNode {
            role: Some("AXMenuBar".to_owned()),
            children: vec![
                RawMenuNode {
                    role: Some("AXMenuBarItem".to_owned()),
                    title: Some("Apple".to_owned()),
                    children: vec![RawMenuNode {
                        role: Some("AXMenuItem".to_owned()),
                        title: Some("About This Mac".to_owned()),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                RawMenuNode {
                    role: Some("AXMenuBarItem".to_owned()),
                    title: Some("File".to_owned()),
                    children: vec![RawMenuNode {
                        role: Some("AXMenuItem".to_owned()),
                        title: Some("Save".to_owned()),
                        shortcut_char: Some("s".to_owned()),
                        shortcut_modifiers: Some("0".to_owned()),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let actions = mine_menu_actions(&root);
        assert_eq!(actions.len(), 1);
        assert_eq!(actions[0].title, "Save");
        let mut map = AppMap::new("com.example.App", "App", AppSource::default());
        map.replace_mined(actions, vec![]);
        assert!(map.query_actions("does-not-exist", 12).is_empty());
        let hit = map.query_actions("save", 12);
        assert_eq!(hit.len(), 1);
        assert_eq!(hit[0].shortcut.as_deref(), Some("cmd+s"));
    }
}
