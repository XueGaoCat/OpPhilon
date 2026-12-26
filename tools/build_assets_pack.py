"""Build a mandatory base pack and one independent ZIP per chapter.

Usage:
    python tools/build_assets_pack.py --charts D:/Charts
    python tools/build_assets_pack.py --from-pack dist/OpPhilon-AssetsPack-4.1.0.zip
    python tools/build_assets_pack.py --out full.zip  # legacy single ZIP
"""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
import zipfile
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PATH_KEYS = {"audio", "cover", "blur", "thumb", "path"}
STORED_EXT = {".png", ".jpg", ".jpeg", ".webp", ".mp4", ".mp3", ".ogg", ".flac", ".m4a", ".aac"}
JUNK = {".DS_Store", "Thumbs.db", "desktop.ini"}


def is_junk(path: Path) -> bool:
    return path.name in JUNK or path.name.startswith("._")


def normalize(value: str) -> str:
    return value.replace("\\", "/")


class Builder:
    def __init__(self, root: Path, assets: Path, phigros: Path | None, level: int):
        self.root = root.resolve()
        self.assets = assets.resolve()
        self.phigros = phigros
        self.level = level
        self.external: dict[str, str] = {}
        self.external_sources: dict[str, Path] = {}
        self.rewritten: dict[str, bytes] = {}
        self.errors: list[str] = []

    def resolve_source(self, value: str, field: str) -> Path:
        raw = normalize(value)
        candidates: list[Path] = []
        path = Path(raw)
        if path.is_absolute():
            candidates.append(path)
        else:
            candidates += [self.root / raw, self.assets / raw]
            if raw.startswith("assets/"):
                candidates.append(self.root / raw)
        # Portable fallback for catalogs that embed the developer's D:/ path.
        name = Path(raw).name
        if self.phigros is not None:
            if "/AudioClip/" in raw or field == "audio":
                candidates += [self.phigros / "AudioClip" / name, self.phigros / name]
        for candidate in candidates:
            if candidate.is_file():
                return candidate.resolve()
        raise FileNotFoundError(f"找不到 {field} 引用的文件: {value}")

    def external_arc(self, source: Path, field: str) -> str:
        try:
            rel = source.relative_to(self.assets)
            return "assets/" + rel.as_posix()
        except ValueError:
            pass
        if source in self.external:
            return self.external[source]
        try:
            rel = source.relative_to(self.root)
            # The source is in the project but outside assets/.
            digest = hashlib.sha1(rel.as_posix().encode("utf-8")).hexdigest()[:10]
            arc = f"assets/audio/{digest}_{source.name}" if field == "audio" else f"assets/pack/{digest}_{source.name}"
        except ValueError:
            digest = hashlib.sha1(str(source).encode("utf-8", "surrogatepass")).hexdigest()[:10]
            arc = f"assets/audio/{digest}_{source.name}" if field == "audio" else f"assets/pack/{digest}_{source.name}"
        if arc in self.external_sources and self.external_sources[arc] != source:
            raise RuntimeError(f"资源包路径冲突: {arc}")
        self.external[source] = arc
        self.external_sources[arc] = source
        return arc

    def rewrite_path(self, value: str, field: str) -> str:
        if not value.strip():
            return value
        source = self.resolve_source(value, field)
        return self.external_arc(source, field)

    def rewrite_json(self, value, where: str):
        if isinstance(value, dict):
            for key, item in list(value.items()):
                if key in PATH_KEYS and isinstance(item, str):
                    try:
                        value[key] = self.rewrite_path(item, key)
                    except FileNotFoundError as error:
                        self.errors.append(f"{where}: {error}")
                else:
                    self.rewrite_json(item, where)
        elif isinstance(value, list):
            for item in value:
                self.rewrite_json(item, where)
        return value

    def collect_assets(self) -> dict[str, Path | bytes]:
        files: dict[str, Path | bytes] = {}
        for path in sorted(self.assets.rglob("*")):
            if not path.is_file() or is_junk(path):
                continue
            rel = path.relative_to(self.assets).as_posix()
            if rel in ("catalog.json", "extra/catalog.json"):
                continue
            files["assets/" + rel] = path
        for name in ("catalog.json", "extra/catalog.json"):
            path = self.assets / name
            if not path.is_file():
                continue
            try:
                data = json.loads(path.read_text(encoding="utf-8-sig"))
            except Exception as error:
                raise RuntimeError(f"无法解析 {path}: {error}")
            data = self.rewrite_json(data, name)
            files["assets/" + name] = json.dumps(
                data, ensure_ascii=False, separators=(",", ":")
            ).encode("utf-8")
        if self.errors:
            raise RuntimeError("资源引用无效：\n  " + "\n  ".join(self.errors[:20]))
        for arc, source in self.external_sources.items():
            if arc in files:
                if isinstance(files[arc], bytes) or files[arc] != source:
                    raise RuntimeError(f"资源包路径冲突: {arc}")
            files[arc] = source
        return files


def manifest_for(name: str, version: str, game: str, author: str, description: str, files: int, size: int) -> dict:
    return {
        "format": 1,
        "name": name,
        "version": version,
        "game": game,
        "author": author,
        "description": description,
        "createdAt": datetime.now(timezone.utc).replace(microsecond=0).isoformat().replace("+00:00", "Z"),
        "files": files,
        "bytes": size,
    }


