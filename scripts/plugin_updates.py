"""対応プラグインの更新で残っている作業を、担当（人間 / Claude）ごとに出す。

  python scripts/plugin_updates.py

導入済みの版は CLAP の descriptor、最新版は配布元、構築済みの版は cc1.json から毎回読む。
結果はどこにも保存しない。
"""

import ctypes
import datetime
import json
import os
import re
import subprocess
import sys
import tomllib
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

CLAP_DIR = Path(os.environ.get("CommonProgramFiles", "C:/Program Files/Common Files")) / "CLAP"
APP_DIR = Path(os.environ.get("LOCALAPPDATA", "")) / "clap-mml-render-tui"
TIMEOUT_SECONDS = 20

HUMAN = "人間"
CLAUDE = "Claude"
INSTALL_COMMAND = "python scripts/install_plugin_updates.py"

# 名前, CLAP の場所, 配布元の種類, 配布元, 入れる担当, 人間が入れるときの方法
PLUGINS = [
    ("Surge XT", "Surge Synth Team/Surge XT.clap", "github", "surge-synthesizer/surge", HUMAN,
     INSTALL_COMMAND),
    ("Dexed", "Dexed.clap", "github", "asb2m10/dexed", CLAUDE, ""),
    ("Vaporizer2", "VASTvaporizer2.clap", "github", "VASTDynamics/Vaporizer2", HUMAN,
     "https://github.com/VASTDynamics/Vaporizer2/releases"),
    ("Floe", "Floe.clap", "github", "floe-audio/Floe", CLAUDE, ""),
    ("Six Sines", "BaconPaul/Six Sines.clap", "github", "baconpaul/six-sines", CLAUDE, ""),
    ("JC-303", "JC303.clap", "github", "midilab/jc303", CLAUDE, ""),
    ("OB-Xf", "Surge Synth Team/OB-Xf.clap", "github", "surge-synthesizer/OB-Xf", CLAUDE, ""),
    ("TONE3000", "TONE3000.clap", "github", "tone-3000/tone3000-plugin", HUMAN,
     INSTALL_COMMAND),
    ("Dragonfly Reverb", "dragonfly-reverb/DragonflyHallReverb.clap", "github",
     "michaelwillis/dragonfly-reverb", CLAUDE, ""),
    ("TyrellN6", "u-he/TyrellN6.clap", "page",
     ("https://u-he.com/products/tyrelln6/", r"TyrellN6_(\d)(\d)(\d)_"), HUMAN,
     "https://u-he.com/products/tyrelln6/"),
    ("Zebralette3", "u-he/Zebralette3.clap", "page",
     ("https://u-he.com/products/plug-ins/zebralette3/", r"Zebralette3_(\d)(\d)(\d)_"), HUMAN,
     "https://u-he.com/products/plug-ins/zebralette3/"),
    ("Apricot", "Apricot.clap", "page",
     ("https://nakst.itch.io/apricot", r"ApricotSynthWindows_v(\d+)\.(\d+)\.(\d+)"), HUMAN,
     "https://nakst.itch.io/apricot"),
    ("Voyage Voyage", "shimmer-reverb/Voyage Voyage.clap", "page",
     ("https://www.musicalentropy.com/VoyageVoyage.html", r"voyagevoyage-(\d+)-(\d+)-(\d+)-windows"),
     HUMAN, "https://www.musicalentropy.com/VoyageVoyage.html"),
    ("Sforzando", "Plogue/sforzando_x64.clap", "manual",
     "https://www.plogue.com/downloads.html#sforzando", HUMAN, ""),
    ("Shu", "shimmer-reverb/Shu.clap", "manual", "https://mikey.audio/shu", HUMAN, ""),
]


class ClapVersion(ctypes.Structure):
    _fields_ = [("major", ctypes.c_uint32), ("minor", ctypes.c_uint32), ("revision", ctypes.c_uint32)]


class Descriptor(ctypes.Structure):
    _fields_ = [("clap_version", ClapVersion)] + [
        (name, ctypes.c_char_p)
        for name in ("id", "name", "vendor", "url", "manual_url", "support_url", "version")
    ]


