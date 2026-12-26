"""Measure the supplied four 1280×958 clips. Run decode.py first.

Keeps raw PTS, coded-vs-presented flags, whole-frame changes and the screen-
specific markers needed to check the Rust scenes. The labels describe visible
changes; none of these times claim to be the unrecorded input timestamps.
"""
from pathlib import Path
import json
import csv
import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / "target/frames"
DEST = ROOT / "docs/frames"
DEST.mkdir(parents=True, exist_ok=True)
CLIPS = {v["key"]:v for v in json.loads((DATA/"source.json").read_text(encoding="utf8"))}
LEAN = np.tan(np.pi/12)

def image(key,i):
    with Image.open(DATA/key/f"{i:04}.png") as im:
        return np.asarray(im)

def run(mask):
    x=np.flatnonzero(mask)
    if not x.size: return None
    longest=max(np.split(x,np.where(np.diff(x)>1)[0]+1),key=len)
    return int(longest[0]),int(longest[-1]+1)

def px(v):
    return round(float(v),2)

def measure_bar(a,x,y,w):
    # Clean row just above the letters.
    line=a[y:y+3,x:x+w].min(2).mean(0)
    base=a[y-14:y-11,x:x+w].min(2).mean(0)
    area=run(line>max(6.,line.max()*0.6,float(np.median(base))+10))
    if area and area[1]-area[0]>1:
        return dict(loader_px=area[1]-area[0],loader_left=x+area[0],loader_right=x+area[1])
    return dict(loader_px=0,loader_left=None,loader_right=None)

def profile():
    for row in CLIPS["tabs"]["frames"]:
        i=row["frame"]
        a=image("tabs",i)
        # The white tab, sampled below the top margin and above the text.
        left,right=run(a[15,200:790].min(1)>190)
        y=30
        top=a[y,:,0:3].mean(1)
        edge=671+int(np.argmax(top[673:]-top[669:-4]))
        # Edit button is a flat, 83 px wide white plateau at y≈133.
        v=a[130:134].min(2).astype(float).mean(0)
        kernel=np.r_[-np.ones(24)/48,np.ones(81)/81,-np.ones(24)/48]
        score=np.correlate(v[607:1240],kernel)
        c=607+int(score.argmax())+len(kernel)//2
        edit=c if score.max()>6 and i>=6 else None
        # Reject the cyan calibration note when it crosses this scan line.
        if edit is not None:
            lo,hi=max(edit+86,671),min(edit+142,1278)
            edge=lo+int(np.argmax(top[lo+2:hi+2]-top[lo-2:hi-2]))
        old=a[194:196,358:533].min(2).mean(0)
        # Calibrating note continues moving separately while the background slides.
        z=a[:212,926:].astype(np.int16)
        blue=(z[:,:,0]<80)&(z[:,:,1]>120)&(z[:,:,2]>198)
        by,bx=np.nonzero(blue)
        row.update(tab_center_px=px(200+(left+right)/2-(46-15)*LEAN),
                   tab_width_px=right-left,panel_edge_px=edge,
                   profile_button_px=edit,profile_contrast=px(max(0,score.max())) if edit else 0.,
                   old_slider_light=int(old.max()) if i<15 else None,
                   note_y=px(by.mean()) if len(by)>22 else None)

def difficulty():
    switch=[36,97,154,219]
    for r in CLIPS["level"]["frames"]:
        i=r["frame"]
        a=image("level",i)
        # Sample above the changing level number to avoid including glyphs.
        row=a[641:644,551:807].astype(float).mean(0)
        left,right=run(row.min(1)<173.)
        color=np.median(row[left+7:right-7],axis=0)
        r.update(rank=["AT","EZ","HD","IN","AT"][sum(i>=s for s in switch)],
            badge_center_px=px(551+(left+right)/2-(665.5-642.)*LEAN),
            badge_width_px=right-left,badge_rgb=" ".join(str(round(v)) for v in color),
            # The following two samples track the travelling highlight.
            grid_top=px(a[123:128,634:645].mean()),grid_bottom=px(a[859:864,634:645].mean()))
    rows=CLIPS["level"]["frames"]
    for j,start in enumerate(switch):
        stop=(switch+[len(rows)-1])[j+1]
        left=rows[start-1]['badge_center_px']
        right=rows[stop-1]['badge_center_px']
        for row in rows[start:stop]:
            row["travel_pct"]=px((row["badge_center_px"]-left)/(right-left)*100)

