//! 明示的CLIで構築し、TUIからは読み取り専用で使うpatch catalog cache。
//!
//! 時間のかかる計測は計測データ（`measurement_store`）に 1 行ずつ貯め、無い行だけを測る。
//! `portable/` と統合 catalog は、毎回その計測データと今の走査結果から書き直す。

use std::path::PathBuf;

use anyhow::{Context, Result};
use cmrt_runtime::{CatalogPlugin, Config, SkippedCatalogPlugin};
use cmrt_tui_core::patch_load::PatchLoadMeasurement;
use cmrt_tui_core::voicing_layers::VoicingLayers;

use measurements::collect_patch_load_measurements;
#[cfg(test)]
use measurements::{estimate_eta, format_eta, measure_patch_loads};

mod cache_writer;
mod catalog_rows;
mod drum_kits;
mod effect_parameters;
mod local_measurer;
mod measurement_reuse;
mod measurement_store;
mod measurements;
mod patch_metadata;
mod portable;
mod progress;
mod sfz_weights;
mod source_cache;

use cache_writer::{replace_file, write_cache};
use cmrt_tui_core::patch_catalog_cache::{catalog_notes, collect_patch_voicings};
pub use measurement_store::MeasurementKind;
use patch_metadata::describe_patches;
pub use portable::export::{
    default_config_block as export_portable_config_block, export_portable,
    export_portable_if_configured, ExportSummary,
};
pub use progress::report as report_progress;

use cmrt_catalog_portable as portable_import;
pub use cmrt_catalog_portable::Prepared;
pub use cmrt_tui_core::patch_catalog_cache::{load_from, LoadedPatchCatalogCache};
use cmrt_tui_core::patch_catalog_cache::{
    CacheFile, CachedPatch, CachedPlugin, CACHE_FORMAT_VERSION, CACHE_RELATIVE_PATH,
};

pub const BUILD_COMMAND: &str = "cmrt build-patch-catalog-cache";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildSummary {
    pub path: PathBuf,
    pub source_path: PathBuf,
    pub patch_count: usize,
    pub plugin_names: Vec<String>,
    pub catalog_voicing_count: usize,
    pub catalog_unknown_count: usize,
    /// load 時間を持つ行の数。今回測ったかどうかは問わない。
    pub timed_load_count: usize,
    pub reused_load_count: usize,
    pub first_load_failure_count: usize,
    pub second_load_failure_count: usize,
}

/// 構築が読み書きする置き場。
struct BuildPaths {
    catalog: PathBuf,
    sources: PathBuf,
    measurements: PathBuf,
    portable: PathBuf,
}

/// tests が thread ごとの app dir を差し込めるよう、tui-core 側でなく app の config dir を使う。
pub fn cache_file_path() -> Option<PathBuf> {
    crate::config::config_app_dir().map(|dir| dir.join(CACHE_RELATIVE_PATH))
}

/// `remeasure` の種類は計測データを消し、`portable/` からも取り込まずに全行を測る。
pub fn build_and_save(cfg: &Config, remeasure: &[MeasurementKind]) -> Result<BuildSummary> {
    if cfg.plugin_path.trim().is_empty() {
        anyhow::bail!("plugin_pathが空のためpatch catalog cacheを構築できません");
    }
    let paths = BuildPaths {
        catalog: cache_file_path().context("patch catalog cacheの保存先を取得できません")?,
        sources: source_cache::cache_file_path()
            .context("catalog source cacheの保存先を取得できません")?,
        measurements: measurement_store::dir().context("計測データの置き場を取得できません")?,
        portable: portable::dir().context("portable/ の置き場を取得できません")?,
    };
    if cmrt_core::builtin_effect_plugins().iter().any(|plugin| {
        plugin.plugin_id == cmrt_core::surge_fx_preset::SURGE_FX_PLUGIN_ID
            && std::path::Path::new(&plugin.plugin_path).is_file()
    }) {
        progress::run("Surge XT Effects parameter cache を保存", || {
            effect_parameters::build_and_save(
                &crate::config::config_app_dir().context("アプリ保存先を取得できません")?,
            )
        })?;
    }
    let (plugins, skipped) = progress::run("plugin ごとの音色 source を探索", || {
        Ok(cmrt_runtime::catalog_plugins_detailed_with_progress(
            cfg,
            |name| report_progress(format!("  {name}: 音色 source を探索します…")),
        ))
    })?;
    let effects = progress::run("effect plugin の preset 一覧を走査", || {
        Ok(cmrt_core::AudioEffectCatalog::discover())
    })?;
    build_catalog(cfg, &paths, remeasure, plugins, &skipped, &effects)
}

