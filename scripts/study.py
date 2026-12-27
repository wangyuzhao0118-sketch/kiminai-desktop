#!/usr/bin/env python3
"""Build the offline study page used by the desktop app and optional browser demos."""
import argparse
import base64
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "target"
STYLES = ["vendor/katex.min.css", "study.css", "matrix.css"]
SCRIPTS = [
    "vendor/katex.min.js", "trace.js", "core.js", "lessons.js",
    "matrix-math.js", "matrix.js", "experiments.js", "program.js",
    "inline.js", "app.js",
]


def read(name):
    return (ROOT / "study" / name).read_text(encoding="utf-8")


def study_page():
    notices = "\n".join(read(p) for p in ("vendor/LICENSE", "vendor/OFL.txt"))
    css = "/* KaTeX 0.16.22 and fonts\n" + notices + "*/\n"
    css += "\n".join(map(read, STYLES))
    js = "\n;\n".join(map(read, SCRIPTS))
    if "*/" in notices or "</style" in css.lower() or "</script" in js.lower():
        raise ValueError("Unexpected closing tag in study resources")
    return read("index.html").replace("/*CSS*/", css).replace("/*JS*/", js)


def preview_pages(page):
    # Embed the sound bank once per outer page, shared by all its inline cards.
    assets = ROOT / "assets"
    bank = json.loads((assets / "cues.json").read_bytes())
    for name, entry in bank.items():
        wav = (assets / "cues" / (name + ".wav")).read_bytes()
        entry.append(base64.b64encode(wav).decode("ascii"))
    audio = read("browser-sound.js").replace("/*CUES*/", json.dumps(bank))
    if "</script" in audio.lower():
        raise ValueError("Unexpected closing tag in audio script")
    audio = '<script nonce="kiminaiStudy1">' + audio + "</script>\n"
    yield "playground.html", page.replace("</body>", audio + "</body>")

    source = json.dumps(page, ensure_ascii=False).replace("<", r"\u003c")
    template = read("answer.html").replace("<!--SOUND-->", audio)
    yield "gradient.html", template.replace("/*BUNDLE*/", source)
    header, tail = template.split("<header>", 1)
    controls = tail.split("<footer>", 1)[1].split("/*EXAMPLE*/", 1)[0]
    body, actions = read("matrix-demo.html").split("<!--EXAMPLE-->")
    header = header.replace("为什么梯度下降会越走越远？", "右上角的 7 是怎么算的？")
    matrix = header + body + "<footer>" + controls + actions
    yield "matrix.html", matrix.replace("/*BUNDLE*/", source)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--demo", action="store_true", help="同时生成离线交互示例")
    args = parser.parse_args()
    OUT.mkdir(parents=True, exist_ok=True)
    page = study_page()
    (OUT / "study.html").write_text(page, encoding="utf-8")
    if args.demo:
        for name, html in preview_pages(page):
            (OUT / name).write_text(html, encoding="utf-8")
