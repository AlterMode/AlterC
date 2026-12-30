// SPDX-License-Identifier: AGPL-3.0-or-later

//! TinyASR model catalog manifest and pack resolver.
//!
//! The manifest is pinned to one Hugging Face revision and records the size
//! and SHA-256 of every archive. Weights are never bundled with the app; the
//! app downloads them into `Application Support/AlterC/models/tinyasr` only
//! after the user presses Install.

use std::collections::{BTreeSet, HashMap};

use serde::{Deserialize, Serialize};

pub const MANIFEST_JSON: &str = include_str!("tinyasr_manifest.json");
pub const KIT_ID: &str = "tinyasr-kit";
pub const REPO_ID: &str = "TelegramMessenger/TinyASR";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TinyFile {
    pub id: Option<String>,
    pub path: String,
    pub name: String,
    pub unpacked: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TinyKit {
    pub id: String,
    pub size: u64,
    pub files: Vec<TinyFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TinyPack {
    pub id: String,
    pub languages: Vec<String>,
    pub size: u64,
    pub sha256: String,
    pub files: Vec<TinyFile>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TinyAsrManifest {
    pub schema_version: u32,
    pub repo_id: String,
    pub revision: String,
    pub license: String,
    pub base_url: String,
    pub kit: TinyKit,
    pub packs: Vec<TinyPack>,
}

impl TinyAsrManifest {
    pub fn embedded() -> Self {
        serde_json::from_str(MANIFEST_JSON).expect("embedded TinyASR manifest is valid JSON")
    }

    pub fn pack(&self, id: &str) -> Option<&TinyPack> {
        self.packs.iter().find(|pack| pack.id == id)
    }

    pub fn pack_for_file(&self, file: &str) -> Option<&TinyPack> {
        self.packs.iter().find(|pack| {
            pack.files
                .iter()
                .any(|entry| entry.name == file || entry.path == file || entry.unpacked == file)
        })
    }

    /// URL for a manifest-relative path (`models/fa.tzf.gz`).
    pub fn resolve_url(&self, path: &str) -> String {
        let base = self.base_url.trim_end_matches('/');
        format!("{base}/{}", path.trim_start_matches('/'))
    }

    /// Languages the catalog can recognize at all.
    pub fn all_languages(&self) -> Vec<String> {
        let mut all: BTreeSet<String> = BTreeSet::new();
        for pack in &self.packs {
            for lang in &pack.languages {
                all.insert(lang.to_ascii_lowercase());
            }
        }
        all.into_iter().collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackSelection {
    /// Minimum set of packs that cover all recognized requested languages.
    pub packs: Vec<TinyPack>,
    /// Requested languages no pack provides.
    pub uncovered: Vec<String>,
    /// Sum of pack sizes only (kit excluded).
    pub total_size: u64,
    /// Kit + selected packs.
    pub download_size: u64,
}

impl PackSelection {
    pub fn pack_ids(&self) -> Vec<String> {
        self.packs.iter().map(|pack| pack.id.clone()).collect()
    }

    pub fn covered_languages(&self) -> Vec<String> {
        let mut set: BTreeSet<String> = BTreeSet::new();
        for pack in &self.packs {
            for lang in &pack.languages {
                set.insert(lang.clone());
            }
        }
        set.into_iter().collect()
    }
}

fn normalize_languages(languages: &[&str]) -> Vec<String> {
    let mut set: BTreeSet<String> = BTreeSet::new();
    for raw in languages {
        let normalized = raw.trim().to_ascii_lowercase();
        if normalized.is_empty() {
            continue;
        }
        // BCP-47 tags such as fa-IR map to TinyASR's language code.
        let base = normalized.split(['-', '_']).next().unwrap_or("").to_owned();
        if !base.is_empty() {
            set.insert(base);
        }
    }
    set.into_iter().collect()
}

/// Pick the fewest packs covering the requested languages. Ties prefer packs
/// that carry fewer extra languages (so `fa` alone stays on `fa`), then the
/// smallest download, then the pack id. A shared pack such as `en-fa` is
/// therefore preferred over separate coverage when both `fa` and `en` were
/// selected.
pub fn select_packs(manifest: &TinyAsrManifest, requested: &[&str]) -> PackSelection {
    let languages = normalize_languages(requested);
    let known: BTreeSet<String> = manifest.all_languages().into_iter().collect();
    let (wanted, uncovered): (Vec<String>, Vec<String>) =
        languages.into_iter().partition(|lang| known.contains(lang));

    if wanted.is_empty() {
        return PackSelection {
            packs: Vec::new(),
            uncovered,
            total_size: 0,
            download_size: manifest.kit.size,
        };
    }

    let index: HashMap<&str, usize> = wanted
        .iter()
        .enumerate()
        .map(|(i, lang)| (lang.as_str(), i))
        .collect();
    let full_mask: u128 = if wanted.len() >= 128 {
        u128::MAX >> (128 - wanted.len().min(128))
    } else {
        (1u128 << wanted.len()) - 1
    };

    let pack_masks: Vec<u128> = manifest
        .packs
        .iter()
        .map(|pack| {
            pack.languages.iter().fold(0u128, |mask, lang| {
                index
                    .get(lang.as_str())
                    .map(|&bit| mask | (1u128 << bit))
                    .unwrap_or(mask)
            })
        })
        .collect();

    #[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
    struct Choice {
        count: usize,
        /// Sum of the language counts of selected packs; fewer extra
        /// languages is preferred when the pack count is the same.
        lang_count: usize,
        size: u64,
        ids: Vec<String>,
        indices: Vec<usize>,
    }

    fn best(
        remaining: u128,
        manifest: &TinyAsrManifest,
        pack_masks: &[u128],
        memo: &mut HashMap<u128, Option<Choice>>,
        depth: usize,
    ) -> Option<Choice> {
        if remaining == 0 {
            return Some(Choice {
                count: 0,
                lang_count: 0,
                size: 0,
                ids: Vec::new(),
                indices: Vec::new(),
            });
        }
        if depth > 16 {
            return None;
        }
        if let Some(hit) = memo.get(&remaining) {
            return hit.clone();
        }
        let first_bit = remaining.trailing_zeros();
        let mut winner: Option<Choice> = None;
        for (i, pack) in manifest.packs.iter().enumerate() {
            let mask = pack_masks[i];
            if mask & (1u128 << first_bit) == 0 || mask & remaining == 0 {
                continue;
            }
            let next_remaining = remaining & !mask;
            if let Some(mut rest) = best(next_remaining, manifest, pack_masks, memo, depth + 1) {
                rest.count += 1;
                rest.lang_count += pack.languages.len();
                rest.size += pack.size;
                rest.indices.push(i);
                rest.ids.push(pack.id.clone());
                rest.indices.sort_unstable();
                rest.ids.sort();
                let better = match &winner {
                    None => true,
                    Some(current) => {
                        (rest.count, rest.lang_count, rest.size, &rest.ids)
                            < (
                                current.count,
                                current.lang_count,
                                current.size,
                                &current.ids,
                            )
                    }
                };
                if better {
                    winner = Some(rest);
                }
            }
        }
        memo.insert(remaining, winner.clone());
        winner
    }

    let mut memo = HashMap::new();
    let choice = best(full_mask, manifest, &pack_masks, &mut memo, 0);
    let selected: Vec<TinyPack> = choice
        .map(|choice| {
            choice
                .indices
                .into_iter()
                .filter_map(|i| manifest.packs.get(i).cloned())
                .collect()
        })
        .unwrap_or_default();
    let total_size = selected.iter().map(|pack| pack.size).sum::<u64>();
    PackSelection {
        packs: selected,
        uncovered,
        total_size,
        download_size: manifest.kit.size + total_size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_sha256(value: &str) -> bool {
        value.len() == 64 && value.chars().all(|c| c.is_ascii_hexdigit())
    }

    #[test]
    fn manifest_schema_is_pinned_and_complete() {
        let manifest = TinyAsrManifest::embedded();
        assert_eq!(manifest.schema_version, 1);
        assert_eq!(manifest.repo_id, REPO_ID);
        assert_eq!(manifest.license, "Apache-2.0");
        assert_eq!(manifest.revision.len(), 40);
        assert!(manifest.revision.chars().all(|c| c.is_ascii_hexdigit()));
        assert_ne!(manifest.revision, "main");
        assert!(manifest.base_url.contains(&manifest.revision));
        assert_eq!(manifest.kit.id, KIT_ID);
        let kit_ids: Vec<&str> = manifest
            .kit
            .files
            .iter()
            .map(|file| file.id.as_deref().unwrap_or(""))
            .collect();
        assert_eq!(kit_ids, vec!["tinylid", "silero_vad", "tinypar"]);
        assert_eq!(
            manifest.kit.size,
            manifest.kit.files.iter().map(|file| file.size).sum::<u64>()
        );
        assert_eq!(manifest.packs.len(), 38);
        for file in manifest
            .kit
            .files
            .iter()
            .chain(manifest.packs.iter().flat_map(|pack| pack.files.iter()))
        {
            assert!(
                manifest
                    .resolve_url(&file.path)
                    .starts_with("https://huggingface.co/TelegramMessenger/TinyASR/resolve/"),
                "{}",
                file.path
            );
            assert!(file.size > 0, "{}", file.name);
            assert!(is_sha256(&file.sha256), "{}", file.name);
            assert!(!file.name.ends_with(".part"));
        }
        for pack in &manifest.packs {
            assert!(!pack.languages.is_empty(), "{}", pack.id);
            assert!(pack.size > 0, "{}", pack.id);
            assert!(is_sha256(&pack.sha256), "{}", pack.id);
            assert_eq!(pack.files.len(), 1, "{}", pack.id);
            assert_eq!(pack.files[0].sha256, pack.sha256, "{}", pack.id);
            assert_eq!(pack.files[0].size, pack.size, "{}", pack.id);
        }
        // Sizes quoted in the product brief for the primary languages.
        assert_eq!(manifest.pack("fa").unwrap().size, 35_815_690);
        assert_eq!(manifest.pack("en-fa").unwrap().size, 30_111_631);
        assert_eq!(manifest.pack("ar").unwrap().size, 31_288_180);
        assert_eq!(manifest.pack("zh").unwrap().size, 37_248_428);
    }

    #[test]
    fn resolver_prefers_one_shared_pack_for_selected_languages() {
        let manifest = TinyAsrManifest::embedded();
        let en_fa = select_packs(&manifest, &["fa", "en"]);
        assert_eq!(en_fa.pack_ids(), vec!["en-fa"]);
        assert_eq!(en_fa.total_size, manifest.pack("en-fa").unwrap().size);
        assert_eq!(en_fa.download_size, manifest.kit.size + en_fa.total_size);
        assert!(en_fa.uncovered.is_empty());

        // Order and duplicate input do not matter; BCP-47 tags normalize.
        let again = select_packs(&manifest, &["en-US", "fa-IR", "fa"]);
        assert_eq!(again.pack_ids(), en_fa.pack_ids());

        let fa = select_packs(&manifest, &["fa"]);
        assert_eq!(fa.pack_ids(), vec!["fa"]);
        let ar = select_packs(&manifest, &["ar"]);
        assert_eq!(ar.pack_ids(), vec!["ar"]);
        let zh = select_packs(&manifest, &["zh"]);
        assert_eq!(zh.pack_ids(), vec!["zh"]);
    }

    #[test]
    fn resolver_picks_minimum_count_then_smallest_size() {
        let manifest = TinyAsrManifest::embedded();
        // fa+en+ar needs at least two packs: en-fa covers fa and en, ar covers ar.
        let fa_en_ar = select_packs(&manifest, &["fa", "en", "ar"]);
        assert_eq!(fa_en_ar.pack_ids(), vec!["ar", "en-fa"]);
        assert!(fa_en_ar.uncovered.is_empty());

        // en+es+pt is covered by the single shared en-es-it-pt pack.
        let en_es = select_packs(&manifest, &["en", "es"]);
        assert_eq!(en_es.pack_ids(), vec!["en-es-it-pt"]);

        // en alone: en-fa is the smallest pack that contains en.
        let en = select_packs(&manifest, &["en"]);
        assert_eq!(en.pack_ids(), vec!["en-fa"]);
        let en_fa_size = manifest.pack("en-fa").unwrap().size;
        let en_km_size = manifest.pack("en-km").unwrap().size;
        assert!(en_fa_size <= en_km_size);
    }

    #[test]
    fn resolver_reports_unsupported_languages_without_packs() {
        let manifest = TinyAsrManifest::embedded();
        let selection = select_packs(&manifest, &["fa", "xx"]);
        assert_eq!(selection.pack_ids(), vec!["fa"]);
        assert_eq!(selection.uncovered, vec!["xx"]);

        let empty = select_packs(&manifest, &[]);
        assert!(empty.packs.is_empty());
        assert_eq!(empty.download_size, manifest.kit.size);
        assert_eq!(empty.total_size, 0);

        let unknown = select_packs(&manifest, &["xx", "yy"]);
        assert!(unknown.packs.is_empty());
        assert_eq!(unknown.uncovered, vec!["xx", "yy"]);
    }

    #[test]
    fn every_pack_is_covered_by_the_language_catalog() {
        let manifest = TinyAsrManifest::embedded();
        let all = manifest.all_languages();
        assert!(all.contains(&"fa".to_owned()));
        assert!(all.contains(&"ar".to_owned()));
        assert!(all.contains(&"zh".to_owned()));
        assert!(all.contains(&"en".to_owned()));
        for pack in &manifest.packs {
            let selection = select_packs(
                &manifest,
                &pack
                    .languages
                    .iter()
                    .map(String::as_str)
                    .collect::<Vec<_>>(),
            );
            assert_eq!(selection.uncovered, Vec::<String>::new());
            assert!(
                selection.packs.iter().any(|chosen| chosen.id == pack.id),
                "{} was not selected for its own languages",
                pack.id
            );
            // A pack's language set must not exceed what it takes to cover it.
            assert!(selection.packs.len() <= pack.languages.len());
        }
    }
}
