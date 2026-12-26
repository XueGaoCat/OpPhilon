"""Compile a Charts library into ordinary OpPhilon catalogs, without extracting archives."""
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
from zipfile import ZipFile
import csv, hashlib, io, json, re, unicodedata
from import_charts import text

RANKS = ('EZ', 'HD', 'IN', 'AT')

def key(s):
    return unicodedata.normalize('NFC', s).casefold()

@dataclass(frozen=True)
class Member:
    archive: Path
    name: str
    size: int

    def read(self):
        with ZipFile(self.archive) as z:
            return z.read(self.name)


def groups(path):
    folders = defaultdict(dict)
    with ZipFile(path) as z:
        for item in z.infolist():
            name = PurePosixPath(item.filename.replace('\\', '/'))
            if item.is_dir() or '__MACOSX' in name.parts or name.name.startswith('._'):
                continue
            ext = name.suffix.lower()
            role = {'.ogg':'audio','.mp3':'audio','.wav':'audio','.png':'cover','.jpg':'cover',
                    '.jpeg':'cover','.webp':'cover','.json':'path','.pec':'path','.txt':'info'}.get(ext)
            if not role: continue
            if name.name.lower().endswith('blockarealist.json'): role = 'sidecar'
            group = folders[name.parent]
            if role in group or item.file_size > 256*1024**2:
                raise ValueError(f'{path}: duplicate or oversized {item.filename}')
            group[role] = Member(path,item.filename,item.file_size)
    for folder, files in sorted(folders.items()):
        if 'path' not in files: continue
        info = {}
        for row in text(files['info'].read()).splitlines():
            field, sep, value = row.partition(':')
            if sep: info[field.strip().lower()] = value.strip()
        yield folder, files, info


def system_audio(builder, entries):
    if builder.phigros is not None:
        for name in ('TouchToStart0','NewSplashSceneBGM','SplashScene4BGM','ChapterSelect0',
                     'AboutUs0','AboutUs1','Collecation0','LevelOver0','LevelOver1',
                     'LevelOver2','LevelOver3','FakeAboutUs0'):
            arc=f'assets/sfx/{name}.wav'
            if arc not in entries:
                source=builder.phigros/'AudioClip'/f'{name}.wav'
                if source.is_file(): entries[arc]=source


