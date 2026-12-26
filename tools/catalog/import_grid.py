"""Extract TriGridBase without changing the channels or their orientation."""
from argparse import ArgumentParser
from pathlib import Path
from zipfile import ZipFile
import UnityPy

ROOT = Path(__file__).resolve().parents[2]

def main():
    parser = ArgumentParser()
    parser.add_argument("--apk", type=Path, default=ROOT / "素材/Phigros-4.1.0-162.apk")
    parser.add_argument("--refresh", action="store_true")
    args = parser.parse_args()
    dest = ROOT / "assets/ui/TriGridBase.png"
    if dest.exists() and not args.refresh:
        print(f"Keeping {dest}")
        return
    with ZipFile(args.apk) as apk:
        env = UnityPy.load(apk.read("assets/bin/Data/sharedassets3.assets"))
    for obj in env.objects:
        if obj.type.name != "Texture2D":
            continue
        tex = obj.read()
        if tex.m_Name == "TriGridBase":
            dest.parent.mkdir(parents=True, exist_ok=True)
            tex.image.save(dest)
            print(dest, tex.m_Width, tex.m_Height)
            return
    raise RuntimeError("TriGridBase is missing in sharedassets3.assets")

if __name__ == "__main__":
    main()
