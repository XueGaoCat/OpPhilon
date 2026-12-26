"""Decode every H.264 sample with its original presentation timestamp.

Usage: python tools/recordings/decode.py
Requires PyAV, NumPy and Pillow. No resampling, resizing, overlay or MP4 rewrite.
The exact decoded frames stay under target/frames for local inspection.
"""
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from collections import deque
import json
import av
import numpy as np

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "target/frames"
CLIPS = dict(start="开始游玩", tabs="设置_Tab切换", level="难度切换", loading="Loading")

def measure_audio(file):
    # Store a level per video interval only. No audio file is generated.
    with av.open(str(file)) as src:
        if not src.streams.audio:
            return None, 1
        stream = src.streams.audio[0]
        hz = stream.codec_context.sample_rate
        samples = np.zeros(round(float(stream.duration * stream.time_base) * hz), dtype=np.float32)
        for block in src.decode(audio=0):
            start = round(float(block.time) * hz)
            power = np.square(block.to_ndarray().astype(np.float32)).mean(0)
            a = max(0, start)
            b = min(start + len(power), len(samples))
            if b > a:
                samples[a:b] = power[a-start:b-start]
        return samples, hz

def decode(key,name):
    path = ROOT / "素材" / (name + ".mp4")
    folder = OUT / key
    folder.mkdir(parents=True,exist_ok=True)
    samples, hz = measure_audio(path)
    with av.open(str(path)) as src:
        s = src.streams.video[0]
        duration,unit=s.duration,s.time_base
        visible = sorted(p.pts for p in src.demux(s) if p.pts is not None and not p.is_discard)
        meta = dict(key=key,name=name,source=path.name,w=s.codec_context.width,h=s.codec_context.height,
                    ticks_per_second=round(1/unit),duration_ticks=duration,
                    presented=len(visible),encoded=s.frames)
    with av.open(str(path),options={"ignore_editlist":"1"}) as src, ThreadPoolExecutor(max_workers=3) as pool:
        # All four supplied clips contain exactly one extra frame outside the
        # edit interval. Keep it for inspection, flag it, and exclude it when
        # measuring UI timings. B frames are decoded in presentation order.
        queue=deque()
        rows=[]
        previous=None
        for i,f in enumerate(src.decode(video=0)):
            if not i:
                origin=f.pts
            pts=f.pts-origin
            shown=i<len(visible)
            if shown:assert visible[i]==pts
            else:assert pts>=duration
            rgb=f.to_ndarray(format="rgb24")
            out=folder/f"{i:04}.png"
            if not out.is_file() or out.stat().st_mtime < path.stat().st_mtime:
                queue.append(pool.submit(f.to_image().save,out,compress_level=2))
                if len(queue)>6:queue.popleft().result()
            # Original Y plane measures changes in all pixels, including text.
            plane=f.planes[0]
            y=np.frombuffer(plane,dtype=np.uint8,count=f.height*plane.line_size).reshape(f.height,-1)[:,:f.width].astype(np.int16)
            diff=np.abs(y-previous) if previous is not None else np.zeros_like(y)
            rows.append(dict(frame=i,pts=pts,time_ms=round(1000*float(pts*unit),3),display=int(shown),
                             avg=round(float(rgb.mean()),4),delta_y=round(float(diff.mean()),5),
                             changed_pct=round(float(np.mean(diff>=8)*100),5)))
            previous=y
        for future in queue:future.result()
    assert len(rows)==meta["encoded"]
    for i,r in enumerate(rows):
        start=r["pts"]
        stop=min(duration,rows[i+1]["pts"]) if i+1<len(rows) else duration
        r["hold_ms"]=round(1000*float(max(0,stop-start)*unit),3)
        a,b=round(start*unit*hz),round(stop*unit*hz)
        if samples is not None and b>a:
            r["audio_db"]=round(float(10*np.log10(max(float(samples[a:b].mean()),1e-10))),2)
        else:r["audio_db"]=None
    print(key,len(rows),len(visible),"visible,",float(unit*duration),"s",flush=True)
    meta["frames"]=rows
    return meta

def main():
    data=[decode(k,v) for k,v in CLIPS.items()]
    (OUT / "source.json").write_text(json.dumps(data,ensure_ascii=False),encoding="utf-8")

if __name__=="__main__":
    main()
