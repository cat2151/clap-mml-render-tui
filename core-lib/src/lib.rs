// DAW の演奏ループが、キャッシュ WAV を「どのスロットへ載せるか」まで指定した
// patch 文字列を組み立てるために使う（`cache_wav_patch_with_slot` / `SLOT_COUNT`）。
// 綴りの単一ソースは play server 側 `core-lib/src/cache_wav.rs` の module doc。
pub use clap_mml_play_server_core::cache_wav;
// Dexed の cartridge を読み、play server が送るのと同じ single voice SysEx を組むために使う。
pub use clap_mml_play_server_core::dx7;
pub use clap_mml_play_server_core::patch_list::{
    collect_patch_listing, collect_patches, to_relative, MergedPatches,
};
pub use clap_mml_play_server_core::pipeline;
pub use clap_mml_play_server_core::pipeline::{
    embedded_patch_ref, ensure_cmrt_dir, ensure_daw_dir, ensure_phrase_dir, mml_str_to_smf_bytes,
    mml_to_smf_bytes, play_samples, write_wav,
};
pub use clap_mml_play_server_core::surge_fx_preset;
pub use clap_mml_play_server_core::surge_fx_source;
pub use clap_mml_play_server_core::EffectPlugins;
pub use clap_mml_play_server_core::PatchVoicing as AdapterPatchVoicing;
pub use clap_mml_play_server_core::{
    apply_minimal_surge_data_home, parse_cartridge_patch_path, parse_dx7_cartridge,
    prepare_clap_patch_state, SURGE_XT_PLUGIN_ID,
};
pub use clap_mml_play_server_core::{
    builtin_effect_plugins, effect_chain_spec_from_embedded_json, embedded_json_has_effect_chain,
    AudioEffectCatalog, AudioEffectPluginInfo, AudioEffectPreset, EffectChainSpec, EffectStageSpec,
    EFFECT_CHAIN_JSON_KEY, EFFECT_STAGE_BYPASS_JSON_KEY,
};
pub use clap_mml_play_server_core::{lexical_absolute, midi, patch_list, CoreConfig, PatchBase};
pub use clap_mml_play_server_core::{load_entry, select_descriptor, PluginEntry, RealtimeRenderer};
pub use clap_mml_play_server_core::{
    patch_lookup_candidates, patch_sort_metadata, plugin_voicing_source, AudioPatch,
    AudioPluginCatalog, AudioPluginInfo, PatchRef, PatchSortMetadata, PatchVoicingHint, PluginKey,
    PluginVoicingSource, RouteError,
};
pub use clap_mml_play_server_core::{set_log_sink, LogSink};
// catalog 構築が、CC1 の接続先を音色から読む。
pub use clap_mml_play_server_core::{
    ensure_default_vaporizer2_mod_wheel, h2p_product_of, AltitudeState, ApricotState, Cc1Reach,
    H2pPatch, SixSinesPatch, VvpPatch, ALTITUDE_STATE_VERSION, APRICOT_STATE_VERSION,
    H2P_VERIFIED_VERSION, SIX_SINES_VERIFIED_VERSION, VAPORIZER2_VERIFIED_VERSION,
};
// MML 先頭 JSON の音色キーと、patch 文字列（wire）と表示名の変換。解釈系は play server 側だけに置く。
pub use clap_mml_play_server_core::{
    parse_patch_wire, patch_display_from_embedded_json, patch_from_embedded_json, patch_stem,
    patch_tag_of, split_display, wire_from_display, PATCH_FILTER_QUERY_JSON_KEY, PATCH_JSON_KEY,
};
// catalog 構築の前に、ディスクに無い音色（plugin 埋め込みの factory 音色）を取得する。
pub use clap_mml_play_server_core::{prepare_downloaded_patches, PatchDownload};
// catalog 構築が `.sfz` の sample 総容量を記録し、重い patch を先読みから外すために使う。
pub use clap_mml_play_server_core::{
    is_sfz_patch_path, sfz_files_without_cc1, sfz_sample_weight, SfzSampleWeight,
};
// catalog 構築が、鍵ごとに別の音を割り当てた kit を patch select で見分けられるよう記録する。
pub use clap_mml_play_server_core::{
    floe_note_assignments, floe_preset_is_percussion, is_floe_preset_path, sfz_is_drum_kit,
    sfz_note_assignments, sfz_one_shot_notes, DrumKitNote,
};

use mmlabc_to_smf::mml_preprocessor;
use std::borrow::Cow;