fn build_catalog(
    cfg: &Config,
    paths: &BuildPaths,
    remeasure: &[MeasurementKind],
    plugins: Vec<CatalogPlugin>,
    skipped: &[SkippedCatalogPlugin],
    effects: &cmrt_core::AudioEffectCatalog,
) -> Result<BuildSummary> {
    let path = &paths.catalog;
    // scanが終わった時点でserver用の小さい結果を確定する。後続の全patch load計測が
    // 失敗しても、次のserver起動で同じcatalog scanを繰り返させない。
    progress::run(
        &format!("音色 source cache を保存: {}", paths.sources.display()),
        || source_cache::write(&paths.sources, &plugins),
    )?;
    let listing = progress::run(
        "plugin ごとの音色一覧を収集・重複整理",
        || {
            cmrt_tui_core::patches::collect_patch_listing_from_catalog_with_progress(
                &plugins,
                |plugin, dir| {
                    let source = dir.map_or_else(
                        || {
                            format!(
                                "解決済み一覧 {}件",
                                plugin.resolved_patches.as_ref().map_or(0, Vec::len)
                            )
                        },
                        str::to_string,
                    );
                    report_progress(format!("  {}: 音色一覧を収集します: {source}", plugin.name));
                },
            )
        },
    )?;
    let pairs = listing.pairs;
    let mut audio_patches = progress::run(
        &format!("音色 {}件の分類情報を作成", pairs.len()),
        || describe_patches(&plugins, &pairs),
    )?;
    for audio in &mut audio_patches {
        audio.merged = listing.merged.get(&audio.reference.display).cloned();
    }
    let patch_voicings = progress::run("音色の mono/poly 情報を集計", || {
        Ok(collect_patch_voicings(&plugins, &audio_patches))
    })?;
    let catalog_unknown_count = patch_voicings
        .values()
        .filter(|voicing| **voicing == cmrt_realtime_play::PatchVoicing::Unknown)
        .count();
    let portable = progress::run(
        &format!("portable/ の計測結果を読む: {}", paths.portable.display()),
        || Ok(portable::read_measurements(&paths.portable)),
    )?;
    let patch_plugins = cmrt_tui_core::patch_plugins::PatchPlugins::from_catalog(plugins.clone());
    let libraries = progress::run(
        "CC1 の判定を引き当てるため plugin の version を読む",
        || {
            Ok(cc1::Libraries::open(
                &patch_plugins,
                audio_patches.iter().map(|audio| &audio.reference),
            ))
        },
    )?;
    let plugin_ids = catalog_rows::plugin_ids(&plugins);
    let wanted = catalog_rows::wanted(&audio_patches, &plugin_ids, &libraries)?;
    let mut measurer = local_measurer::LocalMeasurer {
        cfg,
        plugins: &plugins,
        search_values: pairs
            .iter()
            .map(|(display, search)| (display.as_str(), search.as_str()))
            .collect(),
        refs: audio_patches
            .iter()
            .map(|audio| (audio.reference.display.as_str(), &audio.reference))
            .collect(),
        libraries: &libraries,
        drum_kit_failures: Vec::new(),
    };
    let mut measured = measurement_reuse::run(
        &paths.measurements,
        portable,
        &wanted,
        remeasure,
        &mut measurer,
    )?;
    let drum_kit_failures = measurer.drum_kit_failures;
    let reused_load_count = measured.load.from_store + measured.load.imported;
    let (patches, records) = progress::run("catalog の保存データを組み立て", || {
        catalog_rows::assemble(audio_patches, &plugin_ids, &libraries, &mut measured)
    })?;
    let count = |has: fn(&PatchLoadMeasurement) -> bool| {
        patches
            .iter()
            .filter(|patch| has(&patch.measurement))
            .count()
    };
    let timed_load_count = count(|m| m.second_load_ms.is_some());
    let first_load_failure_count = count(|m| m.first_load_error.is_some());
    let second_load_failure_count = count(|m| m.second_load_error.is_some());
    let mut catalog_notes = catalog_notes(&plugins, skipped);
    catalog_notes.extend(drum_kit_failures);
    let cache = CacheFile {
        format_version: CACHE_FORMAT_VERSION,
        patches,
        plugins: plugins.iter().map(CachedPlugin::from).collect(),
        patch_voicings,
        catalog_notes,
    };
    let cc1_cache = cmrt_tui_core::patch_catalog_cache::cc1::Cache {
        format_version: cmrt_tui_core::patch_catalog_cache::cc1::FORMAT_VERSION,
        records,
    };
    progress::run(
        &format!("patch catalog cache を保存: {}", path.display()),
        || write_cache(path, &cache),
    )?;
    progress::run("CC1 判定を cc1.json に保存", || {
        cc1::write(path, &cc1_cache)
    })?;
    progress::run(
        &format!(
            "plugin ごとの同梱/手動導入 file を保存: {}",
            paths.portable.display()
        ),
        || {
            // Surge XT Effects が無い PC では構築が書かないので、無ければ portable/ にも入れない。
            let surge_fx_layouts =
                std::fs::read(path.with_file_name(portable_import::SURGE_FX_LAYOUTS_FILE)).ok();
            portable::write(
                &paths.portable,
                &cache,
                &cc1_cache,
                effects,
                surge_fx_layouts,
            )
        },
    )?;
    print_sfz_distribution(&cache);
    Ok(BuildSummary {
        path: path.clone(),
        source_path: paths.sources.clone(),
        patch_count: cache.patches.len(),
        plugin_names: plugins.into_iter().map(|plugin| plugin.name).collect(),
        catalog_voicing_count: cache.patch_voicings.len(),
        catalog_unknown_count,
        timed_load_count,
        reused_load_count,
        first_load_failure_count,
        second_load_failure_count,
    })
}

