//! `portable/` を cat-music-patterns の local checkout へ配置する（catalog の構築の最後と `cmrt export-portable`）。
//!
//! 配置先は config.toml の [`CONFIG_KEY`] に書いた checkout の下の [`EXPORT_DIR_NAME`]。
//! 毎回丸ごと入れ替え、`portable/` から消えた file を残さない。目次（[`INDEX_FILE`]）も書く。

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use cmrt_catalog_portable::{Index, EXPORT_DIR_NAME, INDEX_FILE, INDEX_FORMAT_VERSION};
use cmrt_tui_core::patch_catalog_cache::atomic_write::replace_dir;

use crate::patch_catalog_cache::BUILD_COMMAND;

pub const CONFIG_KEY: &str = "cat_music_patterns_dir";
const CONFIG_EXAMPLE: &str = "cat_music_patterns_dir = 'c:/cat-music-patterns'";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportSummary {
    pub destination: PathBuf,
    /// 目次を除いた file 数。
    pub file_count: usize,
    pub byte_count: u64,
}

impl std::fmt::Display for ExportSummary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "portable/ を配置しました: files={} bytes={} path={}",
            self.file_count,
            self.byte_count,
            self.destination.display()
        )
    }
}

/// 生成される config.toml に入れる、配置先の項目の案内。
pub fn default_config_block() -> String {
    format!(
        "# 【省略可】音色 catalog の構築後と `cmrt export-portable` の配置先。cat-music-patterns の local checkout のフルパス\n# {CONFIG_EXAMPLE}\n"
    )
}

/// app の config.toml と `portable/` の置き場を読んで配置する。配置先が書かれていなければエラー。
pub fn export_portable() -> Result<ExportSummary> {
    let (config_text, config_path) = read_config()?;
    let checkout = checkout_dir(&config_text, &config_path)?;
    let portable = super::dir().context("portable/ の置き場を取得できません")?;
    export(&portable, &checkout)
}

/// 構築の最後に呼ぶ。配置先は省略できる項目なので、書かれていなければ何もせず `None` を返す。
pub fn export_portable_if_configured() -> Result<Option<ExportSummary>> {
    let (config_text, config_path) = read_config()?;
    let Some(checkout) = configured_checkout(&config_text, &config_path)? else {
        return Ok(None);
    };
    let portable = super::dir().context("portable/ の置き場を取得できません")?;
    export(&portable, &checkout).map(Some)
}

fn read_config() -> Result<(String, PathBuf)> {
    let config_path =
        crate::config::config_file_path().context("config.toml の置き場を取得できません")?;
    let config_text = match fs::read_to_string(&config_path) {
        Ok(text) => text,
        Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
        Err(error) => {
            return Err(error)
                .with_context(|| format!("config.toml を読めません: {}", config_path.display()))
        }
    };
    Ok((config_text, config_path))
}

/// [`configured_checkout`] と同じ。配置先が書かれていなければ、書き方を示すエラーにする。
pub(crate) fn checkout_dir(config_text: &str, config_path: &Path) -> Result<PathBuf> {
    configured_checkout(config_text, config_path)?.with_context(|| {
        format!(
            "config.toml に {CONFIG_KEY} がありません（または空です）。cat-music-patterns の local checkout のフルパスを、\
             最初の [table] より上に書いてください。\n例: {CONFIG_EXAMPLE}\nconfig.toml: {}",
            config_path.display()
        )
    })
}

/// config.toml の本文から、配置先の checkout を読む。項目が無い・空なら `None`。
/// `config_path` はエラー文に出すだけ。
pub(crate) fn configured_checkout(
    config_text: &str,
    config_path: &Path,
) -> Result<Option<PathBuf>> {
    let table: toml::Table = toml::from_str(config_text)
        .with_context(|| format!("config.toml を解釈できません: {}", config_path.display()))?;
    let value = match table.get(CONFIG_KEY) {
        None => "",
        Some(toml::Value::String(value)) => value.trim(),
        Some(_) => bail!(
            "config.toml の {CONFIG_KEY} は文字列で書いてください。\n例: {CONFIG_EXAMPLE}\nconfig.toml: {}",
            config_path.display()
        ),
    };
    if value.is_empty() {
        return Ok(None);
    }
    let dir = PathBuf::from(value);
    if !dir.is_absolute() {
        bail!(
            "config.toml の {CONFIG_KEY} はフルパスで書いてください: {value}\n例: {CONFIG_EXAMPLE}"
        );
    }
    if !dir.is_dir() {
        bail!("config.toml の {CONFIG_KEY} の dir がありません: {value}");
    }
    Ok(Some(dir))
}

/// `portable` の全 file と目次を `<checkout>/cmrt-portable/` へ書き、前回の配置と入れ替える。
pub(crate) fn export(portable: &Path, checkout: &Path) -> Result<ExportSummary> {
    if !portable.is_dir() {
        bail!(
            "portable/ がありません: {}\n先に `{BUILD_COMMAND}` を実行してください。",
            portable.display()
        );
    }
    let relatives = relative_files(portable)?;
    if relatives.iter().any(|relative| relative == INDEX_FILE) {
        bail!(
            "portable/ に目次と同じ名前の file があります: {}",
            portable.join(INDEX_FILE).display()
        );
    }
    let mut files = Vec::with_capacity(relatives.len() + 1);
    let mut byte_count = 0;
    for relative in &relatives {
        let path = portable.join(relative);
        let bytes = fs::read(&path).with_context(|| format!("読めません: {}", path.display()))?;
        byte_count += bytes.len() as u64;
        files.push((PathBuf::from(relative), bytes));
    }
    let file_count = relatives.len();
    let index = Index {
        format_version: INDEX_FORMAT_VERSION,
        files: relatives,
    };
    files.push((
        PathBuf::from(INDEX_FILE),
        serde_json::to_vec_pretty(&index)?,
    ));
    let destination = checkout.join(EXPORT_DIR_NAME);
    replace_dir(&destination, &files)?;
    Ok(ExportSummary {
        destination,
        file_count,
        byte_count,
    })
}

/// `dir` の下の file を、`/` 区切りの相対パスで辞書順に返す。
fn relative_files(dir: &Path) -> Result<Vec<String>> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        let entries =
            fs::read_dir(&current).with_context(|| format!("読めません: {}", current.display()))?;
        for entry in entries {
            let path = entry?.path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let relative = path.strip_prefix(dir).context("相対パスにできません")?;
                found.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    found.sort();
    Ok(found)
}

#[cfg(test)]
mod tests;
