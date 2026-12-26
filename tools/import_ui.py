"""Import the local development assets used by the Rust front end (4.1.0 build 162)."""
import argparse
import json
from pathlib import Path
import re
import shutil
import struct
import zipfile

root = Path(__file__).resolve().parents[1]
args = argparse.ArgumentParser()
args.add_argument("--source", type=Path, default=Path("D:/Phigros"))
args.add_argument("--hit-sheet", type=Path,
                  default=Path("D:/Phigros_V1.6.11_clone/新建文件夹/Texture2D/未标题-1.png"))
args.add_argument("--refresh", action="store_true", help="Replace existing fonts, sprites, video and audio")
args.add_argument("--apk", type=Path, default=root / "素材/Phigros-4.1.0-162.apk")
params = args.parse_args()
assets = root / "assets"
apk = zipfile.ZipFile(params.apk)
base = "assets/bin/Data/"
for sub in ("ui", "font", "sfx", "video", "fx"):
    (assets / sub).mkdir(exist_ok=True, parents=True)

def save(name, obj):
    (assets / (name + ".json")).write_text(json.dumps(obj, ensure_ascii=False, indent=2), "utf-8")

def copy(subdir, source, dest):
    src = params.source / subdir / source
    dst = assets / dest
    if params.refresh or not dst.exists():
        shutil.copyfile(src, dst)

def strings(data):
    for pos in range(0, len(data) - 4, 4):
        size, = struct.unpack_from("<I", data, pos)
        if not 1 <= size <= len(data) - pos - 4:
            continue
        try:
            value = data[pos + 4:pos + 4 + size].decode()
        except UnicodeDecodeError:
            continue
        if value.strip() and "\0" not in value:
            yield pos, value

