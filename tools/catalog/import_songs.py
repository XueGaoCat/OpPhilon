"""Build the run-time song index from the supplied 4.1.0-162 APK and local audio library.
Requires UnityPy 1.25.4. Original filenames in the anonymous WAV export do not identify songs.
"""
import argparse
import base64
import collections
import gc
import json
from pathlib import Path
import re
import struct
import wave
import zipfile
import UnityPy
from UnityPy.helpers.ResourceReader import get_resource_data

root = Path(__file__).resolve().parents[2]
parser = argparse.ArgumentParser()
parser.add_argument("--apk", type=Path, default=root / "素材/Phigros-4.1.0-162.apk")
parser.add_argument("--source", type=Path, default=Path("D:/Phigros"))
parser.add_argument("--refresh", action="store_true")
parser.add_argument("--order-only", action="store_true", help="Update the All Songs order, keep existing media and chart edits")
args = parser.parse_args()
apk = zipfile.ZipFile(args.apk)

def number(data, position=0):
    return struct.unpack_from("<i", data, position)[0]

def addressables():
    catalog = json.loads(apk.read("assets/aa/catalog.json"))
    keys, entries, buckets = [base64.b64decode(catalog[k]) for k in
        ("m_KeyDataString", "m_EntryDataString", "m_BucketDataString")]
    names = []
    pos = 4
    for _ in range(number(buckets)):
        k, n = struct.unpack_from("<ii", buckets, pos)
        indices = struct.unpack_from(f"<{n}i", buckets, pos + 8)
        pos += 8 + 4*n
        value = ""
        if keys[k] in (0, 1):
            value = keys[k+5:k+5+number(keys,k+1)].decode("utf-16le" if keys[k] else "utf-8")
        names.append((value, indices))
    records = list(struct.iter_unpack("<7i", entries[4:]))
    paths = {}
    for path, indices in names:
        if not path.startswith("Assets/Tracks/"):
            continue
        dep = names[records[indices[0]][2]][1][0]
        bundle = catalog["m_InternalIds"][records[dep][0]].split("/")[-1]
        paths[path[14:]] = "assets/aa/Android/" + bundle
    return paths

paths = addressables()
data = apk.read("assets/bin/Data/level0")

