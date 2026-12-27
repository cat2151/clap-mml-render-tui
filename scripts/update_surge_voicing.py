"""cat-music-patterns の surge-xt-patch-voicing.json を、今の catalog の Surge XT 音色に合わせる。

    python scripts/update_surge_voicing.py [--all] [--jobs N]

表に無い音色だけを play server の `probe-voicing` で測って足し、catalog から消えた音色を落とす。
`--all` は全音色を測り直す。測れなかった音色は表に入れず、最後に並べる。
"""

import argparse
import json
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor, as_completed
from pathlib import Path

SURGE = "id:org.surge-synth-team.surge-xt"
REPOS = Path(__file__).resolve().parents[2]
TABLE = REPOS / "cat-music-patterns" / "surge-xt-patch-voicing.json"
SERVER = REPOS / "clap-mml-play-server" / "target" / "release" / "clap-mml-realtime-play-server.exe"
CATALOG = Path(os.environ["LOCALAPPDATA"]) / "clap-mml-render-tui" / "patch-catalog" / "cache" / "catalog.json"
SAVE_INTERVAL = 50


def probe(display):
    try:
        done = subprocess.run([str(SERVER), "probe-voicing", "--patch", display + ":", "--json"],
                              stdin=subprocess.DEVNULL, capture_output=True, text=True,
                              encoding="utf-8", errors="replace", timeout=120)
    except subprocess.TimeoutExpired:
        return None, "timeout"
    start = done.stdout.rfind("\n{\n") + 1
    try:
        decision = json.loads(done.stdout[start:])["decision"].lower()
    except (ValueError, KeyError):
        lines = done.stderr.strip().splitlines()
        return None, lines[-1] if lines else f"exit {done.returncode}"
    return (decision, "") if decision in ("mono", "poly") else (None, decision)


def save(entries):
    temporary = TABLE.with_suffix(".tmp")
    text = json.dumps({"entries": entries}, ensure_ascii=False, indent=2) + "\n"
    temporary.write_text(text, encoding="utf-8", newline="\n")
    temporary.replace(TABLE)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--all", action="store_true")
    parser.add_argument("--jobs", type=int, default=3)
    parser.add_argument("--limit", type=int)
    args = parser.parse_args()
    patches = json.loads(CATALOG.read_text(encoding="utf-8"))["patches"]
    current = {p["audio"]["normalized_display"]: p["audio"]["reference"]["display"]
               for p in patches if p["audio"]["reference"]["plugin"] == SURGE}
    if not current:
        sys.exit("catalog に Surge XT の音色がない")
    before = json.loads(TABLE.read_text(encoding="utf-8"))["entries"]
    entries = {k: v for k, v in before.items() if k in current}
    targets = [k for k in current if args.all or k not in entries][: args.limit]
    print(f"catalog {len(current)}、消す {len(before) - len(entries)}、測る {len(targets)}", flush=True)
    failed, changed = [], 0
    with ThreadPoolExecutor(args.jobs) as pool:
        running = {pool.submit(probe, current[k]): k for k in targets}
        for count, future in enumerate(as_completed(running), 1):
            key = running[future]
            decision, reason = future.result()
            if decision is None:
                failed.append((key, reason))
            else:
                changed += key in entries and entries[key] != decision
                entries[key] = decision
            if count % SAVE_INTERVAL == 0:
                save(entries)
                print(f"{count}/{len(targets)}", flush=True)
    save(entries)
    print(f"表 {len(entries)} 件、判定が変わった {changed} 件、測れなかった {len(failed)} 件")
    for key, reason in sorted(failed):
        print(f"  {key}: {reason[:160]}")


if __name__ == "__main__":
    main()