class Factory(ctypes.Structure):
    _fields_ = [
        ("count", ctypes.CFUNCTYPE(ctypes.c_uint32, ctypes.c_void_p)),
        ("descriptor", ctypes.CFUNCTYPE(ctypes.POINTER(Descriptor), ctypes.c_void_p, ctypes.c_uint32)),
    ]


class Entry(ctypes.Structure):
    _fields_ = [
        ("clap_version", ClapVersion),
        ("init", ctypes.CFUNCTYPE(ctypes.c_bool, ctypes.c_char_p)),
        ("deinit", ctypes.CFUNCTYPE(None)),
        ("get_factory", ctypes.CFUNCTYPE(ctypes.c_void_p, ctypes.c_char_p)),
    ]


def print_descriptor(path):
    entry = Entry.in_dll(ctypes.WinDLL(path), "clap_entry")
    if not entry.init(path.encode()):
        raise RuntimeError("clap_entry.init が失敗しました")
    factory = entry.get_factory(b"clap.plugin-factory")
    descriptor = ctypes.cast(factory, ctypes.POINTER(Factory)).contents.descriptor(factory, 0).contents
    print(json.dumps([descriptor.id.decode(), (descriptor.version or b"").decode()]), flush=True)
    # DLL の後始末で落ちる plugin があっても、読めた結果を失わない。
    os._exit(0)


def installed(path):
    """(plugin id, version)。plugin の DLL は 1 つずつ別 process で開く。"""
    result = subprocess.run(
        [sys.executable, __file__, "--descriptor", str(path)],
        capture_output=True, text=True, timeout=TIMEOUT_SECONDS, check=True,
    )
    return json.loads(result.stdout.splitlines()[-1])


def numbers(version):
    return tuple(int(part) for part in re.findall(r"\d+", version)[:3])


def latest_github(repo):
    """正式版のうち版番号が最大のもの。(version, 公開日, 配布 file 名)"""
    result = subprocess.run(
        ["gh", "api", f"repos/{repo}/releases?per_page=30"],
        capture_output=True, encoding="utf-8", timeout=TIMEOUT_SECONDS, check=True,
    )
    releases = [
        release for release in json.loads(result.stdout)
        if not release["prerelease"] and not release["draft"]
        and re.fullmatch(r"v?\d+(\.\d+)+", release["tag_name"])
    ]
    newest = max(releases, key=lambda release: numbers(release["tag_name"]))
    names = " ".join(asset["name"] for asset in newest["assets"])
    return newest["tag_name"].lstrip("v"), newest["published_at"][:10], names


def latest_page(source):
    url, pattern = source
    request = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(request, timeout=TIMEOUT_SECONDS) as response:
        found = re.findall(pattern, response.read().decode("utf-8", "replace"))
    if not found:
        raise RuntimeError("ページから版を読めません")
    return ".".join(max(found, key=lambda parts: tuple(map(int, parts)))), "", ""


def is_current(version, path, latest, published, asset_names):
    if not version:
        # descriptor に版が無い plugin は、file の日付が公開日より前かで見る。
        modified = datetime.date.fromtimestamp(path.stat().st_mtime)
        return modified + datetime.timedelta(days=1) >= datetime.date.fromisoformat(published)
    # build の commit 番号が配布 file 名にあれば、版の表記が古いままでも最新。
    build = version.rsplit(".", 1)[-1]
    return numbers(version) >= numbers(latest) or (len(build) >= 7 and build in asset_names)


def check(plugin):
    name, relative, kind, source, _, _ = plugin
    path = CLAP_DIR / relative
    if not path.is_file():
        return plugin, None, None, "未導入"
    try:
        plugin_id, version = installed(path)
    except Exception as error:
        return plugin, None, None, f"版を読めません: {error}"
    if kind == "manual":
        return plugin, (plugin_id, version), None, f"自動では確認できません: {source}"
    try:
        latest, published, names = latest_github(source) if kind == "github" else latest_page(source)
    except Exception as error:
        return plugin, (plugin_id, version), None, f"最新版を読めません: {error}"
    current = is_current(version, path, latest, published, names)
    return plugin, (plugin_id, version), latest, "" if current else "更新あり"


