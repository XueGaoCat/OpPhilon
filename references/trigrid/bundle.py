"""Make this snapshot usable on file://. The downloaded sources stay unchanged."""
from base64 import b64encode
from pathlib import Path
import json

root = Path(__file__).resolve().parent

def read(name):
    return (root / name).read_text(encoding="utf-8")

page = read("trigrid_preview.html")
for name in ["glshader_ext", "canvas2d_ext"]:
    path = f"js/{name}.js"
    page = page.replace(f'<script src="./{path}"></script>', f'<script>\n{read(path)}\n</script>')

page = page.replace('await (await fetch("./shaders/trigrid.glsl")).text()',
                    json.dumps(read("shaders/trigrid.glsl")))
for name in ["TriGridBase", "AllSongBlur"]:
    path = f"resources/{name}.png"
    data = b64encode((root / path).read_bytes()).decode("ascii")
    page = page.replace(f"./{path}", f"data:image/png;base64,{data}")
assert 'fetch("./' not in page and 'src="./' not in page and page.count("data:image/png;") == 2
header = """<!doctype html>
<meta charset="utf-8"><title>TriGrid preview • qaq_fei</title>
<style>body{font:14px system-ui;background:#f6f6f6;margin:16px}canvas{display:block;margin-top:16px;width:min(100%,1920px);height:auto}input{vertical-align:middle}#settings{display:flex;flex-wrap:wrap;gap:4px 14px}#settings>div{min-width:46%}</style>
"""
notice = "<!-- Offline copy of https://qaqfei.github.io/phispler/src/trigrid_preview.html\n" + read("LICENSE") + "\n-->\n"
(root / "preview-offline.html").write_text(header + notice + page, encoding="utf-8")
