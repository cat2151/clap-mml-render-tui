"""管理者権限の要るプラグインを、管理者の確認 1 回でまとめて最新版にする。

  python scripts/install_plugin_updates.py            更新のある物を全部入れる
  python scripts/install_plugin_updates.py OB-Xf      名前を挙げた物を、最新版でも入れ直す
  python scripts/install_plugin_updates.py --check    取得と検査だけをして、入れない
"""

import csv
import ctypes
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import plugin_updates

# 配布 file 名の形。どれも Inno Setup 製なので、同じ引数で画面を出さずに入れられる。
INSTALLERS = {
    "Surge XT": r"surge-xt-win64-[\d.]+-setup\.exe",
    "TONE3000": r"TONE3000-v[\d.]+-windows-x64\.exe",
    "OB-Xf": r"ob-xf-Windows-v[\d.]+\.exe",
}
# 本体のほかに installer が上書きする CLAP。1 つでも掴まれていると、installer は途中で中止する。
OTHER_CLAPS = {"Surge XT": ["Surge Synth Team/Surge XT Effects.clap"]}
# installer が、user の足した音色まで消す置き場。途中で中止したときは、巻き戻しで全部消える。
DATA_DIRS = {"Surge XT": Path(os.environ["ProgramData"]) / "Surge XT"}
# NOCLOSEAPPLICATIONS: 音源を使用中の app を installer に閉じさせない。
SILENT = ["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", "/NOCLOSEAPPLICATIONS"]
CLOSE_WAIT_SECONDS = 20
DOWNLOAD_DIR = Path(tempfile.gettempdir()) / "cmrt-plugin-installers"


