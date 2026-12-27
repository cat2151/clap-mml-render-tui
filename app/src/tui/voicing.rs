use cmrt_tui_core::patch_load::PatchLoadState;
use cmrt_tui_core::patch_plugins::{CatalogPlugin, PatchPlugins};
use std::sync::{Arc, Mutex};

use crate::config::Config;
use crate::history::VoicingCache;
use crate::realtime_play::PatchVoicing;
use crate::voicing_sources::{VoicingLayers, VoicingSourceRefresh};

mod catalog_voicings;

pub(in crate::tui) use catalog_voicings::CatalogVoicings;

/// patch の mono/poly をどう決めるか。使用中プラグインで切り替わる。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::tui) enum VoicingPolicy {
    /// Surge XT: 共有 JSON・ユーザー判定・override の層から引く。
    /// 未判定の patch は `None`（＝和音向きとはみなさない）。
    Sources,
    /// mono/poly を patch 単位で判定する手段が無いプラグイン: すべて poly とみなす。
    ///
    /// Dexed がこれに当たる。Dexed の mono/poly は `MonoMode` ＝ **instance の設定**
    /// であって cartridge program の属性ではなく、その既定値が POLY であることは
    /// play-server 側の実プラグインテスト
    /// （`dexed_mono_mode_stays_poly_for_every_program`）で固定してある。
    ///
    /// 実行時 probe も使えない。probe は CLAP note event の `note_id` に対する
    /// NOTE_END を数える方式で、note dialect が MIDI のみのプラグインでは
    /// NOTE_END が返らないため「mono」と「測れなかった」を区別できない。
    ///
    /// 判定手段が無いまま `None` を返すと、和音行の候補が必ず 0 件になって
    /// 画面ごと使えなくなる。poly と外した場合の実害（和音行で単音の音色が鳴る）
    /// のほうが軽いので、poly 側へ倒す。
    AssumePoly,
    /// server adapterがcatalog構築時に返す判定を使う。
    CatalogMetadata,
}

impl VoicingPolicy {
    pub(in crate::tui) fn for_plugin(plugin: &CatalogPlugin) -> Self {
        match cmrt_core::plugin_voicing_source(plugin.plugin_id.as_deref(), &plugin.plugin_path) {
            cmrt_core::PluginVoicingSource::ExternalLookup => Self::Sources,
            cmrt_core::PluginVoicingSource::CatalogMetadata => Self::CatalogMetadata,
            cmrt_core::PluginVoicingSource::AssumePoly => Self::AssumePoly,
        }
    }

    /// 診断表示（`cmrt patch-roles`）用の説明。
    pub(in crate::tui) fn label(self) -> &'static str {
        match self {
            Self::Sources => "Sources（共有 JSON / ユーザー判定 / override から引く）",
            Self::AssumePoly => "AssumePoly（判定手段が無いので全 patch を poly とみなす）",
            Self::CatalogMetadata => "CatalogMetadata（server adapterの判定を使う）",
        }
    }
}

/// patch ごとの voicing 判定方針。
///
/// カタログに複数プラグインの音色が並ぶと [`VoicingPolicy`] は 1 つでは足りない。
/// Surge の patch は [`VoicingPolicy::Sources`]、cartridge の patch は
/// [`VoicingPolicy::AssumePoly`] を**同時に**使う必要がある。
pub(in crate::tui) struct VoicingPolicies {
    plugins: PatchPlugins,
    patch_load_state: Option<Arc<Mutex<PatchLoadState>>>,
}

impl VoicingPolicies {
    pub(in crate::tui) fn with_patch_load_state(
        cfg: &Config,
        patch_load_state: Arc<Mutex<PatchLoadState>>,
    ) -> Self {
        Self {
            plugins: fallback_plugins(cfg),
            patch_load_state: Some(patch_load_state),
        }
    }

    /// 読み込み済みの一覧が無い診断・テスト用。
    pub(in crate::tui) fn from_catalog(plugins: Vec<CatalogPlugin>) -> Self {
        Self {
            plugins: PatchPlugins::from_catalog(plugins),
            patch_load_state: None,
        }
    }

