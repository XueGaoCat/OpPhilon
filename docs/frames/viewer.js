"use strict";
const $ = id => document.getElementById(id);
const clips = {
  start: {
    title:"开始游玩",first:9,measure:"wipe_x_px",
    cues:[
      [0,"选曲停稳","选中的歌曲、等级牌和曲绘已在目标位置。后续扫动时可以用它们核对画面有没有整体偏移。"],
      [5,"斜切扫入","斜边与画面中线的交点从 69 px 推到 F035 的 1386 px。前半段移动更快，已选行和曲绘留在原位。"],
      [36,"列表消失","斜边离开画面，选曲列表、顶部按钮和下方难度条都已消失。暗背景继续渐亮。"],
      [50,"谱师署名","Chart 署名从最终位置左侧约 56 px 处滑入，文字对比度逐步增大。"],
      [65,"画师署名","Illustration 比 Chart 晚约 0.25 秒开始可辨识的移动。两行文字在 F115 前后基本落定。"],
      [74,"加载提示","底部白条开始可辨，左下提示文字缓慢变亮。选中“白条宽度”可以查看完整的伸缩周期。"],
      [143,"白条再次展开","右端先向右展开，接着左端向右收缩。F172 宽 134 px，F201 完全收起。"],
      [241,"整体右移","标题、曲绘、署名及底部提示一起向右加速，背景保持稳定。到末帧，提示文字已右移约 1197 px。"]
    ]
  },
  tabs: {
    title:"设置切页",first:13,measure:"tab_center_px",
    cues:[
      [0,"游玩页","白色标签宽约 114 px，中心在横坐标 338 px 附近。上方黑色面板的右边界在约 785 px。"],
      [6,"面板移动","新页的编辑按钮开始可辨。面板先移动，游玩页的旧滑块迅速变暗。"],
      [7,"标签变宽","白色选中框向右移动，同时变宽。文字和白框的切换并非在同一帧完成。"],
      [12,"旧页淡出","旧滑块采样处的亮度由 255 降至约 26。此时新面板仍在移动。"],
      [13,"两页交接","选中框中心到达 428 px，新页面板右边界到达 1029 px。此后移动逐渐减速。"],
      [22,"缓动收尾","白框中心已到 489 px，离终点约 12 px。编辑按钮还要向右移动约 49 px。"],
      [34,"标签落定","选中框宽 182 px、中心约 501 px，与账号页标签匹配。下方内容仍有几像素的移动。"],
      [39,"内容稳定","黑色面板的右边界到达约 1246 px。可以和 F005 对照两页宽度与对齐方式。"]
    ]
  },
  level: {
    title:"难度切换",first:37,measure:"badge_center_px",
    cues:[
      [0,"初始 AT","选中牌在四档最右侧。曲绘和底部白色底条的位置在整个切换过程中保持稳定。"],
      [36,"AT → EZ","列表、成绩和难度文字立即更新。选中牌从最右侧向左滑动，背景色从黑灰逐渐变绿。"],
      [48,"接近 EZ","第 12 帧间隔后已完成约 93% 位移，最后几像素放慢。可切至“本次位移进度”对齐不同跨度。"],
      [97,"EZ → HD","选中牌右移一格，绿色转为蓝色。F096 在屏幕上持续 35 ms。"],
      [154,"HD → IN","文字切为 IN，颜色过渡到红色。F168 已完成约 95% 的位移。"],
      [219,"IN → AT","通往 AT 的首个变化帧位移约 16%，颜色尚未完全过渡。"],
      [240,"回到起点","选中牌距原始 AT 中心约 1 px。观察上下网格采样，可看到背景高光仍独立移动。"]
    ]
  },
  loading: {
    title:"加载页面",first:77,measure:"loader_px",
    cues:[
      [0,"黑场","开头保持黑色。F005 持续约 56.7 ms。低亮度下白条位置难以稳定检测。"],
      [25,"提示渐显","左下提示文字逐渐显现。右下 Loading… 的文字在白条覆盖范围内变暗，外侧保持亮色。"],
      [54,"背景亮起","提示先于曲绘出现，背景开始从黑色抬升。第一轮白条在 F059 已收起。"],
      [68,"右端展开","白条左端固定在 1043 px。右端先快后慢地伸向 1201 px，拟合展开时长约 0.49 秒。"],
      [92,"白条铺满","白条宽约 158 px。随后右端保持不动，左端从静止开始加速向右收起。"],
      [118,"录屏停顿","F118 持续 265 ms，F119 持续约 131.7 ms。正常回放保留这两段时长，还原动画时应单独处理。"],
      [129,"下一轮展开","白条从左向右重新展开。对照前一轮时应扣除停顿，避免将录屏间隔加入动画周期。"],
      [150,"画面淡出","曲绘、提示和白条一起淡出。末帧仍可见画面，不代表已完全进入下一场景。"]
    ]
  }
};
const labels = {
  wipe_x_px:"斜边中心交点 X",exit_x_px:"整体右移距离",chart_dx_px:"谱师署名偏移",art_dx_px:"画师署名偏移",
  chart_contrast_pct:"谱师署名对比度",art_contrast_pct:"画师署名对比度",tip_light:"提示文字亮度",background:"背景亮度",
  loader_px:"白条宽度",loader_left:"白条左端 X",loader_right:"白条右端 X",
  tab_center_px:"标签中心 X",tab_width_px:"标签宽度",panel_edge_px:"面板右边界 X",profile_button_px:"编辑按钮中心 X",
  profile_contrast:"编辑按钮对比度",old_slider_light:"旧滑块亮度",note_y:"校准音符 Y",
  badge_center_px:"难度牌中心 X",badge_width_px:"难度牌宽度",travel_pct:"本次位移进度",grid_top:"上方网格亮度",grid_bottom:"下方网格亮度",
  changed_pct:"变化像素占比",hold_ms:"单帧时长",avg:"画面平均亮度",delta_y:"平均亮度差",audio_db:"音频均方根电平"
};
function unit(k){
  if(k.endsWith("_pct"))return "%";
  if(k.endsWith("_px")||["loader_left","loader_right","note_y"].includes(k))return "px";
  if(k==="hold_ms")return "ms";
  if(k==="audio_db")return "dBFS";
  return "级";
}
let key,meta,rows,config,idx=0,metric,playing=false,origin=0,clock=0,loop=false,guides=false,usingVideo=false;
let lower,upper,lastCue=-1,drag=false,raf;
const span=550,x0=55;
const fmt=(v,n=2)=>v==null?"—":String(Number(v.toFixed(n)));
const frameLabel=i=>"F"+String(i).padStart(3,"0");
const sec=t=>(t/meta.ticks_per_second).toFixed(3);
const timeX=t=>x0+span*t/meta.duration_ticks;
const graphY=v=>103-(v-lower)/(upper-lower)*93;
const clamp=(n,a,b)=>Math.max(a,Math.min(n,b));
const png=i=>"../../target/frames/"+key+"/"+String(i).padStart(4,"0")+".png";
let cache=[];
function at(t){
  let a=0,b=rows.length;
  while(b-a>1){const m=(a+b)>>1; if(rows[m].pts>t)b=m;else a=m;}
  return a;
}
function picture(){
  const v=$("fallback"),f=rows[idx];
  if(usingVideo){
    if(v.readyState>=1)v.currentTime=(f.pts+(rows[idx+1]?.pts??meta.duration_ticks))/2/meta.ticks_per_second;
  }else{
    $("still").src=png(f.frame);
    cache=cache.filter(x=>x.n>idx&&x.n<=idx+5);
    for(let j=idx+1;j<Math.min(rows.length,idx+6);j++){
      if(!cache.some(x=>x.n===j)){
        const img=new Image();img.src=png(rows[j].frame);cache.push({n:j,img});
      }
    }
  }
}
$("still").onerror=()=>{
  if(usingVideo)return;
  usingVideo=true;$("still").hidden=true;
  const video=$("fallback"); video.hidden=false;$("fallbackNote").hidden=false;
  video.muted=true;video.src=$("source").href;video.onloadedmetadata=picture;
};
$("fallback").onerror=()=>{$("missing").hidden=!usingVideo;$("fallbackNote").hidden=true;};
function overlay(f){
  const svg=$("overlay");svg.toggleAttribute("hidden",!guides);
  if(!guides)return;
  const line=(x,y,X,Y)=>x==null?"":'<line x1="'+x+'" y1="'+y+'" x2="'+X+'" y2="'+Y+'"/>';
  const rect=(x,y,w,h)=>x==null?"":'<rect x="'+x+'" y="'+y+'" width="'+w+'" height="'+h+'"/>';
  const tilt=(x,y)=>x==null?"":line(x+Math.tan(Math.PI/12)*y,0,x-Math.tan(Math.PI/12)*(958-y),958);
  let result="";
  if(key==="start")result+=tilt(f.wipe_x_px,479)+(f.exit_x_px>0?line(68+f.exit_x_px,863,68+f.exit_x_px,943):"");
  if(key==="tabs")result+=tilt(f.panel_edge_px,30)+line(f.tab_center_px,0,f.tab_center_px,115)+line(f.profile_button_px,100,f.profile_button_px,166);
  if(key==="level")result+=line(f.badge_center_px,609,f.badge_center_px,722);
  if(f.loader_px>0)result+=rect(f.loader_left,key==="loading"?872:885,f.loader_px,key==="loading"?39:33);
  svg.innerHTML=result;
}
function graph(){
  const values=rows.map(r=>r[metric]).filter(Number.isFinite);
  lower=Math.floor(Math.min(...values));upper=Math.ceil(Math.max(...values));
  if(lower===upper)upper++;
  let out="",d="",pen=false;
  for(let i=0;i<=2;i++){
    const y=10+i*46.5;
    out+='<path d="M55 '+y+'h550" stroke="#313e4d" stroke-dasharray="3 4"/><text x="45" y="'+(y+5)+'" text-anchor="end">'+fmt(upper-i*(upper-lower)/2,1)+'</text>';
  }
  for(let i=0;i<=4;i++)out+='<text x="'+timeX(meta.duration_ticks*i/4)+'" y="126" text-anchor="'+(i===4?"end":"middle")+'">'+(meta.duration_ticks*i/4/meta.ticks_per_second).toFixed(2)+'s</text>';
  rows.forEach((f,i)=>{
    const v=f[metric],x=timeX(f.pts);
    if(f.hold_ms>=30)out+='<rect fill="#f6b46a26" x="'+x+'" y="10" height="93" width="'+(timeX(rows[i+1]?.pts??meta.duration_ticks)-x)+'"/>';
    if(v==null){pen=false;return;}
    if(metric==="travel_pct"&&f.rank!==rows[i-1]?.rank)pen=false;
    const y=graphY(v);
    d+=(pen?"L":"M")+x.toFixed(2)+" "+y.toFixed(2);
    if(f.hold_ms>=30)d+="H"+timeX(rows[i+1]?.pts??meta.duration_ticks).toFixed(2);
    pen=true;
  });
  $("plot").innerHTML=out+'<path d="'+d+'" fill="none" stroke="#76e1d0" stroke-width="2" stroke-linejoin="round"/><path id="cursor" stroke="#ecf9ff" opacity=".65"/><circle id="dot" r="5" stroke="#111d23" stroke-width="2" fill="#ecf9ff"/>';
  readout();
}
function readout(){
  const f=rows[idx],v=f[metric],x=timeX(f.pts);
  $("value").textContent=fmt(v,metric==="changed_pct"?3:2);$("unit").textContent=v==null?"当前帧无测量值":unit(metric);
  $("extra").textContent="";
  if(key==="level"){
    const swatch=document.createElement("i");swatch.style.background="rgb("+f.badge_rgb+")";
    $("extra").append(swatch,f.rank+" · "+f.badge_rgb);
  }else if(key==="tabs")$("extra").textContent="宽度 "+f.tab_width_px+" px";
  else if(f.loader_px>0)$("extra").textContent=f.loader_left+" → "+f.loader_right+" px";
  $("cursor").setAttribute("d","M"+x+" 6V108");
  $("dot").style.display=v==null?"none":"block";$("dot").setAttribute("cx",x);$("dot").setAttribute("cy",v==null?0:graphY(v));
}
function show(n,force=false){
  n=clamp(Math.round(n),0,rows.length-1);
  if(!force&&n===idx)return;
  idx=n;const f=rows[idx];
  picture();overlay(f);readout();
  $("clock").textContent=sec(f.pts)+" s";$("frame").value=idx;
  $("pts").textContent=f.pts+" / "+meta.ticks_per_second+" s";
  $("hold").textContent=fmt(f.hold_ms,3)+" ms";$("hold").classList.toggle("stall",f.hold_ms>=30);
  $("change").textContent=fmt(f.changed_pct,3)+" %";
  $("scrub").value=f.pts;
  $("scrub").style.setProperty("--fraction",100*f.pts/meta.duration_ticks+"%");
  const cue=config.cues.findLastIndex(c=>idx>=c[0]);
  if(cue!==lastCue){
    lastCue=cue;
    $("cueTitle").textContent=config.cues[cue][1];$("cueText").textContent=config.cues[cue][2];
    [...$("cues").children].forEach((b,i)=>{b.classList.toggle("active",i===cue);b.setAttribute("aria-current",String(i===cue));});
  }
}
function saveLink(){
  try{history.replaceState(null,"","#"+key+"/"+idx);}catch{ /* file URLs may disallow state changes */ }
}
function playingState(active){
  playing=active;
  $("transport").innerHTML=active?'<path d="M5 4h5v16H5zm9 0h5v16h-5z"/>':'<path d="M6 3v18l15-9z"/>';
  $("playText").textContent=active?"暂停":"播放";
  if(!active)cancelAnimationFrame(raf);
}
function seek(n){
  playingState(false);
  show(n,true);clock=rows[idx].pts;saveLink();
}
function advance(now){
  if(!playing)return;
  clock+=Math.max(0,now-origin)/1000*meta.ticks_per_second*Number($("speed").value);
  origin=now;
  if(clock>=meta.duration_ticks){
    if(loop)clock%=meta.duration_ticks;
    else return seek(rows.length-1);
  }
  show(at(clock));raf=requestAnimationFrame(advance);
}
function toggle(){
  if(playing){playingState(false);saveLink();return;}
  if(idx===rows.length-1)seek(0);
  origin=performance.now();playingState(true);raf=requestAnimationFrame(advance);
}
function openClip(id,initial){
  playingState(false);
  key=id;meta=window.samples[id];config=clips[key];rows=meta.frames.filter(f=>f.display===1);
  lastCue=-1;usingVideo=false;cache=[];
  $("still").hidden=false;$("fallback").hidden=$("missing").hidden=$("fallbackNote").hidden=true;
  $("source").href="../../素材/"+encodeURIComponent(meta.source);$("source").textContent=meta.source+" ↗";
  $("mediaInfo").textContent=meta.w+" × "+meta.h+" · "+rows.length+" 帧";$("csv").href=key+".csv";
  $("last").textContent="/ "+(rows.length-1);$("frame").max=rows.length-1;
  $("duration").textContent="/ "+sec(meta.duration_ticks)+" s";$("scrub").max=meta.duration_ticks;
  $("legend").textContent="按原始显示时间播放　·　"+meta.encoded+" 编码帧，"+rows.length+" 可见帧　·　橙色区间为时长 ≥ 30 ms 的帧";
  [...$("clips").children].forEach(b=>b.setAttribute("aria-current",String(b.dataset.key===key)));
  $("metric").replaceChildren();
  for(const [col,label] of Object.entries(labels)){
    if(rows.some(r=>Number.isFinite(r[col])))$("metric").add(new Option(label,col));
  }
  metric=config.measure;$("metric").value=metric;
  $("cues").replaceChildren();$("ticks").replaceChildren();
  for(const [i,name] of config.cues){
    const b=document.createElement("button");
    b.innerHTML="<b>"+frameLabel(i)+"</b>"+name;
    b.title=sec(rows[i].pts)+" 秒";b.onclick=()=>seek(i);
    $("cues").append(b);
    const tick=document.createElement("i");tick.style.left=100*rows[i].pts/meta.duration_ticks+"%";$("ticks").append(tick);
  }
  idx=0;graph();seek(initial??config.first);
}
for(const [pos,id] of Object.keys(clips).entries()){
  const b=document.createElement("button"),meta=window.samples[id];
  b.dataset.key=id;b.innerHTML="<span><i>0"+(pos+1)+"</i>"+clips[id].title+"<em>"+(meta.duration_ticks/meta.ticks_per_second).toFixed(2)+" s</em></span>";
  b.onclick=()=>openClip(id);$("clips").append(b);
}
$("summary").textContent="4 段录屏　/　"+Object.values(window.samples).reduce((n,v)=>n+v.presented,0)+" 可见帧";
$("play").onclick=toggle;
$("prev").onclick=()=>seek(idx-1);$("next").onclick=()=>seek(idx+1);
$("guides").onclick=()=>{$("guides").setAttribute("aria-pressed",String(guides=!guides));overlay(rows[idx]);};
$("loop").onclick=()=>{$("loop").setAttribute("aria-pressed",String(loop=!loop));};
$("frame").onfocus=()=>{if(playing)toggle();$("frame").select();};
$("frame").onchange=e=>seek(Number(e.target.value)||0);
$("frame").onkeydown=e=>{if(e.key==="Enter")e.target.blur();};
$("scrub").oninput=e=>seek(at(Number(e.target.value)));
$("metric").onchange=e=>{metric=e.target.value;graph();};
$("help").onclick=()=>$("manual").showModal();
$("closeHelp").onclick=()=>$("manual").close();
function hover(e){
  const box=$("graph").getBoundingClientRect(),u=(e.clientX-box.left)/box.width,
    i=at(clamp((620*u-x0)/span,0,1)*meta.duration_ticks),h=$("hover");
  if(drag)seek(i);
  h.textContent=frameLabel(i)+"  "+sec(rows[i].pts)+"s  "+fmt(rows[i][metric]);
  h.hidden=false;h.style.left=clamp(e.clientX-box.left+10,0,box.width-h.offsetWidth)+"px";
}
$("graph").onpointerdown=e=>{drag=true;$("graph").setPointerCapture(e.pointerId);hover(e);};
$("graph").onpointermove=hover;
$("graph").onlostpointercapture=()=>{drag=false;$("hover").hidden=true;};
$("graph").onpointerleave=()=>{$("hover").hidden=true;};
document.addEventListener("visibilitychange",()=>{if(document.hidden&&playing)toggle();});
document.addEventListener("keydown",e=>{
  if(e.altKey||e.ctrlKey||e.metaKey||$("manual").open||e.target.matches('select,input[type="number"]'))return;
  const d=e.shiftKey?10:1;
  switch(e.key){
    case " ":if(!e.repeat)toggle();break;
    case "ArrowLeft":seek(idx-d);break;case "ArrowRight":seek(idx+d);break;
    case "Home":seek(0);break;case "End":seek(rows.length-1);break;
    case "[":seek(config.cues.findLast(c=>c[0]<idx)?.[0]??0);break;
    case "]":seek(config.cues.find(c=>c[0]>idx)?.[0]??rows.length-1);break;
    case "g":case "G":$("guides").click();break;
    case "?":$("help").click();break;
    default:return;
  }
  e.preventDefault();
});
function route(){
  const match=/^#(start|tabs|level|loading)(?:\/(\d+))?$/.exec(location.hash);
  openClip(match?.[1]??"start",match?.[2]?Number(match[2]):undefined);
}
window.addEventListener("hashchange",route);
route();