def sha256(path):
    with open(path, "rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def download(name, repo, version):
    """配布元の hash と一致した installer の path。"""
    release = None
    for tag in (f"v{version}", version):
        result = subprocess.run(
            ["gh", "api", f"repos/{repo}/releases/tags/{tag}"], capture_output=True, encoding="utf-8",
        )
        if result.returncode == 0:
            release = json.loads(result.stdout)
            break
    if release is None:
        raise RuntimeError(f"{name} {version} の release を読めません")
    asset = next(a for a in release["assets"] if re.fullmatch(INSTALLERS[name], a["name"]))
    path = DOWNLOAD_DIR / asset["name"]
    digest = (asset.get("digest") or "").removeprefix("sha256:")
    if not digest:
        raise RuntimeError(f"{name}: 配布元に hash が無く、検査できません")
    if not path.is_file() or sha256(path) != digest:
        subprocess.run(
            ["gh", "release", "download", release["tag_name"], "-R", repo, "-p", asset["name"],
             "-D", str(DOWNLOAD_DIR), "--clobber"],
            check=True,
        )
        if sha256(path) != digest:
            path.unlink()
            raise RuntimeError(f"{name}: 取得した file の hash が配布元と違います")
    return path


def has_exited(pid):
    """終了済みなのに消えず、DLL を掴み続けている process か。"""
    query_limited_information, still_active = 0x1000, 259
    kernel32 = ctypes.WinDLL("kernel32")
    kernel32.OpenProcess.restype = ctypes.c_void_p
    handle = ctypes.c_void_p(kernel32.OpenProcess(query_limited_information, False, pid))
    if not handle:
        return False
    code = ctypes.c_ulong(still_active)
    kernel32.GetExitCodeProcess(handle, ctypes.byref(code))
    kernel32.CloseHandle(handle)
    return code.value != still_active


def holders(paths, exited=False):
    """音源を読み込んでいる process の {pid: exe 名}。`exited` なら終了済みの物だけ、でなければ動いている物だけ。"""
    found = {}
    for path in paths:
        result = subprocess.run(
            ["tasklist", "/m", path.name, "/fo", "csv", "/nh"], capture_output=True, encoding="mbcs",
        )
        for row in csv.reader(result.stdout.splitlines()):
            if len(row) == 3 and has_exited(int(row[1])) == exited:
                found[int(row[1])] = row[0]
    return found


def confirm(message):
    """OK なら True。"""
    ok_cancel, icon_information, topmost = 0x1, 0x40, 0x40000
    style = ok_cancel | icon_information | topmost
    return ctypes.windll.user32.MessageBoxW(None, message, "プラグインの更新", style) == 1


def close_holders(paths, ask=confirm):
    """音源を使用中の app を、user の承認を得てから通常の終了で閉じる。強制終了はしない。"""
    retry = ""
    while held := holders(paths):
        names = "、".join(sorted(set(held.values())))
        print(f"使用中: {names}。確認ダイアログの返事を待っています")
        if not ask(f"{retry}{names} がプラグインを使用中です。\n\nOK を押すと、閉じて更新を続けます。"):
            raise SystemExit("キャンセルされたため、何も入れていません")
        for pid in held:
            subprocess.run(["taskkill", "/PID", str(pid)], capture_output=True)
        deadline = time.monotonic() + CLOSE_WAIT_SECONDS
        while holders(paths) and time.monotonic() < deadline:
            time.sleep(0.5)
        retry = "まだ閉じていません。手で閉じてから OK を押してください。\n\n"


def set_aside(paths):
    """終了済みの process が掴む file を、上書きできるように改名する。[(元の path, 改名後)] を返す。

    読み込み中の DLL は消せないが改名はできる。改名した file は、掴む process が消えた後の実行で消す。
    """
    moved = []
    for path in paths:
        for old in path.parent.glob(f"{path.name}.old-*"):
            try:
                old.unlink()
            except OSError:
                pass
        if holders([path], exited=True):
            aside = path.with_name(f"{path.name}.old-{time.strftime('%Y%m%d%H%M%S')}")
            path.rename(aside)
            moved.append((path, aside))
    return moved


def restore_missing(moved):
    for path, aside in moved:
        if not path.exists():
            aside.rename(path)


def restore_data(copy, data, installed):
    """控えにあって置き場に無い file を戻す。

    `installed` なら、`patches_3rdparty/<作者>` の段で丸ごと消えた folder だけを戻す。
    file 単位で戻すと、新版が整理した同梱の音色まで戻る。
    """
    gone = {folder.relative_to(copy) for folder in copy.glob("*/*") if not (data / folder.relative_to(copy)).exists()}
    for source in copy.rglob("*"):
        relative = source.relative_to(copy)
        target = data / relative
        if installed and Path(*relative.parts[:2]) not in gone:
            continue
        if source.is_file() and not target.exists():
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(source, target)


def run_installers(result_path, installers):
    """管理者権限で動く側。"""
    codes = {
        path: subprocess.run([path, *SILENT, f"/LOG={path}.log"]).returncode for path in installers
    }
    Path(result_path).write_text(json.dumps(codes), encoding="utf-8")


def elevate(installers):
    """管理者の確認を 1 回出して全部入れ、installer ごとの終了コードを返す。"""
    result_path = DOWNLOAD_DIR / "result.json"
    result_path.unlink(missing_ok=True)
    arguments = [__file__, "--elevated", str(result_path), *map(str, installers)]
    quoted = subprocess.list2cmdline(arguments).replace("'", "''")
    executable = sys.executable.replace("'", "''")
    subprocess.run([
        "powershell", "-NoProfile", "-Command",
        f"Start-Process -FilePath '{executable}' -ArgumentList '{quoted}' -Verb RunAs -Wait -WindowStyle Hidden",
    ])
    if not result_path.is_file():
        raise SystemExit("管理者の確認が承認されなかったため、何も入れていません")
    return json.loads(result_path.read_text(encoding="utf-8"))


def main(arguments):
    sys.stdout.reconfigure(encoding="utf-8", line_buffering=True)
    check_only = "--check" in arguments
    names = [a for a in arguments if a != "--check"]
    if unknown := set(names) - set(INSTALLERS):
        raise SystemExit(f"対象外の名前です: {sorted(unknown)}（対象: {sorted(INSTALLERS)}）")

    plugins = [plugin for plugin in plugin_updates.PLUGINS if plugin[0] in (names or INSTALLERS)]
    with ThreadPoolExecutor(len(plugins)) as pool:
        checked = list(pool.map(plugin_updates.check, plugins))
    targets = []
    for plugin, found, latest, note in checked:
        if latest and (names or note == "更新あり"):
            targets.append((plugin, latest))
            print(f"{plugin[0]}: {found[1]} → {latest}")
        elif note:
            print(f"{plugin[0]}: {note}")
    if not targets:
        print("入れる物はありません")
        return

    DOWNLOAD_DIR.mkdir(exist_ok=True)
    with ThreadPoolExecutor(len(targets)) as pool:
        installers = list(pool.map(lambda t: download(t[0][0], t[0][3], t[1]), targets))
    print("取得した installer は、すべて配布元の hash と一致しました")
    claps = [
        plugin_updates.CLAP_DIR / clap
        for plugin, _ in targets
        for clap in [plugin[1], *OTHER_CLAPS.get(plugin[0], [])]
    ]
    if check_only:
        print(f"使用中: {', '.join(sorted(set(holders(claps).values()))) or 'なし'}")
        return

    close_holders(claps)
    data_copies = {
        name: (DATA_DIRS[name], DOWNLOAD_DIR / f"data-{name}")
        for (name, *_), _ in targets
        if name in DATA_DIRS and DATA_DIRS[name].is_dir()
    }
    for data, copy in data_copies.values():
        shutil.rmtree(copy, ignore_errors=True)
        shutil.copytree(data, copy)
    print("管理者の確認が出ます。「はい」を押してください")
    moved = set_aside(claps)
    try:
        codes = elevate(installers)
    finally:
        restore_missing(moved)
    failed = False
    for (plugin, latest), path in zip(targets, installers):
        code = codes.get(str(path))
        _, version = plugin_updates.installed(plugin_updates.CLAP_DIR / plugin[1])
        ok = code == 0 and plugin_updates.numbers(version) >= plugin_updates.numbers(latest)
        failed |= not ok
        if plugin[0] in data_copies:
            data, copy = data_copies[plugin[0]]
            restore_data(copy, data, installed=ok)
        print(f"{plugin[0]}: {'完了' if ok else '失敗'}（今の版 {version}、終了コード {code}）")
    if failed:
        raise SystemExit(f"installer のログ: {DOWNLOAD_DIR}")
    shutil.rmtree(DOWNLOAD_DIR)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--elevated"]:
        run_installers(sys.argv[2], sys.argv[3:])
    else:
        main(sys.argv[1:])
