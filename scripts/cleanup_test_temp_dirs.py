#!/usr/bin/env python3
"""OSのTemp直下にある cmrt* ファイルとディレクトリを一括削除する。

実行: python scripts/cleanup_test_temp_dirs.py
ジャンクションとシンボリックリンクは削除しない。Python 3.12以上。
"""

import os
import shutil
import stat
import tempfile
from pathlib import Path


def clear_readonly_and_retry(func, path, _exc):
    """git の pack file のような読み取り専用 file は、属性を外さないと Windows で消せない。"""
    os.chmod(path, stat.S_IWRITE)
    func(path)


def main():
    for path in Path(tempfile.gettempdir()).glob("cmrt*"):
        if path.is_symlink() or path.is_junction():
            continue
        print(f"削除: {path}", flush=True)
        if path.is_dir():
            shutil.rmtree(path, onexc=clear_readonly_and_retry)
        else:
            path.unlink()


if __name__ == "__main__":
    main()