def string(p):
    size = number(data, p)
    if size < 0 or size > 1024:
        raise ValueError(size)
    return data[p+4:p+4+size].decode(), p+4+((size+3)//4)*4

def strings(pos, count):
    vals = []
    if not 0 <= count <= 12:
        raise ValueError(count)
    for _ in range(count):
        val, pos = string(pos)
        vals.append(val)
    return vals, pos

def get_info(song_id):
    for match in re.finditer(re.escape(song_id.encode()), data[123100:233680]):
        p = match.start() + 123096
        if p % 4 or number(data, p) != len(song_id.encode()):
            continue
        names, p = strings(p, 4)
        n = number(data, p)
        if not 0 < n < 10:
            continue
        ratings = [round(f, 1) for f in struct.unpack_from(f"<{n}f", data, p+4)]
        art, p = string(p+4+n*4)
        charters, p = strings(p+4, number(data, p))
        composer, p = string(p)
        diffs, p = strings(p+4, number(data, p))
        preview = struct.unpack_from("<2f", data, p)
        return dict(id=song_id, title=names[2].strip(), composer=composer, illustrator=art,
                    preview_start=round(preview[0], 3), preview_end=round(preview[1], 3)), {
                    d: (r, c) for d, r, c in zip(diffs, ratings, charters)}
    raise ValueError(song_id)

def groups():
    pos = 102216
    for j in range(35):
        (ch, _, _, short), pos = strings(pos, 4)
        n = number(data, pos)
        pos += 4
        for _ in range(n):
            name, pos = string(pos)
            _, pos = strings(pos+8, number(data, pos+4))
            pos += 8
            yield ch, short, name
        if j != 34:
            title = re.search(rb"\\Chapter\w+Title", data[pos:]).start()+pos-4
            pos = next(p for p in range(pos, title, 4) if 0 < number(data,p) < 128 and
                       4+((number(data,p)+3)//4)*4 == title-p)
    yield "Introduction", "Introduction", "Introduction"

def resource(name, kind):
    env = UnityPy.load(apk.read(paths[name]))
    return next(o for o in env.objects if o.type.name == kind).read()

def picture(name, out):
    if args.refresh or not out.exists():
        tex = resource(name, "Texture2D")
        tex.image.save(out, compress_level=2)
    return out.relative_to(root).as_posix()

wavs = collections.defaultdict(list)
for file in (args.source / "AudioClip").glob("music*.wav"):
    with wave.open(str(file), "rb") as track:
        wavs[(track.getnframes(), track.getframerate(), track.getnchannels())].append(file)

def audio(name, out):
    clip = resource(name, "AudioClip")
    r = clip.m_Resource
    header = get_resource_data(r.m_Source, clip.object_reader.assets_file, r.m_Offset, 68)
    assert header[:4] == b"FSB5" and number(header, 4) == 1
    samples = struct.unpack_from("<Q", header, 60)[0] >> 34
    candidates = wavs[(samples, clip.m_Frequency, clip.m_Channels)]
    # Random variants can have the exact same sample count. Use their own APK track,
    # never an arbitrarily chosen file when more than one candidate exists.
    if len(candidates) == 1:
        return candidates[0].resolve().as_posix()
    if args.refresh or not out.exists():
        out.write_bytes(next(iter(clip.samples.values())))
    return out.relative_to(root).as_posix()

def media(song_id, out, ratings):
    out.mkdir(parents=True, exist_ok=True)
    prefix = song_id + "/"
    entry = dict(audio=audio(prefix+"music.wav", out/"music.wav"), charts=[])
    for suffix in ("", "_EZ", "_HD", "_IN", "_AT"):
        if prefix+"Illustration"+suffix+".jpg" not in paths:
            continue
        images = {key: picture(prefix+base+suffix+".jpg", out/(key+suffix+".png"))
                  for key, base in [("cover", "Illustration"), ("blur", "IllustrationBlur"),
                                    ("thumb", "IllustrationLowRes")]}
        if "cover" not in entry:
            entry.update(images)
        if suffix:
            entry[suffix] = images
    for diff in ["EZ", "HD", "IN", "AT", "Legacy", "SP", "EZ_Error", "HD_Error", "IN_Error"]:
        key = prefix+"Chart_"+diff+".json"
        if key not in paths:
            continue
        dest = out / (diff+".json")
        if args.refresh or not dest.exists():
            script = resource(key, "TextAsset").m_Script
            dest.write_bytes(script.encode("utf8", "surrogateescape"))
        level, charter = ratings.get(diff.split("_")[0], (0, ""))
        chart = dict(difficulty=diff, level=level, charter=charter, path=dest.relative_to(root).as_posix())
        if prefix+"music_"+diff+".wav" in paths:
            chart["audio"] = audio(prefix+"music_"+diff+".wav", out/("music_"+diff+".wav"))
        chart.update(entry.pop("_"+diff, {}))
        entry["charts"].append(chart)
    assert entry["charts"], song_id
    return entry

def save_order(result):
    # The All Songs table has its own order. It differs even within Legacy.
    # Do not reorder the catalog: existing profiles use its stable indices.
    table = data[123100:233680]
    def index(s):
        ident = s["id"].encode()
        pos = table.index(struct.pack("<I", len(ident)) + ident)
        assert pos % 4 == 0
        return pos
    ordered = [s["id"] for s in sorted(result, key=index) if s["chapter"] != "Introduction"]
    assert len(ordered) == len(set(ordered)) == 329
    (root / "assets/song_order.json").write_text(json.dumps(ordered, ensure_ascii=False, indent=2), "utf8")

def main():
    if args.order_only:
        save_order(json.loads((root / "assets/catalog.json").read_text("utf8")))
        return
    ui = root / "assets/ui"
    ui.mkdir(parents=True, exist_ok=True)
    for key in paths:
        if key.startswith("#ChapterCover/") and key.endswith(".jpg"):
            target = ui / (Path(key).stem+".png")
            if not target.is_file():
                picture(key, target)
    result = []
    for i, (chapter, short, song_id) in enumerate(groups()):
        song, ratings = get_info(song_id)
        folder = root / "assets/songs" / f"{i:03}"
        song.update(chapter=chapter, chapter_label=short)
        song.update(media(song_id, folder, ratings))
        if song_id == "Random.SobremSilentroom.0":
            song["variants"] = [media(song_id[:-1]+str(k), folder / str(k), ratings) for k in range(1,7)]
        result.append(song)
        if i % 5 == 0:
            gc.collect()
            print(i, song_id, flush=True)
    assert len(result) == 330
    paths_out = [c["path"] for s in result for v in [s] + s.get("variants", []) for c in v["charts"]]
    assert len(paths_out) == len([k for k in paths if "/Chart_" in k])
    print(len(result), "tracks", len(paths_out), "charts")
    save_order(result)
    (root / "assets/catalog.json").write_text(json.dumps(result, ensure_ascii=False, indent=2), "utf8")

if __name__ == "__main__":
    main()