def collect(builder, library):
    from PIL import Image, ImageFilter
    base = json.loads((builder.assets/'catalog.json').read_bytes())
    extra = json.loads((builder.assets/'extra/catalog.json').read_bytes())
    songs = {key(s['id'].removesuffix('.0')): s for s in base}
    index = {c['path']:c for s in extra['songs'] for c in s['charts']}
    index.update({a['chart']['path']:a['chart'] for a in extra['legacy']})
    with (builder.root/'docs/charts.tsv').open(encoding='utf-8-sig') as f:
        mapping = {(r['source'],r['archive']):index[r['chart']] for r in csv.DictReader(f,delimiter='\t')}
    entries = {}
    for p in builder.assets.rglob('*'):
        rel = p.relative_to(builder.assets)
        if rel.parts[0] not in ('songs','extra','audio','catalog.json') and p.is_file() and not p.name.startswith('._'):
            entries['assets/'+rel.as_posix()] = p
    # Audio::local first looks in assets/sfx for these named system tracks.
    system_audio(builder, entries)
    cache = {}
    def media(m):
        data = m.read()
        digest = hashlib.sha256(data).hexdigest()
        arc = 'assets/songs/media/'+digest+Path(m.name).suffix.lower()
        entries.setdefault(arc,m)
        return arc
    def pictures(cover):
        if cover not in cache:
            with Image.open(io.BytesIO(entries[cover].read())) as im:
                im.thumbnail((512,288))
                im = im.convert('RGB')
                result = {}
                for kind in ('thumb','blur'):
                    if kind=='blur':
                        im.thumbnail((256,144)); im = im.filter(ImageFilter.GaussianBlur(8))
                    buf=io.BytesIO(); im.save(buf,'JPEG',quality=88)
                    result[kind] = cover+'.'+kind+'.jpg'
                    entries[result[kind]] = buf.getvalue()
                cache[cover] = result
        return cache[cover]
    matched=set(); report=[]; new={}
    for rank in (*RANKS,'SP','DL','LY','AB','HT'):
        directory = library/rank
        if not directory.is_dir(): raise ValueError(f'Missing {directory}')
        connector = directory/'connector.json'
        links = json.loads(connector.read_bytes()) if connector.exists() else {}
        archives = [p for p in directory.iterdir() if p.is_file() and p.suffix.lower() in ('.zip','.pez')]
        # A loose extraction next to its .pez is a working copy, not a second song.
        for p in directory.iterdir():
            if p.is_dir() and not any(key(a.stem)==key(p.name) for a in archives):
                archives.extend(p.glob('*.zip'))
        for archive in sorted(archives,key=lambda p:(p.suffix.lower()!='.pez',p.name)):
            parts = list(groups(archive))
            if not parts: raise ValueError(f'No charts: {archive}')
            for n,(folder,files,info) in enumerate(parts,1):
                ident = archive.stem.removesuffix('-'+rank)
                link = links.get(archive.name,{})
                if rank in RANKS and ident.isdecimal(): ident=PurePosixPath(files['path'].name).stem
                ident = link.get('basedOn',ident)
                song = songs.get(key(ident))
                chart = mapping.get((rank,archive.name))
                if rank in RANKS and song:
                    chart=next((c for c in song['charts'] if c['difficulty']==rank),None)
                duplicate = chart is not None and id(chart) in matched
                if chart is None or duplicate:
                    special = rank in ('HT','AB') or duplicate
                    ref = f'{rank}.{ident}.{archive.stem}.{n}' if special else ident
                    title = info.get('name') or ident
                    if special:
                        label = folder.name if len(parts)>1 else link.get('tip',{}).get('zh','其他版本')
                        title += f' [{rank} · {label}]'
                    song = new.setdefault(ref,dict(id=ref+'.0',title=title,composer=info.get('composer',''),
                        illustrator=info.get('illustrator',''),chapter='Single',chapter_label='Single',
                        preview_start=0.,preview_end=20.,charts=[]))
                    diff = rank if rank in RANKS else info.get('level',rank).split()[0]
                    chart=dict(difficulty=diff,source=rank,level=0.,charter='')
                    song['charts'].append(chart)
                matched.add(id(chart))
                path = f'assets/songs/charts/{len(report):04d}.json'
                entries[path]=files['path']
                if 'sidecar' in files: entries[path[:-5]+'.blockAreaList.json']=files['sidecar']
                chart['path']=path
                chart.pop('notes',None)
                rating=re.search(r'Lv\.?\s*(\d+(?:\.\d+)?)',info.get('level',''),re.I)
                if rating and rank!='SP': chart['level']=float(rating[1])
                if info.get('charter'): chart['charter']=info['charter']
                chart['audio']=media(files['audio']); chart['cover']=media(files['cover'])
                chart['blur']=pictures(chart['cover'])['blur']
                report.append([rank,archive.name,str(folder),path])
    extra['songs'].extend(new.values())
    for s in base+extra['songs']:
        preferred = next((c for c in s['charts'] if id(c) in matched),None)
        if preferred:
            for k in ('audio','cover'): s[k]=preferred[k]
            s.update(pictures(s['cover']))
            for c in s['charts']:
                for k in ('audio','cover','blur'):
                    if c.get(k)==s[k]: c.pop(k)
    # Preserve tutorial, Random variants and built-in special charts absent from Charts.
    def resolve(v):
        if isinstance(v,list):
            for item in v: resolve(item)
        elif isinstance(v,dict):
            for k,item in v.items():
                if k in ('audio','cover','thumb','blur','path') and isinstance(item,str):
                    if item not in entries:
                        src=builder.resolve_source(item,k); arc=builder.external_arc(src,k)
                        if arc in entries and entries[arc]!=src: raise ValueError(arc)
                        entries[arc]=src;v[k]=arc
                else: resolve(item)
    for name,data in [('catalog',base),('extra/catalog',extra)]:
        resolve(data)
        entries[f'assets/{name}.json']=json.dumps(data,ensure_ascii=False,separators=(',',':')).encode()
    entries['assets/charts-index.json']=json.dumps(report,ensure_ascii=False).encode()
    print(f'Charts: {len(report)} source charts, {len(cache)} unique covers, {len(new)} additional songs/versions',flush=True)
    return entries