    /// 判定方針と、その判定に使うプラグイン。
    ///
    /// [`VoicingPolicy::CatalogMetadata`] はdisplay文字列を実ファイルへ戻す基点が要るので、
    /// 方針だけでは足りない。
    fn plugin_for_patch(&self, patch: &str) -> Option<CatalogPlugin> {
        if let Some(state) = &self.patch_load_state {
            let state = state.lock().unwrap();
            if let PatchLoadState::Ready(snapshot) = &*state {
                return snapshot.patch_plugins().for_patch(patch).ok().cloned();
            }
        }
        self.plugins.for_patch(patch).ok().cloned()
    }
}

/// keyboard / grid sequencer の voicing（patch ごとの mono/poly 判定）解決に必要な状態一式。
///
/// 判定結果キャッシュ（`cache`）・解決レイヤ（`layers`）・バックグラウンド更新
/// ハンドル（`source_refresh`）をまとめて保持する。これらは voicing 解決で
/// 常に一緒に使われるため、所有を1型へ集約する。
pub(in crate::tui) struct VoicingState {
    pub(in crate::tui) cache: VoicingCache,
    pub(in crate::tui) layers: VoicingLayers,
    pub(in crate::tui) source_refresh: VoicingSourceRefresh,
    policies: VoicingPolicies,
    catalog: CatalogVoicings,
}

impl VoicingState {
    pub(in crate::tui) fn new(
        cache: VoicingCache,
        layers: VoicingLayers,
        source_refresh: VoicingSourceRefresh,
        policies: VoicingPolicies,
    ) -> Self {
        Self::with_catalog_voicings(
            cache,
            layers,
            source_refresh,
            policies,
            CatalogVoicings::default(),
        )
    }

    /// memoを外から渡す形。file cache workerが復元したmemoを共有するために要る。
    pub(in crate::tui) fn with_catalog_voicings(
        cache: VoicingCache,
        layers: VoicingLayers,
        source_refresh: VoicingSourceRefresh,
        policies: VoicingPolicies,
        catalog: CatalogVoicings,
    ) -> Self {
        Self {
            cache,
            layers,
            source_refresh,
            policies,
            catalog,
        }
    }

    /// patch の mono/poly を決める。画面側（keyboard / grid sequencer）の
    /// `*VoicingLookup` はどちらもこれ 1 本を呼ぶ。
    pub(in crate::tui) fn resolve(&self, patch: &str) -> Option<PatchVoicing> {
        let plugin = self.policies.plugin_for_patch(patch)?;
        let policy = VoicingPolicy::for_plugin(&plugin);
        match policy {
            VoicingPolicy::Sources => self.layers.resolve(&self.cache, patch),
            VoicingPolicy::AssumePoly => Some(PatchVoicing::Poly),
            VoicingPolicy::CatalogMetadata => self.catalog.voicing(&plugin, patch),
        }
    }

    /// 音色一覧の分類と同じ材料で、単音と分かっているか。この PC で弾いて得た判定は見ない。
    pub(in crate::tui) fn is_known_mono(&self, patch: &str) -> bool {
        let Some(plugin) = self.policies.plugin_for_patch(patch) else {
            return false;
        };
        let voicing = match VoicingPolicy::for_plugin(&plugin) {
            VoicingPolicy::Sources => self.layers.published(patch),
            VoicingPolicy::AssumePoly => None,
            VoicingPolicy::CatalogMetadata => self.catalog.voicing(&plugin, patch),
        };
        voicing == Some(PatchVoicing::Mono)
    }

    /// adapterがcatalog metadataを提供するpatchを先読みする。
    pub(in crate::tui) fn prefetch_catalog_voicings(&self, pairs: &[(String, String)]) -> usize {
        self.catalog.prefetch(&self.policies.plugins, pairs)
    }
}

fn fallback_plugins(cfg: &Config) -> PatchPlugins {
    let dirs = cmrt_runtime::configured_patch_dirs(cfg);
    PatchPlugins::from_catalog(vec![CatalogPlugin {
        name: cmrt_runtime::PRIMARY_PLUGIN_PROFILE_NAME.to_string(),
        plugin_path: cfg.plugin_path.clone(),
        plugin_id: cfg.plugin_id.clone(),
        base: cmrt_runtime::PatchBase::shared(&dirs),
        dirs,
        resolved_patches: None,
        source_notices: Vec::new(),
    }])
}

#[cfg(test)]
mod tests;
