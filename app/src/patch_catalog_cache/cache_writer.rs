//! catalog の一時 file 作成と atomic replacement。

use super::CacheFile;
use anyhow::Result;
use std::path::Path;

pub(super) use cmrt_tui_core::patch_catalog_cache::atomic_write::{replace_file, write_bytes};

pub(super) fn write_cache(path: &Path, cache: &CacheFile) -> Result<()> {
    write_bytes(path, &serde_json::to_vec_pretty(cache)?)
}
