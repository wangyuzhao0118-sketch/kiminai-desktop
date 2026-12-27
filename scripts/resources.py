#!/usr/bin/env python3
"""Check the service manifest, then stage only known application resources."""
import argparse
import hashlib
import json
import re
import shutil
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
CORE = ROOT / "Core"
FILES = """
README.md background.py claude.py coach.py corectl.py days.py guide.md
manage.py memory.py notes.py peer.py recall.py routing.py runtime.py
server.py setup.py start.sh status-line.py tasks.py todo.py version.txt voice.py
""".split()


def regular(path):
    if not path.is_file() or path.is_symlink():
        raise SystemExit(f"缺少文件或遇到符号链接 {path}")
    return path


def manifest(update):
    current = {
        name: hashlib.sha256(regular(CORE / name).read_bytes()).hexdigest()
        for name in FILES
    }
    path = CORE / "manifest.json"
    if update:
        if path.is_symlink():
            raise SystemExit("拒绝写入符号链接")
        path.write_text(json.dumps(current, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    elif json.loads(regular(path).read_bytes()) != current:
        raise SystemExit("Core 文件与清单不符。核对修改后运行 python3 scripts/resources.py --update")


def stage(dest):
    service = dest / "Core"
    service.mkdir()
    for name in [*FILES, "manifest.json"]:
        shutil.copy(regular(CORE / name), service)
    assets = ROOT / "assets"
    for path in (ROOT / "target/study.html", assets / "AppIcon.icns", assets / "cues.json",
                 ROOT / "LICENSE", ROOT / "NOTICE"):
        shutil.copy(regular(path), dest)
    sounds = dest / "cues"
    sounds.mkdir()
    for name in json.loads((assets / "cues.json").read_bytes()):
        if not re.fullmatch(r"[a-z0-9-]+", name):
            raise SystemExit("音效名称不合法")
        shutil.copy(regular(assets / "cues" / (name + ".wav")), sounds)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    action = parser.add_mutually_exclusive_group()
    action.add_argument("--update", action="store_true", help="重建服务清单")
    action.add_argument("--stage", type=Path, help="复制资源到新的应用目录")
    args = parser.parse_args()
    manifest(args.update)
    if args.stage:
        stage(args.stage)
