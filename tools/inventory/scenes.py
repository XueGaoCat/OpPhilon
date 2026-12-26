"""Read the Unity build list and object trees without extracting APK assets.

Run `python tools/inventory/scenes.py [path/to/file.apk]` from the project root.
The parser targets the little-endian, stripped Unity 2022.3 files in 4.1.0-162.
"""

from collections import defaultdict
from pathlib import Path
import re
from struct import unpack_from
import sys
from zipfile import ZipFile


DATA = "assets/bin/Data/"
OUT = Path("target/inventory")


def u32(data, pos):
    return unpack_from("<I", data, pos)[0]


def string(data, pos):
    size = u32(data, pos)
    return data[pos + 4:pos + size + 4].decode("utf-8")


def objects(data):
    if unpack_from(">I", data, 8)[0] != 22 or data[16]:
        raise ValueError("Expected little-endian SerializedFile version 22")
    start = unpack_from(">Q", data, 32)[0]
    pos = data.index(0, 48) + 5
    if data[pos]:
        raise ValueError("This reader only supports stripped type trees")
    type_count = u32(data, pos + 1)
    pos += 5
    types = []
    for _ in range(type_count):
        typ = u32(data, pos)
        types.append(typ)
        pos += 23 + (16 if typ == 114 else 0)
    count = u32(data, pos)
    pos = (pos + 7) & ~3
    for _ in range(count):
        object_id, offset, size, index = unpack_from("<qQII", data, pos)
        yield object_id, types[index], data[start + offset:start + offset + size]
        pos += 24


def scenes(apk):
    for _, typ, data in objects(apk.read(DATA + "globalgamemanagers")):
        if typ == 141:  # BuildSettings
            pos = 4
            for i in range(u32(data, 0)):
                yield i, string(data, pos)
                pos = (pos + u32(data, pos) + 7) & ~3
            return
    raise ValueError("No BuildSettings object")


def hierarchy(level, scripts):
    names, transforms, annotations = {}, {}, defaultdict(list)
    roots = []
    for pid, typ, obj in objects(level):
        if typ == 1:  # GameObject
            name = string(obj, 8 + u32(obj, 0) * 12)
            names[pid] = name if obj[-1] else name + " [inactive]"
        elif typ in (4, 224):  # Transform, RectTransform
            n = u32(obj, 52)
            go = u32(obj, 4)
            children = [u32(obj, 60 + i * 12) for i in range(n)]
            if u32(obj, 60 + n * 12) == 0:
                roots.append(pid)
            transforms[pid] = go, children
            if typ == 224:
                values = unpack_from("<10f", obj, 68 + n * 12)
                fields = ("anchorMin", "anchorMax", "pos", "size", "pivot")
                rect = " ".join(f"{k}=({x:.5g},{y:.5g})"
                                for k, x, y in zip(fields, values[::2], values[1::2]))
                annotations[go].append(rect)
        elif typ == 114:  # MonoBehaviour
            go, script = u32(obj, 4), scripts.get(u32(obj, 20), "?")
            annotations[go].append(script)
            # Persistent Unity button callbacks contain a serialized method name.
            if script in {"Button", "Toggle", "Slider"}:
                for match in re.finditer(rb"UnityEngine\.Object, UnityEngine", obj):
                    start = match.start()
                    # Between the method and the type name are the call mode,
                    # object PPtr and string length (4 + 12 + 4 bytes).
                    for pos in range(start - 28, max(start - 112, 0), -4):
                        size = u32(obj, pos)
                        if pos + 4 + ((size + 3) & ~3) != start - 20:
                            continue
                        method = obj[pos + 4:pos + 4 + size]
                        if re.fullmatch(rb"[A-Za-z_][A-Za-z0-9_]*", method):
                            annotations[go].append("→ " + method.decode())
                            break

    def visit(tid, depth):
        go, children = transforms[tid]
        yield "  " * depth + names[go] + "    " + " | ".join(annotations[go])
        for child in children:
            yield from visit(child, depth + 1)

    for root in roots:
        yield from visit(root, 0)


def main(path):
    OUT.mkdir(parents=True, exist_ok=True)
    with ZipFile(path) as apk:
        scripts = {pid: string(raw, 0) for pid, typ, raw in
                   objects(apk.read(DATA + "globalgamemanagers.assets")) if typ == 115}
        rows = ["index\tasset\tgame_objects\tcallbacks"]
        for i, scene in scenes(apk):
            lines = list(hierarchy(apk.read(f"{DATA}level{i}"), scripts))
            (OUT / f"{i:02d}-{Path(scene).stem}.txt").write_text(
                "\n".join(lines) + "\n", encoding="utf-8")
            callbacks = sorted(set(re.findall(r"→ (\w+)", "\n".join(lines))))
            rows.append(f"{i}\t{scene}\t{len(lines)}\t{', '.join(callbacks)}")
        (OUT / "scenes.tsv").write_text("\n".join(rows) + "\n", encoding="utf-8")
        print(f"Read {len(rows) - 1} Unity scenes into {OUT}")


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "素材/Phigros-4.1.0-162.apk")