const PATCH_DIR_PREFIXES: [&str; 2] = ["patches_factory", "patches_3rdparty"];

mod cache_dirs;
mod core_config;

pub use cache_dirs::{
    cache_plugin_namespace, ensure_daw_cache_dir, ensure_notepad_cache_dir,
    init_cache_plugin_namespace, migrate_legacy_caches, DEFAULT_CACHE_PLUGIN_NAMESPACE,
};
pub use core_config::{core_config_for_plugin, core_config_from_config};

/// MML 先頭 JSON の音色（wire）のパス部分を解決済みのパス
/// （`patches_factory` 等のプレフィックス補完込み）に書き換えた MML を返す。タグは残す。
/// play server など JSON 込み MML を受け取る外部プロセスへ渡す前の正規化に使う。
/// 他のキー（effect chain など）はそのまま残す。旧キー・旧形式の音色は書き換えず、受け取った側のエラーに任せる。
pub fn mml_with_resolved_embedded_patch<'a>(mml: &'a str, cfg: &CoreConfig) -> Cow<'a, str> {
    let preprocessed = mml_preprocessor::extract_embedded_json(mml);
    let Some(embedded_json) = preprocessed.embedded_json.as_deref() else {
        return Cow::Borrowed(mml);
    };
    let Ok(mut value) = serde_json::from_str::<serde_json::Value>(embedded_json) else {
        return Cow::Borrowed(mml);
    };
    let Some(resolved_wire) = resolve_patch_wire_from_json(&value, cfg) else {
        return Cow::Borrowed(mml);
    };
    let Some(object) = value.as_object_mut() else {
        return Cow::Borrowed(mml);
    };
    object.insert(
        PATCH_JSON_KEY.to_string(),
        serde_json::Value::String(resolved_wire),
    );
    match serde_json::to_string(&value) {
        Ok(json) => Cow::Owned(format!("{json}{}", preprocessed.remaining_mml)),
        Err(_) => Cow::Borrowed(mml),
    }
}

/// 先頭 JSON の音色 wire を、パス部分だけ `cfg.patch_base` の表記へ直した wire にする。
fn resolve_patch_wire_from_json(value: &serde_json::Value, cfg: &CoreConfig) -> Option<String> {
    let wire = parse_patch_wire(patch_from_embedded_json(value).ok()??).ok()?;
    let resolved_patch = extract_patch_path(wire.path, cfg);
    Some(wire.with_path(&patch_value_for_core_embedded_json(&resolved_patch, cfg)))
}

fn patch_value_for_core_embedded_json(resolved_patch: &str, cfg: &CoreConfig) -> String {
    let resolved_path = std::path::Path::new(resolved_patch);
    match &cfg.patch_base {
        PatchBase::Shared(base) => resolved_path
            .strip_prefix(std::path::Path::new(base))
            .map(|relative_path| relative_path.to_string_lossy().into_owned())
            .unwrap_or_else(|_| resolved_patch.to_string()),
        base => base.display(resolved_path),
    }
}

/// タグを剥がした音色パスを、`cfg.patch_base` の配下のパスへ解決する。
///
/// 相対パスで `cfg.patch_base` があればその配下のパスに変換し、無ければそのまま返す。
fn extract_patch_path(rel: &str, cfg: &CoreConfig) -> String {
    let rel_path = normalize_patch_path(rel);

    match &cfg.patch_base {
        PatchBase::Shared(base) => {
            let abs = resolve_patch_path_from_base(std::path::Path::new(base), &rel_path);
            abs.to_string_lossy().into_owned()
        }
        base => base.resolve(&rel_path.to_string_lossy()),
    }
}

fn normalize_patch_path(rel: &str) -> std::path::PathBuf {
    std::path::Path::new(rel).components().collect()
}

fn resolve_patch_path_from_base(
    base: &std::path::Path,
    rel_path: &std::path::Path,
) -> std::path::PathBuf {
    let abs = base.join(rel_path);
    if abs.exists() {
        return abs;
    }

    if rel_path.components().next().is_none() {
        return abs;
    }
    if rel_path
        .components()
        .next()
        .and_then(|component| component.as_os_str().to_str())
        .is_some_and(|first| {
            PATCH_DIR_PREFIXES
                .iter()
                .any(|prefix| first.eq_ignore_ascii_case(prefix))
        })
    {
        return abs;
    }

    for prefix in PATCH_DIR_PREFIXES {
        let candidate = base.join(prefix).join(rel_path);
        if candidate.exists() {
            return candidate;
        }
    }

    abs
}

#[cfg(test)]
mod tests;
