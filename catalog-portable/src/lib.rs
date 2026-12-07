//! `patch-catalog/portable/`（plugin ごとの音色の行。別の PC へ持って行く）の置き場と、
//! そこからこの PC の統合 catalog を作る入口。
//!
//! 統合 catalog が無いときだけ、`portable/` を（無ければ cat-music-patterns から取得して）
//! この PC の plugin 一覧で読み直し、`cache/catalog.json` と `cc1.json` を書く。
//! Surge XT Effects の parameter cache も、版が一致すれば `portable/` から `cache/` へ置く。
//! 音色 file の走査も計測もしない。測るのは `cmrt build-patch-catalog-cache` だけ。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use cmrt_runtime::{CatalogPlugin, Config, SkippedCatalogPlugin};
use serde::{Deserialize, Serialize};

use cmrt_tui_core::patch_catalog_cache::{atomic_write, cc1, CACHE_RELATIVE_PATH};

mod convert;
mod fetch;
mod surge_fx_layouts;

pub use convert::ConvertSummary;
pub use fetch::{FetchSummary, Source};
pub use surge_fx_layouts::FILE_NAME as SURGE_FX_LAYOUTS_FILE;

pub const DIR_NAME: &str = "portable";
pub const INSTRUMENT_DIR: &str = "instrument";
pub const EFFECT_DIR: &str = "effect";
pub const SFZ_DIR: &str = "sfz";
/// cat-music-patterns の中で `portable/` を置く dir。
pub const EXPORT_DIR_NAME: &str = "cmrt-portable";
/// raw URL では dir の一覧を取れないので、配置した file を並べた目次を置く。
pub const INDEX_FILE: &str = "index.json";
pub const INDEX_FORMAT_VERSION: u32 = 1;
pub const DEFAULT_SOURCE: &str =
    "https://raw.githubusercontent.com/cat2151/cat-music-patterns/main/cmrt-portable";
/// 取得元を差し替える環境変数。値は `cmrt-portable/` に当たる dir か URL（[`Source::parse`]）。
pub const SOURCE_ENV: &str = "CMRT_PORTABLE_SOURCE";

/// 目次。`files` は `portable/` からの `/` 区切りの相対パスで、目次自身を含まない。
#[derive(Serialize, Deserialize)]
pub struct Index {
    pub format_version: u32,
    pub files: Vec<String>,
}

/// `app_dir` は `config_app_dir()`（`patch-catalog/` の親）。
pub fn dir(app_dir: &Path) -> PathBuf {
    app_dir.join("patch-catalog").join(DIR_NAME)
}

/// 音色の行を持つ `instrument/<plugin>/*.json` と `sfz/*.json`。effect の file は含まない。
pub fn patch_files(dir: &Path) -> Vec<PathBuf> {
    let mut files = json_files(&dir.join(SFZ_DIR));
    if let Ok(entries) = fs::read_dir(dir.join(INSTRUMENT_DIR)) {
        for entry in entries.flatten() {
            files.extend(json_files(&entry.path()));
        }
    }
    files.sort();
    files
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_file() && path.extension().is_some_and(|ext| ext == "json"))
        .collect()
}

pub enum Prepared {
    /// 統合 catalog が既にあるので何もしていない。
    Existing,
    Converted(PrepareSummary),
}

pub struct PrepareSummary {
    /// local に `portable/` が無く取得したとき。
    pub fetched: Option<FetchSummary>,
    pub fetch_elapsed: Duration,
    pub conversion: ConvertSummary,
    pub convert_elapsed: Duration,
    /// Surge XT Effects の parameter cache を置いたか、置かなかった理由。
    pub surge_fx_layouts: String,
}

