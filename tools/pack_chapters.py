"""Plan the independent chapter archives for an OpPhilon AssetsPack."""
from __future__ import annotations

import json
import re
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from zipfile import ZipFile


@dataclass
class PackedFile:
    archive: ZipFile
    name: str
    size: int

    def read(self):
        return self.archive.read(self.name)


def from_archive(archive):
    manifest = json.loads(archive.read("assetspack.json"))
    if manifest.get("format", 1) != 1:
        raise ValueError("请选择旧版完整资源包")
    entries = {}
    for item in archive.infolist():
        name = item.filename
        if item.is_dir() or not name.startswith("assets/"):
            continue
        if ("\\" in name or ":" in name or ".." in name.split("/")
                or name != str(PurePosixPath(name)) or name in entries):
            raise ValueError(f"无效的资源包路径 {name}")
        entries[name] = PackedFile(archive, name, item.file_size)
    return manifest, entries


def encode(obj):
    return json.dumps(obj, ensure_ascii=False, separators=(",", ":")).encode()


def decode(source):
    if isinstance(source, Path):
        source = source.read_bytes()
    elif not isinstance(source, bytes):
        source = source.read()
    return json.loads(source)


def references(value):
    if isinstance(value, list):
        for item in value:
            yield from references(item)
    elif isinstance(value, dict):
        for key, item in value.items():
            if key in ("cover", "thumb", "blur", "audio", "path") and item:
                yield item
            else:
                yield from references(item)


# Event clips travel with the chapter that unlocks them. Menu tracks and
# all chapter card illustrations are available immediately after base setup.
def event_owner(path):
    if path.startswith("assets/video/"):
        name = PurePosixPath(path).stem
        if name.startswith("Spas_"):
            return "MainStory5"
        if name.startswith("Iga_"):
            return "MainStory6"
        if name.startswith(("Rrharil_", "TimeReverse_")):
            return "MainStory7"
        if name.startswith(("321_", "DF_", "QD")):
            return "MainStory8"
        if name.startswith(("ds ", "AfterDeduction", "ToPhase2")):
            return "MainStory9"
    if path.startswith("assets/sfx/"):
        name = PurePosixPath(path).stem
        if name in ("FakeAboutUs0", "IgalltaUnlock0", "Clock"):
            return {"FakeAboutUs0": "MainStory5", "IgalltaUnlock0": "MainStory6",
                    "Clock": "MainStory7"}[name]
        if name.startswith(("openChapter9", "拼图", "演绎", "地图解锁", "课题组", "输入密码", "文字浮现")):
            return "MainStory9"
    return None


def split(entries, version, game):
    """Return (chapter ID or None for base, label, files) in install order."""
    original = decode(entries["assets/catalog.json"])
    extra = decode(entries.get("assets/extra/catalog.json", b"{}"))
    songs = original + extra.get("songs", [])
    by_id = {s["id"]: s for s in songs}
    if not original or len(songs) != len(by_id):
        raise ValueError("曲目列表为空或有重复 ID")
    for attachment in extra.get("legacy", []):
        song = by_id[attachment["id"]]
        if any(c.get("source") == "LY" for c in song["charts"]):
            raise ValueError(f"重复的 Legacy 谱面 {song['id']}")
        song["charts"].append(attachment["chart"])

    index = dict(version=version, game=game, original_count=len(original),
                 order=list(by_id), chapters=[], media={})
    groups = defaultdict(list)
    files = defaultdict(dict)
    assigned = set()

    def assign(group, path):
        # Copy cross-chapter dependencies to both chapters, never require
        # another optional pack. The ZIP writer deduplicates within each pack.
        files[group][path] = entries[path]
        assigned.add(path)

    for song in songs:
        chapter = song["chapter"]
        if not re.fullmatch("[A-Za-z0-9_-]{1,64}", chapter) or chapter in ("Phira", "Custom", "AllSong", "Base"):
            raise ValueError(f"无效的章节 ID {chapter}")
        if not song["charts"]:
            raise ValueError(f"没有谱面 {song['id']}")
        group = None if chapter == "Introduction" else chapter
        groups[group].append(song)
        for path in references(song):
            assign(group, path)
            for side in (str(PurePosixPath(path).with_suffix(".blockAreaList.json")),
                         path + ".thumb.jpg", path + ".blur.jpg"):
                if side in entries:
                    assign(group, side)
    if not groups.get(None) or len(groups) < 2:
        raise ValueError("拆分资源包需要教学谱面和至少一个章节")
    labels = {None: "必备底包", "ExtraSP": "特殊难度 精选集", "ExtraDL": "已删除曲目"}
    for chapter, items in groups.items():
        files[chapter]["assets/catalog.json"] = encode(items)
        if chapter:
            labels.setdefault(chapter, items[0]["chapter_label"])
            index["chapters"].append(dict(id=chapter, label=labels[chapter],
                                          songs=[s["id"] for s in items]))
    if "assets/charts-index.json" in entries:
        report = decode(entries["assets/charts-index.json"])
        for chapter in groups:
            records = [item for item in report if item[-1] in files[chapter]]
            if records:
                files[chapter]["assets/charts-index.json"] = encode(records)

    for path in entries:
        if path in assigned or path in ("assets/catalog.json", "assets/extra/catalog.json",
                                        "assets/chapters.json", "assets/charts-index.json"):
            continue
        if path.startswith(("assets/songs/", "assets/audio/", "assets/extra/", "assets/pack/")):
            # Leftover generated media and working copies must never leak into base.
            continue
        owner = event_owner(path)
        if owner in groups and owner:
            index["media"][path] = owner
        else:
            owner = None
        assign(owner, path)
    files[None]["assets/chapters.json"] = encode(index)
    return [(g, labels[g], files[g]) for g in [None, *filter(None, groups)]]
