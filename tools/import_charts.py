"""Import the user's SP, DL and LY packs without changing the 4.1 catalog.

Only connector-listed files under the three named folders are read. No archive
paths are used as destination filenames. Stored music, artwork and chart data
remain the user's originals. Run examples/prepare_charts.rs for render caches.
"""
from argparse import ArgumentParser
from collections import Counter
from pathlib import Path
from zipfile import ZipFile
import hashlib
import json
import re
import unicodedata

ROOT = Path(__file__).resolve().parents[1]
EXTRA = ROOT / "assets/extra"
RANKS = ("EZ", "HD", "IN", "AT")
CHAPTERS = {"SP": ("ExtraSP", "SP"), "DL": ("ExtraDL", "Deleted")}

def text(data):
    for charset in ("utf-8-sig", "gb18030", "utf-16"):
        try:
            return data.decode(charset)
        except UnicodeDecodeError:
            pass
    raise ValueError("Cannot decode the metadata")

def key(s):
    return unicodedata.normalize("NFC", s.strip()).casefold()

def member(pack, extensions):
    options = [o for o in pack.infolist() if not o.is_dir() and
               Path(o.filename).suffix.lower() in extensions and "__MACOSX" not in o.filename]
    if len(options) != 1 or options[0].file_size > 128 * 1024 * 1024:
        raise ValueError(f"Expected a single {extensions} member in {pack.filename}")
    return options[0]

def path_string(path):
    return path.relative_to(ROOT).as_posix()

def save(path, data, refresh):
    if refresh or not path.is_file():
        path.parent.mkdir(exist_ok=True, parents=True)
        temp = path.with_suffix(path.suffix + ".part")
        temp.write_bytes(data)
        temp.replace(path)
    return path_string(path)

def read_meta(pack):
    raw = text(pack.read(member(pack, [".txt"])))
    fields = {}
    for s in raw.splitlines():
        k, sep, value = s.partition(":")
        if sep:
            fields[k.strip().lower()] = value.strip()
    return fields

def parse_header(chart):
    if "BPMList" in chart:
        fmt = "RPE " + str(chart["META"]["RPEVersion"])
        count = sum(not n.get("isFake") for l in chart["judgeLineList"] for n in l.get("notes") or [])
    else:
        fmt = "v" + str(chart["formatVersion"])
        count = sum(len(l.get(k) or []) for l in chart["judgeLineList"] for k in ("notesAbove","notesBelow"))
    if not count:
        raise ValueError("Empty chart")
    return fmt, count

def main():
    parser = ArgumentParser()
    parser.add_argument("--source", type=Path, default=Path("D:/Charts"))
    parser.add_argument("--refresh", action="store_true", help="Replace existing imported files, including artwork")
    args = parser.parse_args()
    base = json.loads((ROOT / "assets/catalog.json").read_text("utf-8-sig"))
    match = {key(s["id"].rsplit(".", 1)[0]): s for s in base}
    songs, legacy, check, media = {}, [], [], {}
    used = set()
    for group in ("SP","DL","LY"):
        source = args.source / group
        connector = json.loads((source / "connector.json").read_text("utf-8-sig"))
        for filename, mapping in connector.items():
            if Path(filename).name != filename:
                raise ValueError(f"Not a local archive name: {filename}")
            ident = mapping["basedOn"]
            original = match.get(key(ident))
            if group == "LY" and original is None:
                raise ValueError(f"No original song for {filename} ({ident})")
            ref = group + "." + ident
            # Stable human-readable ASCII prefix, plus a collision-safe suffix.
            tag = re.sub("[^A-Za-z0-9._-]", "", ident)[:32]
            suffix = hashlib.sha256(ident.encode("utf-8")).hexdigest()[:10]
            folder = EXTRA / group / f"{tag or 'song'}-{suffix}"
            with ZipFile(source / filename) as pack:
                info = read_meta(pack)
                level = info["level"]
                diff = "SP" if group == "SP" else "Legacy" if group == "LY" else level.split()[0]
                if group == "DL" and diff not in RANKS:
                    raise ValueError((filename,level))
                if (ref, diff) in used:
                    raise ValueError(f"Duplicate chart {ref} {diff}")
                used.add((ref, diff))
                rating = re.search(r"Lv\.\s*(\d+(?:\.\d+)?)",level,re.I)
                chart_file = member(pack,[".json",".pec"])
                chart_bytes = pack.read(chart_file)
                chart_data = json.loads(chart_bytes)
                fmt, count = parse_header(chart_data)
                track = member(pack,[".ogg",".mp3",".wav"])
                music = pack.read(track)
                img = pack.read(member(pack,[".png"]))
                hashes = hashlib.sha256(music).digest(),hashlib.sha256(img).digest()
                if media.setdefault(ref,hashes) != hashes:
                    raise ValueError(f"Different assets between difficulties for {ref}")
                cover = save(folder/"cover.png", img, args.refresh)
                audio = save(folder/("music"+Path(track.filename).suffix.lower()),music,args.refresh)
                blur = path_string(folder/"blur.png")
                path = save(folder/(diff+".json"),chart_bytes,args.refresh)
            chart = dict(difficulty=diff,level=float(rating.group(1)) if rating else 0.,
                         charter=info.get("charter",""),path=path,source=group,format=fmt,notes=count)
            if group == "LY":
                chart.update(cover=cover,blur=blur,audio=audio)
                legacy.append(dict(id=original["id"],chart=chart))
                target=original["id"]
            else:
                chapter,short = CHAPTERS[group]
                target=ref+".0"
                item = songs.setdefault(ref,dict(id=target,title=info["name"],composer=info.get("composer",""),
                    illustrator=info.get("illustrator",""),chapter=chapter,chapter_label=short,
                    cover=cover,thumb=path_string(folder/"thumb.png"),blur=blur,audio=audio,
                    preview_start=0.,preview_end=20.,charts=[]))
                item["charts"].append(chart)
            check.append([group,filename,target,diff,str(chart["level"]),fmt,str(count),path])
    for song in songs.values():
        if song["chapter"]=="ExtraDL":
            song["charts"].sort(key=lambda c:RANKS.index(c["difficulty"]))
    manifest = dict(songs=list(songs.values()),legacy=legacy)
    save(EXTRA/"catalog.json", (json.dumps(manifest, ensure_ascii=False,indent=2)+"\n").encode(),True)
    hdr = ["source","archive","song","difficulty","level","format","notes","chart"]
    report="\n".join("\t".join(r) for r in [hdr]+check)+"\n"
    save(ROOT/"docs/charts.tsv",report.encode("utf-8-sig"),True)
    print(len(songs),"new songs,",len(legacy),"matched LY,",len(check),"charts,",sum(int(r[6]) for r in check),"notes")
    print(Counter(r[5] for r in check))

if __name__=="__main__":
    main()