impl PrepareSummary {
    pub fn log_line(&self) -> String {
        let fetch = match &self.fetched {
            Some(fetched) => format!(
                "fetched_files={} fetched_bytes={} fetch_ms={}",
                fetched.file_count,
                fetched.byte_count,
                self.fetch_elapsed.as_millis()
            ),
            None => "fetched_files=0 (local portable/)".to_string(),
        };
        let c = &self.conversion;
        format!(
            "patch catalog from portable/: {fetch} patches={} dropped_patches={} cc1={} cc1_without_matching_version={} unreadable={} plugins={} convert_ms={} surge_fx_layouts={}",
            c.patch_count,
            c.dropped_patch_count,
            c.cc1_count,
            c.cc1_dropped_count,
            c.unreadable_count,
            c.plugin_count,
            self.convert_elapsed.as_millis(),
            self.surge_fx_layouts
        )
    }
}

/// 統合 catalog が無ければ `portable/` から作る。UI thread で呼ばないこと（取得と plugin の DLL 読込がある）。
///
/// 失敗したら統合 catalog を書かずにエラーを返す。取得に失敗したときは `portable/` も書かない。
pub fn prepare(cfg: &Config, app_dir: &Path, source: &Source) -> Result<Prepared> {
    prepare_with(
        app_dir,
        source,
        || cmrt_runtime::catalog_plugin_roots(cfg),
        cc1::version::installed_version,
    )
}

/// cmrt 以外のアプリの入口。置き場は cmrt と同じ app dir、plugin は cmrt の config.toml
/// （無ければ作らずに既定の内容）、取得元は [`Source::from_env`]。
/// 統合 catalog があれば config も読まずに返す。UI thread で呼ばないこと。
pub fn prepare_with_cmrt_config() -> Result<Prepared> {
    let app_dir = cmrt_runtime::config_app_dir().context("cmrt の保存先を取得できません")?;
    if app_dir.join(CACHE_RELATIVE_PATH).exists() {
        return Ok(Prepared::Existing);
    }
    let cfg = Config::load_or_default()?;
    prepare(&cfg, &app_dir, &Source::from_env())
}

fn prepare_with(
    app_dir: &Path,
    source: &Source,
    plugins: impl FnOnce() -> (Vec<CatalogPlugin>, Vec<SkippedCatalogPlugin>),
    version_of: impl FnMut(&cmrt_core::AudioPluginInfo) -> Result<String>,
) -> Result<Prepared> {
    let catalog_path = app_dir.join(CACHE_RELATIVE_PATH);
    if catalog_path.exists() {
        return Ok(Prepared::Existing);
    }
    let portable = dir(app_dir);
    let started = Instant::now();
    let fetched = if portable.is_dir() {
        None
    } else {
        Some(fetch::fetch(source, &portable)?)
    };
    let fetch_elapsed = started.elapsed();
    let started = Instant::now();
    let (plugins, skipped) = plugins();
    let converted = convert::convert(&portable, plugins, &skipped, version_of)?;
    let convert_elapsed = started.elapsed();
    // catalog.json を書いた後は prepare が呼ばれても何もしないので、その前に置く。
    let surge_fx_layouts = surge_fx_layouts::place(
        &portable,
        &app_dir.join(cmrt_core::surge_fx_preset::PARAM_LAYOUT_CACHE_RELATIVE_PATH),
        surge_fx_layouts::installed_version,
    );
    // catalog.json の有無で「作り終えたか」を見るので、cc1.json を先に書く。
    atomic_write::write_bytes(
        &catalog_path.with_file_name(cc1::FILE_NAME),
        &serde_json::to_vec_pretty(&converted.cc1)?,
    )?;
    atomic_write::write_bytes(&catalog_path, &serde_json::to_vec_pretty(&converted.cache)?)
        .with_context(|| format!("統合 catalog を書けません: {}", catalog_path.display()))?;
    Ok(Prepared::Converted(PrepareSummary {
        fetched,
        fetch_elapsed,
        conversion: converted.summary,
        convert_elapsed,
        surge_fx_layouts,
    }))
}

#[cfg(test)]
mod tests;
