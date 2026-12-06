//! 統合 catalog と同じ行から、plugin ごとに「同梱」と「手動導入」を分けた file を書く。
//!
//! 置き場は catalog の隣の `by-plugin/`:
//! - `instrument/<plugin 名>/{bundled,manually-installed}.json` と `effect/<plugin 名>/{bundled,manually-installed}.json`
//! - `sfz/<library 名>.json`（Sforzando。sfz library ごとに公式が違うので同梱/手動導入に分けない）
//!
//! 行が 1 件以上ある plugin では `manually-installed.json` を 0 件でも書き、「無い」と「数えていない」を
//! file の有無で区別する。同梱かどうかは server の `preset_origin` が決め、ここは plugin 名で分岐しない。
//! instrument と sfz の 1 行は `catalog.json` の 1 行に、その行の CC1 判定を足した形。
//! 書くたびに `by-plugin/` を丸ごと作り直し、catalog から消えた plugin の file を残さない。

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use cmrt_core::{AudioEffectCatalog, AudioEffectPluginInfo, PluginKey};
use cmrt_runtime::{preset_origin, PresetOrigin};
use cmrt_tui_core::patch_catalog_cache::cc1::{Cache as Cc1Cache, Observation, Record};
use serde::Serialize;

use super::{CacheFile, CachedPatch, CachedPlugin};

pub(super) const DIR_NAME: &str = "by-plugin";
const FORMAT_VERSION: u32 = 1;
const INSTRUMENT_DIR: &str = "instrument";
const EFFECT_DIR: &str = "effect";
const SFZ_DIR: &str = "sfz";
const BUNDLED: &str = "bundled";
const MANUALLY_INSTALLED: &str = "manually-installed";
const SFZ_LIBRARY: &str = "sfz-library";

pub(super) fn dir_next_to(catalog_path: &Path) -> PathBuf {
    catalog_path.with_file_name(DIR_NAME)
}

pub(super) fn write(
    catalog_path: &Path,
    catalog: &CacheFile,
    cc1: &Cc1Cache,
    effects: &AudioEffectCatalog,
) -> Result<()> {
    let mut files = instrument_files(catalog, cc1)?;
    files.extend(effect_files(effects)?);
    replace_dir(&dir_next_to(catalog_path), &files)
}

#[derive(Serialize)]
struct PatchFile<'a> {
    format_version: u32,
    plugin: &'a CachedPlugin,
    origin: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    library: Option<String>,
    patches: Vec<PatchRow<'a>>,
}

#[derive(Serialize)]
struct PatchRow<'a> {
    #[serde(flatten)]
    patch: &'a CachedPatch,
    cc1: Option<Cc1Assessment<'a>>,
}

#[derive(Serialize)]
struct Cc1Assessment<'a> {
    pitch_change_likely: bool,
    observation: &'a Observation,
}

#[derive(Serialize)]
struct EffectFile<'a> {
    format_version: u32,
    plugin: EffectPlugin<'a>,
    origin: &'static str,
    presets: Vec<EffectRow<'a>>,
}

#[derive(Serialize)]
struct EffectPlugin<'a> {
    name: &'a str,
    plugin_id: &'a str,
}

#[derive(Serialize)]
struct EffectRow<'a> {
    json_key: &'a str,
    value: &'a str,
    display: &'a str,
}

fn instrument_files(catalog: &CacheFile, cc1: &Cc1Cache) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let plugins: HashMap<PluginKey, &CachedPlugin> = catalog
        .plugins
        .iter()
        .map(|plugin| {
            let key = PluginKey::from_identity(plugin.plugin_id.as_deref(), &plugin.plugin_path);
            (key, plugin)
        })
        .collect();
    let records: HashMap<(&str, &str), &Record> = cc1
        .records
        .iter()
        .map(|record| {
            let key = (record.patch.plugin.as_str(), record.patch.display.as_str());
            (key, record)
        })
        .collect();
    let mut files: BTreeMap<PathBuf, PatchFile> = BTreeMap::new();
    for patch in &catalog.patches {
        let reference = &patch.audio.reference;
        let plugin = *plugins.get(&reference.plugin).with_context(|| {
            format!(
                "catalog の plugin 一覧に無い plugin の行があります: {}",
                reference.plugin
            )
        })?;
        let plugin_id = plugin.plugin_id.as_deref().unwrap_or_default();
        let (relative, origin, library) = match preset_origin(plugin_id, &reference.display) {
            PresetOrigin::SfzLibrary(library) => (
                Path::new(SFZ_DIR).join(format!("{}.json", file_component(&library))),
                SFZ_LIBRARY,
                Some(library),
            ),
            origin => {
                let dir = Path::new(INSTRUMENT_DIR).join(file_component(&plugin.name));
                for name in [BUNDLED, MANUALLY_INSTALLED] {
                    patch_file(
                        &mut files,
                        dir.join(format!("{name}.json")),
                        plugin,
                        name,
                        None,
                    )?;
                }
                let name = if origin == PresetOrigin::Bundled {
                    BUNDLED
                } else {
                    MANUALLY_INSTALLED
                };
                (dir.join(format!("{name}.json")), name, None)
            }
        };
        let cc1 = records
            .get(&(reference.plugin.as_str(), reference.display.as_str()))
            .map(|record| Cc1Assessment {
                pitch_change_likely: record.pitch_change_likely,
                observation: &record.observation,
            });
        patch_file(&mut files, relative, plugin, origin, library)?
            .patches
            .push(PatchRow { patch, cc1 });
    }
    files
        .into_iter()
        .map(|(relative, file)| Ok((relative, serde_json::to_vec_pretty(&file)?)))
        .collect()
}