def main():
    dst = assets / "fx/hit-1.6.11.png"
    if params.refresh or not dst.exists():
        sheet = params.hit_sheet
        if not sheet.is_file():
            sheet = params.source / "Texture2D/未标题-1.png"
        if sheet.is_file():
            shutil.copyfile(sheet, dst)
        else:
            print("Classic hit sheet missing. The square style will be used.")
    # The database is an ordinary Unity serialized string table with five translations.
    db = b"".join(apk.read(base + "sharedassets22.assets.split" + str(i))
                  for i in range(100) if base + "sharedassets22.assets.split" + str(i) in apk.namelist())
    pos = db.index(b"CollectionDatabase") + 20

    def integer():
        nonlocal pos
        value, = struct.unpack_from("<i", db, pos)
        pos += 4
        return value

    def string():
        nonlocal pos
        count = integer()
        assert 0 <= count < 100000
        value = db[pos:pos + count].decode()
        pos += (count + 3) & ~3
        return value

    def zh():
        return [string() for _ in range(5)][0]

    files = []
    for index in range(integer()):
        key = string()
        part, song, _ = integer(), integer(), integer()
        title, date = zh(), string()
        integer()
        author, category = zh(), string()
        integer()
        body = zh().replace("\\n\n", "\n").replace("\\n", "\n").replace("\r", "")
        integer()
        extra = zh()
        # Leave out story material pertaining to Chapters VIII and IX.
        if 40 <= song < 100 or index >= 459:
            continue
        if 301 <= index <= 337:
            folder = 12
        elif abs(song) >= 20001:
            song = abs(song)
            folder = 7 + (1 if song <= 20005 else 2 if song <= 20011 else 3 if song <= 20016 else 4)
        elif song == 0:
            # The first poem fragments and first recorder precede song 1.
            folder = 1
        elif song < 0:
            folder = 0
        else:
            folder = next(i + 1 for i, end in enumerate([5, 10, 15, 20, 25, 31, 39]) if song <= end)
        files.append(dict(id=key, part=part, folder=folder, title=title, date=date, author=author,
                          category=category, body=re.sub(r"</?(?:size|color|b|i|material|quad)(?:=[^>]+)?>", "", body), extra=extra))
    save("collection", files)
    boot = list(strings(apk.read(base + "level0")))
    save("tips", [s for i, s in boot if 266716 <= i < 277900 and len(s) <= 65])
    staff = dict(strings(apk.read(base + "level21")))
    save("credits", [staff[k].replace("\r\n", "\n").replace("\r", "\n").strip()
                     for k in (39816, 58216, 11768, 28968, 47680, 28488)])
    (assets / "licenses.txt").write_text(dict(strings(apk.read(base + "level10")))[80120].strip(), "utf-8")
    # Keep the original file names, so replacements only need to match a name.
    for font, alias in [("Source Han Sans & Saira Hybrid-Regular", "regular"),
                        ("SourceHanSansCN_&_SairaCondensed_Hybrid_Medium", "medium"),
                        ("Saira-SemiBold", "bold")]:
        copy("Font", font + ".ttf", "font/" + alias + ".ttf")
    icons = set("""Phigros|BG|BG #29092|SS4Blur|Logopit_1551599744471|setting|收集品icon|消息|back|backInResault|Random|retry|Resume|Pause|sort|mirror|data|play|UNDO|ReplayOn|ReplayOff|Challenge Start|ChallengeClearBackground|ChallengeFailedBackground|Loading|edit|ToggleListIcon|ToggleSimulateIcon|lock|shop-avatar|shop-illustration|SaturnOSLaunchCenter|SaturnOSLaunchSide|collection-file|白色@5x|金色@5x|彩色@5x|红色@5x|绿色@5x|蓝色@5x|A|B|C|S|V|φ|zh_CN|A15A|B15B|C15C|S15S|V15V|V15FC|phi15phi|F15F|Drag (1)|Tap2|Tap2HL|DragHL|Flick2|Flick2HL|Hold|Hold_Head|Hold_End|Hold2HL_0|Hold2HL_1|Chronostasis|ChronostasisBlur|外环|中环|内环|时|分|秒|Flare|Button_Left|Button_Right|ScoreBar|songsNameBar|Back #21625|Setting #21627|SETTING #21628|Rizline_CN0|JoinQQGuildBanner|JoinQQGuildPromo|RizlinePromoZhHans|Vignette|NEW|NoteRing|百鬼夜行|百鬼夜行-Level|百鬼夜行-LevelOver|ATruthSeeker|CIWSDASE""".split("|"))
    avatars = []
    for file in (params.source / "Sprite").glob("*.png"):
        name = file.stem
        w, h = struct.unpack(">II", file.read_bytes()[16:24]) if not name.startswith("Illustration") else (0, 0)
        if w in (127, 128) and h == 128 and "#" not in name and not name.lower().startswith(("tap", "hitfx", "perfect", "great", "life", "secret", "未标题")):
            avatars.append(name)
            icons.add(name)
        if (w, h) == (1024, 540) or name.startswith(("HitFX_", "life badge")) or re.fullmatch(r"(?:perfect|great)_(?:000[89]\d|0010[0-7])",name):
            icons.add(name)
    for name in icons:
        copy("Sprite", name + ".png", "ui/" + name + ".png")
    save("avatars", sorted(avatars))
    for f in (params.source / "AudioClip").glob("*.wav"):
        if "#" not in f.name and (f.stat().st_size < 840000 or f.stem in ("IgalltaUnlock0", "SaturnOSLaunch")) and not f.stem.startswith("music"):
            copy("AudioClip", f.name, "sfx/" + f.name)
    for name in ("Spas_Unlock", "TimeReverse_Video", "Rrharil_Unlock", "Iga_Loop", "Iga_Main"):
        copy("VideoClip", name + ".mp4", "video/" + name + ".mp4")
    print(len(files), "records,", len(avatars), "avatars,", len(icons), "UI images")

if __name__ == "__main__":
    main()




