//! catalog の file と dir を、途中で失敗しても前回の物を壊さずに置き換える。

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

/// 隣の一時 file に書いてから置き換える。
pub fn write_bytes(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .context("patch catalog cacheの親directoryがありません")?;
    fs::create_dir_all(parent)?;
    let temp_path = path.with_extension(format!("json.{}.tmp", std::process::id()));
    fs::write(&temp_path, bytes)
        .with_context(|| format!("一時cacheを書けません: {}", temp_path.display()))?;
    if let Err(error) = replace_file(&temp_path, path) {
        let _ = fs::remove_file(&temp_path);
        return Err(error).with_context(|| format!("cacheを置換できません: {}", path.display()));
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::rename(from, to)
}

#[cfg(windows)]
pub fn replace_file(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };

    let from: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
    let to: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
    let result = unsafe {
        MoveFileExW(
            from.as_ptr(),
            to.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}

/// 隣の一時 dir に全部書いてから入れ替え、途中で失敗しても前回の dir を壊さない。
pub fn replace_dir(dir: &Path, files: &[(PathBuf, Vec<u8>)]) -> Result<()> {
    let name = dir
        .file_name()
        .with_context(|| format!("dir 名がありません: {}", dir.display()))?
        .to_string_lossy();
    let staging = dir.with_file_name(format!("{name}.{}.tmp", std::process::id()));
    let retired = dir.with_file_name(format!("{name}.{}.old", std::process::id()));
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
    // 残っても次回の置き換えで消すだけなので、消せなくても失敗にしない。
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
