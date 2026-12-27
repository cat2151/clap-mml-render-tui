//! パッチ一覧のバックグラウンド読み込み状態（画面横断で共有）。
//!
//! 起動時の同期I/Oによる遅延を避けるため、永続cacheは別スレッドで読む。
//! その途中経過を notepad（音色選択）と keyboard（patch catalog）の双方が読むため、
//! 状態型だけをここに置く。スレッドの起動は所有者（app）が行う。

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use cmrt_patches::{PatchRoleIndex, PatchRoleInput};

use crate::patch_catalog_cache::cc1;
use crate::patch_plugins::{CatalogPlugin, PatchPlugins};

mod known_mono;

/// catalog構築時に同じpatchを2回loadして得た計測結果。
///
/// 画面が主に使うのは2回目の所要時間。各回のerrorもcacheへ残し、初回だけ失敗した
/// 一時的な問題と、2回目も失敗した音色を後から区別できるようにする。
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct PatchLoadMeasurement {
    pub second_load_ms: Option<u64>,
    pub first_load_error: Option<String>,
    pub second_load_error: Option<String>,
    /// `.sfz` が参照する sample の数（重複除外、欠損を含む）。`.sfz` 以外と集計失敗は `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfz_sample_files: Option<u32>,
    /// `.sfz` が参照する、存在する sample の総バイト数。`.sfz` 以外と集計失敗は `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sfz_sample_bytes: Option<u64>,
    /// 鍵ごとに別の音を割り当てた kit（drum kit・効果音 kit）か。`.sfz` と Floe preset だけを判定する。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drum_kit: bool,
    /// kit の全 note-on 割当。None は旧 cache/抽出失敗、Some([]) は取得済みで割当なし。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drum_kit_notes: Option<Vec<u8>>,
    /// `drum_kit_notes` のうち、音源定義から名前を得られた note と表示名。note の昇順。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drum_kit_note_names: Vec<(u8, String)>,
    /// `drum_kit_notes` のうち、note off を無視して鳴りきる（`.sfz` の `loop_mode=one_shot`）note。
    /// 昇順。Floe preset と抽出失敗は空。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drum_kit_one_shot_notes: Vec<u8>,
}

/// これ以上の sample 総容量を持つ `.sfz` は、offline render の全量ロードが数秒を超える。
pub const HEAVY_OFFLINE_LOAD_BYTES: u64 = 64_000_000;

impl PatchLoadMeasurement {
    /// offline render で sample の全量ロードが重い patch か。総容量が不明なら重くない扱い。
    pub fn is_heavy_offline_load(&self) -> bool {
        self.sfz_sample_bytes
            .is_some_and(|bytes| bytes >= HEAVY_OFFLINE_LOAD_BYTES)
    }
}

/// file cacheから復元した、画面横断のpatch catalog一式。
#[derive(Clone)]
pub struct PatchCatalogSnapshot {
    pairs: Vec<(String, String)>,
    audio_patches: Vec<cmrt_core::AudioPatch>,
    plugins: PatchPlugins,
    patch_roles: PatchRoleIndex,
    /// `patch_roles` を作ったときのユーザー正規表現。画面側が索引の世代を見分けるのに使う。
    role_presets: Vec<(String, String)>,
    catalog_notes: Vec<String>,
    load_measurements: BTreeMap<String, PatchLoadMeasurement>,
    /// 単音と分かっている音色の index と、lead へ移す印を付ける前の category。
    known_mono: BTreeMap<usize, Option<String>>,
    cc1_observations: Arc<BTreeMap<cmrt_core::PluginKey, BTreeMap<String, cc1::Record>>>,
    cc1_pitch_change_patches: Arc<BTreeSet<String>>,
}

impl PatchCatalogSnapshot {
    pub fn new(
        pairs: Vec<(String, String)>,
        audio_patches: Vec<cmrt_core::AudioPatch>,
        plugins: Vec<CatalogPlugin>,
        catalog_notes: Vec<String>,
        load_measurements: BTreeMap<String, PatchLoadMeasurement>,
    ) -> Self {
        let mut snapshot = Self::unclassified(
            pairs,
            audio_patches,
            plugins,
            catalog_notes,
            load_measurements,
        );
        snapshot.rebuild_patch_roles(&[]);
        snapshot
    }

    /// 分類索引が空のまま作る。[`Self::rebuild_patch_roles`] を呼ぶまで分類は引けない。
    pub(crate) fn unclassified(
        pairs: Vec<(String, String)>,
        audio_patches: Vec<cmrt_core::AudioPatch>,
        plugins: Vec<CatalogPlugin>,
        catalog_notes: Vec<String>,
        load_measurements: BTreeMap<String, PatchLoadMeasurement>,
    ) -> Self {
        Self {
            pairs,
            audio_patches,
            plugins: PatchPlugins::from_catalog(plugins),
            patch_roles: PatchRoleIndex::default(),
            role_presets: Vec::new(),
            catalog_notes,
            load_measurements,
            known_mono: BTreeMap::new(),
            cc1_observations: Arc::default(),
            cc1_pitch_change_patches: Arc::default(),
        }
    }

    pub fn pairs(&self) -> &[(String, String)] {
        &self.pairs
    }

    pub fn patch_plugins(&self) -> &PatchPlugins {
        &self.plugins
    }