/// 別の plugin が同じ file 名になったら、混ぜずに失敗させる。
fn patch_file<'f, 'a>(
    files: &'f mut BTreeMap<PathBuf, PatchFile<'a>>,
    relative: PathBuf,
    plugin: &'a CachedPlugin,
    origin: &'static str,
    library: Option<String>,
) -> Result<&'f mut PatchFile<'a>> {
    let file = files.entry(relative.clone()).or_insert_with(|| PatchFile {
        format_version: FORMAT_VERSION,
        plugin,
        origin,
        library,
        patches: Vec::new(),
    });
    if !std::ptr::eq(file.plugin, plugin) {
        bail!(
            "plugin {} と {} が同じ file になります: {}",
            file.plugin.name,
            plugin.name,
            relative.display()
        );
    }
    Ok(file)
}

fn effect_files(effects: &AudioEffectCatalog) -> Result<Vec<(PathBuf, Vec<u8>)>> {
    let plugins: HashMap<&PluginKey, &AudioEffectPluginInfo> = effects
        .plugins()
        .iter()
        .map(|plugin| (&plugin.key, plugin))
        .collect();
    let mut files: BTreeMap<PathBuf, (&AudioEffectPluginInfo, EffectFile)> = BTreeMap::new();
    for preset in effects.presets() {
        let plugin = *plugins.get(&preset.plugin).with_context(|| {
            format!(
                "effect catalog の plugin 一覧に無い preset があります: {}",
                preset.display
            )
        })?;
        let dir = Path::new(EFFECT_DIR).join(file_component(&plugin.name));
        for name in [BUNDLED, MANUALLY_INSTALLED] {
            let relative = dir.join(format!("{name}.json"));
            let (owner, _) = files.entry(relative.clone()).or_insert_with(|| {
                let file = EffectFile {
                    format_version: FORMAT_VERSION,
                    plugin: EffectPlugin {
                        name: &plugin.name,
                        plugin_id: &plugin.plugin_id,
                    },
                    origin: name,
                    presets: Vec::new(),
                };
                (plugin, file)
            });
            if !std::ptr::eq(*owner, plugin) {
                bail!(
                    "effect plugin {} と {} が同じ file になります: {}",
                    owner.name,
                    plugin.name,
                    relative.display()
                );
            }
        }
        let display = preset
            .path
            .strip_prefix(&plugin.preset_root)
            .unwrap_or(&preset.path)
            .to_string_lossy();
        let name = match preset_origin(&plugin.plugin_id, &display) {
            PresetOrigin::Bundled => BUNDLED,
            _ => MANUALLY_INSTALLED,
        };
        let (_, file) = files
            .get_mut(&dir.join(format!("{name}.json")))
            .context("effect の file を用意できません")?;
        file.presets.push(EffectRow {
            json_key: &preset.json_key,
            value: &preset.value,
            display: &preset.display,
        });
    }
    files
        .into_iter()
        .map(|(relative, (_, file))| Ok((relative, serde_json::to_vec_pretty(&file)?)))
        .collect()
}

/// plugin 名・library 名を、Windows でも 1 段の file 名として使える形にする。
fn file_component(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    let trimmed = replaced.trim_end_matches(['.', ' ']);
    if trimmed.is_empty() {
        "_".to_string()
    } else {
        trimmed.to_string()
    }
}

/// 隣の一時 dir に全部書いてから入れ替え、途中で失敗しても前回の dir を壊さない。
fn replace_dir(dir: &Path, files: &[(PathBuf, Vec<u8>)]) -> Result<()> {
    let staging = dir.with_file_name(format!("{DIR_NAME}.{}.tmp", std::process::id()));
    let retired = dir.with_file_name(format!("{DIR_NAME}.{}.old", std::process::id()));
    remove_dir_if_exists(&staging)?;
    for (relative, bytes) in files {
        let path = staging.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("dir を作れません: {}", parent.display()))?;
        }
        fs::write(&path, bytes).with_context(|| format!("書けません: {}", path.display()))?;
    }
    if files.is_empty() {
        fs::create_dir_all(&staging)
            .with_context(|| format!("dir を作れません: {}", staging.display()))?;
    }
    remove_dir_if_exists(&retired)?;
    let had_previous = dir.exists();
    if had_previous {
        fs::rename(dir, &retired)
            .with_context(|| format!("前回の dir を退避できません: {}", dir.display()))?;
    }
    if let Err(error) = fs::rename(&staging, dir) {
        if had_previous {
            let _ = fs::rename(&retired, dir);
        }
        return Err(error).with_context(|| format!("dir を置換できません: {}", dir.display()));
    }
    // 残っても次回の構築で消すだけなので、消せなくても失敗にしない。
    let _ = fs::remove_dir_all(&retired);
    Ok(())
}

fn remove_dir_if_exists(dir: &Path) -> Result<()> {
    match fs::remove_dir_all(dir) {
        Err(error) if error.kind() != ErrorKind::NotFound => {
            Err(error).with_context(|| format!("dir を消せません: {}", dir.display()))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests;
