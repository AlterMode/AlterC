// SPDX-License-Identifier: AGPL-3.0-or-later
//! Separate optional text-to-speech catalog (آوا / tiny-ava v2). Recognition
//! is TinyASR-only; TTS has its own manifest with pinned revisions, exact
//! dependencies and SHA-256 checksums.

use serde::{Deserialize, Serialize};

pub const TTS_MANIFEST_JSON: &str = include_str!("tts_manifest.json");

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TtsFile {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TtsManifest {
    pub schema_version: u32,
    pub model_id: String,
    pub title: String,
    pub license: String,
    pub attribution: String,
    pub code_repo: String,
    pub code_commit: String,
    pub weights_repo: String,
    pub weights_revision: String,
    pub deps: Vec<String>,
    pub files: Vec<TtsFile>,
}

impl TtsManifest {
    pub fn embedded() -> Self {
        serde_json::from_str(TTS_MANIFEST_JSON).expect("embedded TTS manifest is valid JSON")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tts_manifest_is_pinned_and_checksummed() {
        let manifest = TtsManifest::embedded();
        assert_eq!(manifest.schema_version, 1);
        assert_eq!(manifest.model_id, "tiny-ava");
        assert!(manifest.license.contains("Apache-2.0"));
        assert!(manifest.license.contains("CC BY 4.0"));
        assert_eq!(manifest.code_commit.len(), 40);
        assert_eq!(manifest.weights_revision.len(), 40);
        assert!(manifest.files.len() >= 6);
        assert!(
            manifest
                .files
                .iter()
                .all(|file| file.size > 0 && file.sha256.len() == 64)
        );
        assert!(manifest.deps.iter().all(|dep| dep.contains("==")));
        let worker = include_str!("../../../scripts/voice_worker.py");
        assert!(!worker.contains("transcribe"));
        for file in &manifest.files {
            assert!(
                worker.contains(&file.sha256),
                "voice_worker.py is missing sha256 for {}",
                file.name
            );
            assert!(
                file.url.contains(&manifest.code_commit)
                    || file.url.contains(&manifest.weights_revision)
            );
        }
    }
}
