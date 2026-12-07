//! 目次に従って `portable/` を取得し、全部そろってから置き場へ入れ替える。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, ensure, Context, Result};

use super::{Index, DEFAULT_SOURCE, INDEX_FILE, INDEX_FORMAT_VERSION, SOURCE_ENV};
use cmrt_tui_core::patch_catalog_cache::atomic_write;

/// 1 file ごとの上限。最大の file（約 40MB）が 1.5MB/s で約 26 秒なので、その 10 倍強の余裕。
const FILE_TIMEOUT: Duration = Duration::from_secs(300);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
/// ureq の既定（10MB）では最大の file を読めない。
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

/// 取得元。`cmrt-portable/` に当たる場所を指す。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// 末尾に `/<相対パス>` を足して取る。
    Url(String),
    /// local の dir から読む（cat-music-patterns の checkout など）。
    Dir(PathBuf),
}

impl Default for Source {
    fn default() -> Self {
        Self::Url(DEFAULT_SOURCE.to_string())
    }
}

impl Source {
    /// `http://`・`https://` で始まれば URL、それ以外は dir とみなす。
    pub fn parse(location: &str) -> Self {
        let location = location.trim();
        if location.starts_with("http://") || location.starts_with("https://") {
            Self::Url(location.trim_end_matches('/').to_string())
        } else {
            Self::Dir(PathBuf::from(location))
        }
    }

    /// [`SOURCE_ENV`] があればその値、無ければ [`DEFAULT_SOURCE`]。
    pub fn from_env() -> Self {
        std::env::var(SOURCE_ENV)
            .ok()
            .filter(|location| !location.trim().is_empty())
            .map_or_else(Self::default, |location| Self::parse(&location))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FetchSummary {
    /// 目次を除いた file 数。
    pub file_count: usize,
    pub byte_count: u64,
}

pub(super) fn fetch(source: &Source, portable: &Path) -> Result<FetchSummary> {
    let reader = Reader::new(source);
    let index: Index = serde_json::from_slice(&reader.get(INDEX_FILE)?)
        .with_context(|| format!("目次が不正です: {}", reader.describe(INDEX_FILE)))?;
    ensure!(
        index.format_version == INDEX_FORMAT_VERSION,
        "目次の format_version が非対応です: expected={INDEX_FORMAT_VERSION}, actual={}",
        index.format_version
    );
    let mut files = Vec::with_capacity(index.files.len());
    let mut byte_count = 0;
    for relative in &index.files {
        let path = checked_relative(relative)?;
        let bytes = reader.get(relative)?;
        byte_count += bytes.len() as u64;
        files.push((path, bytes));
    }
    atomic_write::replace_dir(portable, &files)?;
    Ok(FetchSummary {
        file_count: files.len(),
        byte_count,
    })
}

/// 目次は外から来るので、置き場の外を指す相対パスを弾く。
pub(super) fn checked_relative(relative: &str) -> Result<PathBuf> {
    let mut path = PathBuf::new();
    for segment in relative.split('/') {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.contains(['\\', ':'])
            || segment.chars().any(char::is_control)
        {
            bail!("目次に使えない相対パスがあります: {relative:?}");
        }
        path.push(segment);
    }
    if path.as_os_str().is_empty() {
        bail!("目次に空の相対パスがあります");
    }
    Ok(path)
}

enum Reader<'a> {
    Http { base: &'a str, agent: ureq::Agent },
    Dir(&'a Path),
}

impl<'a> Reader<'a> {
    fn new(source: &'a Source) -> Self {
        match source {
            Source::Url(base) => Self::Http {
                base,
                agent: ureq::Agent::new_with_config(
                    ureq::Agent::config_builder()
                        .timeout_connect(Some(CONNECT_TIMEOUT))
                        .timeout_global(Some(FILE_TIMEOUT))
                        .build(),
                ),
            },
            Source::Dir(dir) => Self::Dir(dir),
        }
    }

    fn describe(&self, relative: &str) -> String {
        match self {
            Self::Http { base, .. } => url(base, relative),
            Self::Dir(dir) => dir.join(relative).display().to_string(),
        }
    }

    fn get(&self, relative: &str) -> Result<Vec<u8>> {
        let location = self.describe(relative);
        match self {
            Self::Http { agent, .. } => agent
                .get(&location)
                .call()
                .and_then(|mut response| {
                    response
                        .body_mut()
                        .with_config()
                        .limit(MAX_FILE_BYTES)
                        .read_to_vec()
                })
                .with_context(|| format!("取得できません: {location}")),
            Self::Dir(_) => fs::read(&location).with_context(|| format!("読めません: {location}")),
        }
    }
}

/// file 名の空白などを URL に入れられる形にする。区切りの `/` は残す。
pub(super) fn url(base: &str, relative: &str) -> String {
    let mut url = format!("{base}/");
    for (index, segment) in relative.split('/').enumerate() {
        if index > 0 {
            url.push('/');
        }
        for byte in segment.bytes() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                url.push(byte as char);
            } else {
                url.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    url
}