def build(args):
    from pack_chapters import from_archive
    if args.from_pack:
        if args.charts or args.out:
            raise ValueError("--from-pack 只用于拆分已有整包，请用 --out-dir 指定输出目录")
        with zipfile.ZipFile(args.from_pack) as archive:
            manifest, entries = from_archive(archive)
            args.version = manifest.get("version", args.version)
            args.game = manifest.get("game", args.game)
            return write_split(args, entries)
    root = Path(args.root).resolve()
    assets = (root / args.assets).resolve()
    if not (assets / "catalog.json").is_file():
        raise RuntimeError(f"找不到 {assets / 'catalog.json'}")
    phigros = Path(args.phigros) if args.phigros else None
    builder = Builder(root, assets, phigros, args.level)
    if args.charts:
        from charts_pack import collect
        entries = collect(builder, Path(args.charts))
    else:
        entries = builder.collect_assets()
        if phigros:
            from charts_pack import system_audio
            system_audio(builder, entries)
    if args.out:
        return write_pack(args, entries, Path(args.out).resolve())
    return write_split(args, entries)


def write_split(args, entries):
    from pack_chapters import split
    directory = Path(args.out_dir).resolve()
    if not args.version or any(c in args.version for c in "/\\:"):
        raise ValueError("无效的资源包版本号")
    parts = split(entries, args.version, args.game)
    result = []
    for chapter, label, files in parts:
        name = f"OpPhilon-AssetsPack-{chapter or 'Base'}-{args.version}.zip"
        result.append(write_pack(args, files, directory / name, label, chapter))
    print(f"已生成必备底包和 {len(parts)-1} 个章节包。")
    return result


def write_pack(args, entries, out, label=None, chapter=None) -> Path:
    total_assets = sum(
        len(value) if isinstance(value, bytes) else value.stat().st_size if isinstance(value, Path) else value.size for value in entries.values()
    )
    manifest = manifest_for(
        args.name, args.version, args.game, args.author, args.description,
        len(entries), total_assets,
    )
    if label is not None:
        manifest.update(format=2, kind="chapter" if chapter else "base",
                        chapter=chapter or "", name=f"{args.name} · {label}",
                        description=f"章节包 · {label}" if chapter else "必备底包 · 公共资源与教学")
    out.parent.mkdir(parents=True, exist_ok=True)
    temp = out.with_suffix(out.suffix + ".part")
    if temp.exists():
        temp.unlink()
    print(f"AssetsPack: {out}")
    print(f"  assets: {len(entries)} files, {total_assets / (1 << 20):.1f} MB (uncompressed)")
    written = 0
    try:
        with zipfile.ZipFile(temp, "w", allowZip64=True, compression=zipfile.ZIP_DEFLATED) as pack:
            pack.writestr(
                "assetspack.json",
                json.dumps(manifest, ensure_ascii=False, indent=2).encode("utf-8"),
                compress_type=zipfile.ZIP_DEFLATED,
                compresslevel=args.level,
            )
            for arc, value in sorted(entries.items()):
                suffix = Path(arc).suffix.lower()
                compression = zipfile.ZIP_STORED if suffix in STORED_EXT else zipfile.ZIP_DEFLATED
                if not isinstance(value, (Path, bytes)):
                    value = value.read()
                if isinstance(value, bytes):
                    pack.writestr(arc, value, compress_type=compression, compresslevel=args.level)
                else:
                    pack.write(value, arc, compress_type=compression, compresslevel=args.level)
                written += 1
                if written % 100 == 0 or written == len(entries):
                    print(f"  [{written:>5}/{len(entries)}] {arc}")
                    sys.stdout.flush()
        temp.replace(out)
    except BaseException:
        if temp.exists():
            temp.unlink()
        raise
    print(f"完成: {len(entries)} 个资源文件，{out.stat().st_size / (1 << 20):.1f} MB（压缩后）")
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--charts", help="Compile ZIP/PEZ library (excluding CG), requires Pillow")
    parser.add_argument("--root", default=str(ROOT), help="project root containing assets/")
    parser.add_argument("--assets", default="assets", help="assets directory relative to root")
    parser.add_argument("--phigros", default="D:/Phigros", help="fallback root for external AudioClip files; empty to disable")
    parser.add_argument("--from-pack", help="split a previously built full ZIP without re-encoding assets")
    parser.add_argument("--out-dir", default=str(ROOT / "dist" / "AssetsPacks"))
    parser.add_argument("--out", help="write a single legacy full ZIP instead of split packs")
    parser.add_argument("--name", default="OpPhilon AssetsPack")
    parser.add_argument("--version", default="4.1.0")
    parser.add_argument("--game", default="4.1.0")
    parser.add_argument("--author", default="OpPhilon")
    parser.add_argument("--description", default="Phigros 4.1.0 charts, artwork, UI, video and audio for OpPhilon.")
    parser.add_argument("--level", type=int, default=6, help="deflate level for JSON/WAV and other compressible files")
    args = parser.parse_args()
    args.phigros = args.phigros or None
    try:
        build(args)
    except Exception as error:
        print(f"错误: {error}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