def built_versions():
    """構築済み catalog が、plugin id ごとにどの版の判定を持つか。"""
    path = APP_DIR / "patch-catalog/cache/cc1.json"
    versions = {}
    if path.is_file():
        for record in json.loads(path.read_text(encoding="utf-8"))["records"]:
            version = record["observation"].get("plugin_version")
            versions.setdefault(record["patch"]["plugin"], set()).add(version)
    return versions


def distribution_checkout():
    config = tomllib.loads((APP_DIR / "config.toml").read_text(encoding="utf-8"))
    return config.get("cat_music_patterns_dir")


# 配布先の表, 今の Surge XT 音色を引く key, 作り直す command
SURGE_TABLES = [
    ("surge-xt-patch-voicing.json", "normalized_display", "python scripts/update_surge_voicing.py"),
    ("surge-xt-start-delay.json", "display",
     "cat-plugin-player.exe measure-surge-start-delay --output <表>"),
]


def surge_tables_behind():
    """catalog にある Surge XT の音色のうち、配布先の表に無いもの。"""
    checkout = distribution_checkout()
    catalog = APP_DIR / "patch-catalog/cache/catalog.json"
    if not checkout or not catalog.is_file():
        return []
    patches = [patch["audio"] for patch in json.loads(catalog.read_text(encoding="utf-8"))["patches"]]
    surge = [
        {"display": audio["reference"]["display"], "normalized_display": audio["normalized_display"]}
        for audio in patches if audio["reference"]["plugin"] == "id:org.surge-synth-team.surge-xt"
    ]
    behind = []
    for name, key, command in SURGE_TABLES:
        entries = json.loads((Path(checkout) / name).read_text(encoding="utf-8"))["entries"]
        missing = sum(patch[key] not in entries for patch in surge)
        if missing:
            behind.append(f"{name} に無い Surge XT の音色が {missing} 件（{command}）")
    return behind


def undistributed():
    """配布先 repo の未 commit・未 push。"""
    checkout = distribution_checkout()
    if not checkout:
        return []

    def git(*args):
        return subprocess.run(
            ["git", "-C", checkout, *args], capture_output=True, encoding="utf-8", timeout=TIMEOUT_SECONDS,
        ).stdout.strip()

    waiting = []
    if git("status", "--short", "--", "cmrt-portable", "*.json"):
        waiting.append("cat-music-patterns: 配布データが未 commit")
    if git("log", "--oneline", "@{upstream}..HEAD"):
        waiting.append("cat-music-patterns: 未 push の commit がある")
    return waiting


def main():
    sys.stdout.reconfigure(encoding="utf-8", line_buffering=True)
    with ThreadPoolExecutor(len(PLUGINS)) as pool:
        built = pool.submit(built_versions)
        results = list(pool.map(check, PLUGINS))
    todo = {HUMAN: [], CLAUDE: []}
    unknown = []
    rows = []
    for (name, _, _, _, owner, how), found, latest, note in results:
        plugin_id, version = found or ("", "")
        if note == "更新あり":
            detail = f"（{how}）" if how else ""
            todo[owner].append(f"{name} {version or '版の表示なし'} → {latest} を入れる{detail}")
        elif note:
            unknown.append(f"{name} {version}: {note}")
        versions = built.result().get(f"id:{plugin_id}")
        if versions and versions != {version}:
            old = ", ".join(sorted(str(v) for v in versions - {version}))
            todo[CLAUDE].append(f"{name} {version} で catalog を構築する（今は {old} の判定）")
        rows.append(f"  {name}: {version or '-'} / 最新 {latest or '?'}")
    todo[CLAUDE] += surge_tables_behind()
    todo[HUMAN] += undistributed()

    for owner in (HUMAN, CLAUDE):
        print(f"残り作業（{owner}）: {len(todo[owner])}件")
        for item in todo[owner]:
            print(f"  - {item}")
    print(f"確認できないもの: {len(unknown)}件")
    for item in unknown:
        print(f"  - {item}")
    print("導入済み / 最新")
    print("\n".join(rows))


if __name__ == "__main__":
    if sys.argv[1:2] == ["--descriptor"]:
        print_descriptor(sys.argv[2])
    else:
        main()