fn print_sfz_distribution(cache: &CacheFile) {
    let measurements: std::collections::BTreeMap<String, PatchLoadMeasurement> = cache
        .patches
        .iter()
        .map(|patch| {
            (
                patch.audio.reference.display.clone(),
                patch.measurement.clone(),
            )
        })
        .collect();
    let failed: Vec<String> = measurements
        .iter()
        .filter(|(display, measurement)| {
            cmrt_core::is_sfz_patch_path(display) && measurement.sfz_sample_bytes.is_none()
        })
        .map(|(display, _)| display.clone())
        .collect();
    for line in sfz_weights::distribution_lines(&measurements, &failed) {
        println!("{line}");
    }
}

/// 統合 catalog が無ければ `portable/` から作る（無ければ cat-music-patterns から取得する）。
/// 取得と plugin の DLL 読込があるので UI thread で呼ばないこと。
pub fn prepare_from_portable(cfg: &Config) -> Result<Prepared> {
    let app_dir = crate::config::config_app_dir().context("アプリ保存先を取得できません")?;
    let source = if cfg!(test) && std::env::var_os(portable_import::SOURCE_ENV).is_none() {
        // テストは本番 URL へ出ない。無い dir を指して取得を即座に失敗させる。
        portable_import::Source::Dir(app_dir.join("no-portable-source"))
    } else {
        portable_import::Source::from_env()
    };
    portable_import::prepare(cfg, &app_dir, &source)
}

pub fn load() -> Result<LoadedPatchCatalogCache> {
    let path = cache_file_path().context("patch catalog cacheの保存先を取得できません")?;
    load_from(&path)
}

/// 分類索引を作らずに読む。呼び出し側が `rebuild_patch_roles` を呼ぶこと。
pub(crate) fn load_unclassified(layers: &VoicingLayers) -> Result<LoadedPatchCatalogCache> {
    let path = cache_file_path().context("patch catalog cacheの保存先を取得できません")?;
    cmrt_tui_core::patch_catalog_cache::load_unclassified(&path, layers)
}

#[cfg(test)]
mod tests;

mod cc1;

pub use cc1::{run_cc1_worker, CC1_WORKER_COMMAND};