    pub fn patch_roles(&self) -> &PatchRoleIndex {
        &self.patch_roles
    }

    /// `patch_roles()` の構築に使ったユーザー正規表現（`(role, pattern)`）。
    pub fn role_presets(&self) -> &[(String, String)] {
        &self.role_presets
    }

    /// Roleへ追加したユーザー正規表現を含め、TUI共有の分類索引を作り直す。
    /// 単音と分かっている chord の音色（[`Self::set_known_mono`]）は lead へ入れる。
    pub fn rebuild_patch_roles(&mut self, user_presets: &[(String, String)]) {
        self.remark_monophonic(user_presets);
        self.patch_roles = PatchRoleIndex::build(
            (0..self.pairs.len()).map(|index| self.role_input(index)),
            user_presets,
        );
        self.role_presets = user_presets.to_vec();
    }

    fn role_input(&self, index: usize) -> PatchRoleInput<'_> {
        let (display, normalized_display) = &self.pairs[index];
        let patch = self.audio_patches.get(index);
        PatchRoleInput {
            display,
            normalized_display,
            selector_category: patch.and_then(|patch| patch.selector_category.as_deref()),
            plugin: patch
                .and_then(|patch| self.plugins.audio_info_for_ref(&patch.reference).ok())
                .map(|plugin| plugin.name.as_str()),
        }
    }

    /// 表示名以外の根拠（実測など）で決めた category で、`index` の音色の category を上書きする。
    /// 分類索引は変わらないので、呼んだ後に [`Self::rebuild_patch_roles`] で作り直すこと。
    pub fn set_selector_category(&mut self, index: usize, category: &str) {
        if let Some(patch) = self.audio_patches.get_mut(index) {
            patch.selector_category = Some(category.to_string());
        }
        if let Some(unmarked) = self.known_mono.get_mut(&index) {
            *unmarked = Some(category.to_string());
        }
    }

    /// server shared coreが解釈済みの、plugin key付きpatch情報。
    pub fn audio_patches(&self) -> &[cmrt_core::AudioPatch] {
        &self.audio_patches
    }

    pub(crate) fn restore_cc1(&mut self, cache: cc1::Cache) {
        let mut records = BTreeMap::<_, BTreeMap<_, _>>::new();
        for record in cache.records {
            records
                .entry(record.patch.plugin.clone())
                .or_default()
                .insert(record.patch.display.clone(), record);
        }
        if records.values().map(BTreeMap::len).sum::<usize>() != self.audio_patches.len()
            || self.audio_patches.iter().any(|patch| {
                records
                    .get(&patch.reference.plugin)
                    .is_none_or(|group| !group.contains_key(&patch.reference.display))
            })
        {
            self.catalog_notes
                .push("CC1 cache の音色一覧が catalog と一致しません".into());
            return;
        }
        self.cc1_observations = Arc::new(records);
        self.cc1_pitch_change_patches = Arc::new(
            self.audio_patches
                .iter()
                .filter(|patch| {
                    self.cc1_assessment(&patch.reference)
                        .is_some_and(|record| record.pitch_change_likely)
                        && self
                            .plugins
                            .patch_ref(&patch.reference.display)
                            .is_ok_and(|routed| routed == patch.reference)
                })
                .map(|patch| patch.reference.display.clone())
                .collect(),
        );
    }

    /// TUI が保持する音色表示名で、CC1 による音高変化が判定された音色を引く。
    pub fn cc1_pitch_change_patches(&self) -> &Arc<BTreeSet<String>> {
        &self.cc1_pitch_change_patches
    }

    pub fn cc1_assessment(&self, patch: &cmrt_core::PatchRef) -> Option<&cc1::Record> {
        self.cc1_observations
            .get(&patch.plugin)?
            .get(&patch.display)
    }

    pub fn cc1_observation(&self, patch: &cmrt_core::PatchRef) -> Option<&cc1::Observation> {
        self.cc1_assessment(patch).map(|record| &record.observation)
    }

    pub fn catalog_notes(&self) -> &[String] {
        &self.catalog_notes
    }

    pub fn load_measurements(&self) -> &BTreeMap<String, PatchLoadMeasurement> {
        &self.load_measurements
    }

    pub fn catalog_plugins(&self) -> &[CatalogPlugin] {
        self.plugins.plugins()
    }

    /// catalog metadataを必要としない画面テスト向け。
    pub fn from_pairs(pairs: Vec<(String, String)>) -> Self {
        Self::new(
            pairs,
            Vec::new(),
            vec![CatalogPlugin {
                name: String::new(),
                plugin_path: String::new(),
                plugin_id: None,
                base: cmrt_runtime::PatchBase::None,
                dirs: Vec::new(),
                resolved_patches: None,
                source_notices: Vec::new(),
            }],
            Vec::new(),
            BTreeMap::new(),
        )
    }
}

/// バックグラウンドpatch cache読み込みの状態。
#[derive(Clone)]
pub enum PatchLoadState {
    Loading,
    Ready(Arc<PatchCatalogSnapshot>),
    Err(String),
}

impl PatchLoadState {
    pub fn ready(pairs: Vec<(String, String)>) -> Self {
        Self::Ready(Arc::new(PatchCatalogSnapshot::from_pairs(pairs)))
    }
}

#[cfg(test)]
mod tests;
