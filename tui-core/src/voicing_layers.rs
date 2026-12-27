//! 音色 file から mono/poly を読めない plugin（Surge XT）のための、音色名で引く判定表。
//!
//! 表の取得は app が行い、設定ディレクトリへ控える。ここは控えを読むだけで、
//! ネットワークには触れない。

use std::{collections::HashMap, fs, io, path::Path};

use anyhow::{Context, Result};
use cmrt_realtime_play::PatchVoicing;

/// 共有の判定表の控え。設定ディレクトリからの相対パス。
pub const SHARED_RELATIVE_PATH: &str = "voicing/shared.json";
/// 共有の判定表より優先する訂正表の控え。設定ディレクトリからの相対パス。
pub const OVERRIDE_RELATIVE_PATH: &str = "voicing/override.json";

/// 音色名（[`cmrt_patches::normalize_patch_lookup_key`] で揃えた物）から判定を引く表。
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct VoicingCache {
    #[serde(default)]
    pub entries: HashMap<String, PatchVoicing>,
}

impl VoicingCache {
    pub fn get(&self, patch: &str) -> Option<PatchVoicing> {
        self.entries
            .get(&cmrt_patches::normalize_patch_lookup_key(patch))
            .copied()
    }

    /// 判定結果を登録する。内容が変化したときだけ `true` を返す。
    /// `Unknown` は判定できなかったことを意味するのでキャッシュしない。
    pub fn insert(&mut self, patch: &str, voicing: PatchVoicing) -> bool {
        if voicing == PatchVoicing::Unknown {
            return false;
        }
        let key = cmrt_patches::normalize_patch_lookup_key(patch);
        if key.is_empty() {
            return false;
        }
        if self.entries.get(&key) == Some(&voicing) {
            return false;
        }
        self.entries.insert(key, voicing);
        true
    }

    pub fn from_shared_json(text: &str) -> Result<Self> {
        let parsed: Self = serde_json::from_str(text)?;
        let mut normalized = Self::default();
        for (patch, voicing) in parsed.entries {
            if voicing == PatchVoicing::Unknown {
                anyhow::bail!("共有voicing判定にunknownは指定できません: {patch}");
            }
            let key = cmrt_patches::normalize_patch_lookup_key(&patch);
            if key.is_empty() {
                anyhow::bail!("共有voicing判定に空のpatch keyがあります");
            }
            if let Some(previous) = normalized.entries.insert(key.clone(), voicing) {
                if previous != voicing {
                    anyhow::bail!("共有voicing判定の正規化後keyが重複しています: {key}");
                }
            }
        }
        Ok(normalized)
    }

    /// 控えがまだ無ければ空の表。
    fn read_if_present(path: &Path) -> Result<Self> {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error).with_context(|| path.display().to_string()),
        };
        Self::from_shared_json(&text).with_context(|| path.display().to_string())
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct VoicingLayers {
    pub shared: VoicingCache,
    pub override_: VoicingCache,
}

impl VoicingLayers {
    /// 控えを読む。読めない控えは空の表として扱い、理由を返す。
    pub fn load_persisted(config_dir: &Path) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let mut read = |relative: &str| {
            VoicingCache::read_if_present(&config_dir.join(relative)).unwrap_or_else(|error| {
                errors.push(format!("voicing 判定表を読めません: {error:#}"));
                VoicingCache::default()
            })
        };
        let layers = Self {
            shared: read(SHARED_RELATIVE_PATH),
            override_: read(OVERRIDE_RELATIVE_PATH),
        };
        (layers, errors)
    }

    pub fn resolve(&self, user: &VoicingCache, patch: &str) -> Option<PatchVoicing> {
        self.override_
            .get(patch)
            .or_else(|| user.get(patch))
            .or_else(|| self.shared.get(patch))
    }

    /// 配布される表だけで決まる判定。この PC で弾いて得た判定は見ない。
    pub fn published(&self, patch: &str) -> Option<PatchVoicing> {
        self.override_.get(patch).or_else(|| self.shared.get(patch))
    }
}

#[cfg(test)]
mod tests;