def loading():
    for r in CLIPS["loading"]["frames"]:
        i=r["frame"]
        a=image("loading",i)
        tip=a[877:915,60:690].min(2)
        r.update(background=px(a[:830:2,::2].mean()),tip_light=px(np.percentile(tip,99.5)),
            **measure_bar(a,1043,875,158))

def start():
    # Two references on either side of the diagonal wipe. Project every other
    # background pixel onto x+tan(15°)*(y-479) to locate the moving edge.
    before=image("start",4)[::2,::2].astype(float)
    after=image("start",36)[::2,::2].astype(float)
    y,x=np.mgrid[:958:2,:1280:2]
    keep=((y<257)|(y>619))&(np.abs(before-after).mean(2)>6)
    projected=np.rint(x+LEAN*(y-479)).astype("i")[keep]+130
    aa,bb=before[keep],after[keep]
    stable=image("start",235).min(2)
    def brightness(frame,rect):
        x0,y0,x1,y1=rect
        box=frame[y0:y1,x0:x1]
        mask=stable[y0:y1,x0:x1]>200
        return px(np.median(box[mask]))
    def moving_label(frame,rect):
        # Match lettering after removing gradient and row/column brightness.
        # A fixed threshold at the final position misses most of the slide.
        x,y,w,h=rect
        box=frame[y:y+h,x-80:x+w+8].astype(float)
        ref=stable[y:y+h,x:x+w].astype(float)
        ref-=ref.mean(axis=1)[:,None]
        ref-=ref.mean(axis=0)
        scores=sum(np.correlate(a,b) for a,b in zip(box,ref))/(ref*ref).sum()
        index=int(scores.argmax())
        value=float(scores[index])
        return (index-80 if value>0.01 else None,px(min(1.,value)*100))
    for r in CLIPS["start"]["frames"]:
        i=r["frame"]
        a=image("start",i)
        mono=a.min(2)
        if 5<=i<=35:
            z=a[::2,::2][keep].astype(float)
            delta=(np.abs(z-bb)-np.abs(z-aa)).mean(1)
            cost=np.cumsum(np.bincount(projected,weights=delta,minlength=1540))
            edge=int(cost.argmin())-130
        else:edge=None
        tip=np.flatnonzero(mono[896:922].max(0)>152)
        dx=int(tip[0])-68 if i>=238 and tip.size else 0 if i<238 else None
        ch,ar=(moving_label(mono,region) if 34<=i<241 else (None,None)
               for region in ((159,484,95,44),(140,538,235,51)))
        r.update(wipe_x_px=edge,exit_x_px=dx,
                 chart_dx_px=ch[0],chart_contrast_pct=ch[1],
                 art_dx_px=ar[0],art_contrast_pct=ar[1],
                 tip_light=brightness(mono,(64,896,326,926)) if 34<=i<241 else None,
                 background=px(a[:232:2,::2].mean()),
                 **(measure_bar(a,1080,889,134) if 36<=i<=240 else
                    dict(loader_px=None,loader_left=None,loader_right=None)))

def write():
    for key,data in CLIPS.items():
        rows=data["frames"]
        fields=list(dict.fromkeys(k for r in rows for k in r))
        with (DEST/f"{key}.csv").open("w",newline="",encoding="utf-8-sig") as f:
            w=csv.DictWriter(f,fieldnames=fields)
            w.writeheader()
            w.writerows(rows)
    (DEST/"frames.js").write_text("window.samples="+json.dumps(CLIPS,ensure_ascii=False,separators=(",",":"))+";\n",encoding="utf-8")

if __name__=="__main__":
    for action in (profile,difficulty,loading,start):
        action()
        print(action.__name__,"OK",flush=True)
    write()
