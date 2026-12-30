//! Local chart installs share the game parser, audio checks, cover conversion
//! and atomic staging used by the online collection. They never use the network.
use super::*;
use std::io::Write;
use zip::{CompressionMethod,ZipWriter,write::SimpleFileOptions};

impl Info {
    fn tag(&self,key:&str)->String{
        match self.tags.iter().find(|(k,_)|k.eq_ignore_ascii_case(key)).map(|v|v.1){
            Some(serde_yaml::Value::String(s))=>s.trim().to_owned(),
            Some(serde_yaml::Value::Number(n))=>n.to_string(),
            _=>String::new(),
        }
    }

    pub(super) fn include_rpe(&mut self,bytes:&[u8]){
        #[derive(Deserialize)]
        struct Header{
            #[serde(rename="META",alias="meta")]
            meta:serde_json::Value,
        }
        let Ok(header)=serde_json::from_slice::<Header>(bytes.strip_prefix(&[239,187,191]).unwrap_or(bytes))else{return;};
        for field in ["name","level","composer","illustrator","charter","song","background"]{
            let Some(value)=header.meta[field].as_str().filter(|v|!v.is_empty()) else{continue;};
            match field{
                "song" if self.music.is_empty()=>self.music=value.into(),
                "background" if self.illustration.is_empty()=>self.illustration=value.into(),
                _ if self.tag(field).is_empty()=>{self.tags.insert(field.into(),serde_yaml::Value::String(value.into()));}
                _=>{}
            }
        }
    }

    pub(super) fn local_entry(&self,zip:&mut ZipArchive<File>,chart_name:&str,chart:usize,audio:usize,
                               blocks:Option<usize>,source:&Path)->Result<(Entry,String),String>{
        // Base the score key on the actual chart, track and optional block
        // list, independent of ZIP order, path, compression and cover changes.
        let mut key=String::new();
        for index in [Some(chart),Some(audio),blocks].into_iter().flatten(){
            let file=zip.by_index_raw(index).map_err(|_|"谱面包目录损坏")?;
            key.push_str(&format!("{:08x}-{}.",file.crc32(),file.size()));
        }
        key.push_str(&format!("{:08x}-{}.",
            self.offset.unwrap_or_default().to_bits(),self.use_rpe_170_speed.unwrap_or_default()));
        key.push_str(&format!("{:08x}-{}.",self.aspect().to_bits(),self.force_aspect()));
        let id=key.bytes().fold(2166136261u32,|n,b|(n^u32::from(b)).wrapping_mul(16777619)).max(1);
        let mut name=self.tag("name");
        if name.is_empty(){
            let fallback=if source.file_name().is_some_and(|s|s=="package.pez"){Path::new(chart_name)}else{source};
            name=fallback.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        }
        let mut level=self.tag("level");
        if level.is_empty(){level="SP".into();}
        let difficulty=self.tag("difficulty").parse().ok().or_else(||{
            let number=level.split(|c:char|!c.is_ascii_digit()&&c!='.').filter(|s|!s.is_empty())
                .find(|s|s.chars().any(|v|v.is_ascii_digit()))?;
            number.trim_matches('.').parse().ok()
        }).unwrap_or_default();
        let mut entry=Entry{id,name,level,difficulty,composer:self.tag("composer"),
            illustrator:self.tag("illustrator"),charter:self.tag("charter"),..Default::default()};
        entry.clean();
        if entry.difficulty_label()=="PH" && !entry.level.to_ascii_uppercase().starts_with("PH"){entry.level="SP".into();}
        Ok((entry,key))
    }
}

impl Depot{
    pub fn import_chart(&self,file:&Path)->Result<Song,String>{
        let meta=fs::metadata(file).map_err(|e|format!("无法打开谱面  {e}"))?;
        if !meta.is_file() || meta.len()==0 || meta.len()>http::MAX_PACKAGE{return Err("请选择不超过 192 MB 的谱面文件".into());}
        let work=self.staging()?;
        let name=file.file_name().unwrap_or_default().to_string_lossy();
        match ext(&name).as_str(){
            "zip"|"pez"=>self.finish(file,work,None,false,&mut |_|true),
            "rpe"|"json"|"pec"|"pgr" if !is_sidecar(&name)=>{
                let path=work.0.join("package.pez");
                wrap_loose(file,&path)?;
                self.finish(&path,work,None,false,&mut |_|true)
            }
            _=>Err("请选择 PEZ、ZIP、JSON、RPE、PGR 或 PEC 谱面".into()),
        }
    }
}

fn read_file(file:&Path,limit:u64)->Result<Vec<u8>,String>{
    let mut bytes=vec![];
    File::open(file).map_err(|e|e.to_string())?.take(limit+1).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
    if bytes.is_empty()||bytes.len() as u64>limit{return Err("文件为空或超过大小限制".into());}
    Ok(bytes)
}

// An unpacked chart may only reference named local media underneath its own
// directory. Never sweep an entire folder into an archive.
fn companion(parent:&Path,files:&[PathBuf],stem:&str,requested:&str,allowed:&[&str],kind:&str)->Result<Option<PathBuf>,String>{
    if !requested.is_empty(){
        let path=parent.join(clean_path(requested).ok_or("谱面媒体路径不可用")?);
        if path.is_file(){
            let path=path.canonicalize().map_err(|_|"无法解析媒体路径")?;
            if !path.starts_with(parent)||!allowed.contains(&ext(&path.to_string_lossy()).as_str()){
                return Err(format!("{kind}必须位于所选谱面的目录中，且格式受支持"));
            }
            return Ok(Some(path));
        }
    }
    let candidates:Vec<_>=files.iter().filter(|p|allowed.contains(&ext(&p.to_string_lossy()).as_str())).collect();
    if let Some(path)=candidates.iter().find(|p|p.file_stem().is_some_and(|s|s.to_string_lossy().eq_ignore_ascii_case(stem))){
        return Ok(Some((*path).clone()));
    }
    match candidates.as_slice(){
        []=>Ok(None),
        [p]=>Ok(Some((*p).clone())),
        _=>Err(format!("找到多个{kind}，请将对应文件与谱面设为同名或在 info.yml 中指定")),
    }
}

fn wrap_loose(chart:&Path,out:&Path)->Result<(),String>{
    let chart=chart.canonicalize().map_err(|_|"无法定位谱面文件")?;
    let dir=chart.parent().ok_or("无法定位谱面文件夹")?;
    let name=chart.file_name().and_then(|v|v.to_str()).ok_or("谱面文件名无效")?;
    let stem=chart.file_stem().and_then(|v|v.to_str()).ok_or("谱面文件名无效")?;
    if matches!(name.to_ascii_lowercase().as_str(),"info.json"|"extra.json"|"line.json"|"connector.json"){
        return Err("请直接选择谱面文件".into());
    }
    let chart_bytes=read_file(&chart,40*MIB)?;
    let files:Vec<_>=fs::read_dir(dir).map_err(|_|"无法列出谱面文件夹")?.flatten()
        .filter(|e|e.file_type().is_ok_and(|t|t.is_file())).map(|e|e.path()).collect();
    let find=|target:&str|files.iter().find(|p|p.file_name().is_some_and(|n|n.to_string_lossy().eq_ignore_ascii_case(target)));
    let mut info=Info::default();
    let mut meta=None;
    for file in ["info.yml","info.yaml","info.txt","info.json"]{
        let Some(path)=find(file)else{continue;};
        let bytes=read_file(path,512*1024)?;
        let parsed=if file=="info.txt"{Info::plain(&String::from_utf8_lossy(&bytes))}
            else{serde_yaml::from_slice(&bytes).map_err(|_|"无法读取谱面配置")?};
        if parsed.chart.is_empty()||tail(&parsed.chart.replace('\\',"/")).eq_ignore_ascii_case(name){
            info=parsed;
            meta=Some((file,bytes));
            break;
        }
    }
    info.include_rpe(&chart_bytes);
    let music=companion(dir,&files,stem,&info.music,MUSIC,"音频")?
        .ok_or("未找到配套音频，请将谱面与音频放在同一文件夹")?;
    let art=companion(dir,&files,stem,&info.illustration,ART,"曲绘")?;
    let mut selected=vec![(music,160*MIB)];
    if let Some(path)=art{selected.push((path,32*MIB));}
    if let Some(side)=find(&format!("{stem}.blockAreaList.json")).or_else(||find("blockAreaList.json")){
        selected.push((side.clone(),64*MIB));
    }
    let mut extras:Vec<(String,Vec<u8>)>=Vec::new();
    if let Some(extra)=find("extra.json"){
        let bytes=read_file(&extra,MIB)?;
        for path in extra_shader_paths(&bytes){
            let source=dir.join(&path);
            let resolved=source.canonicalize().map_err(|_|"无法解析特效着色器路径")?;
            if !resolved.starts_with(dir){return Err("特效着色器必须位于所选谱面的目录中".into());}
            extras.push((path,read_file(&resolved,512*1024)?));
        }
        extras.push(("extra.json".into(),bytes));
    }
    let mut writer=ZipWriter::new(File::create(out).map_err(|_|"无法创建谱面临时文件")?);
    let options=SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    let err=|e:zip::result::ZipError|e.to_string();
    writer.start_file(name,options).map_err(err)?;
    writer.write_all(&chart_bytes).map_err(|e|e.to_string())?;
    if let Some((file,bytes))=meta{
        writer.start_file(file,options).map_err(err)?;
        writer.write_all(&bytes).map_err(|e|e.to_string())?;
    }
    let mut total=chart_bytes.len() as u64;
    for (file,max) in selected{
        let rel=file.strip_prefix(dir).map_err(|_|"配套资源超出谱面文件夹")?.to_string_lossy().replace('\\',"/");
        let input=File::open(&file).map_err(|_|format!("无法打开 {rel}"))?;
        let size=input.metadata().map_err(|e|e.to_string())?.len();
        if size==0||size>max||size+total>http::MAX_PACKAGE{return Err(format!("{rel} 为空或超过大小限制"));}
        total+=size;
        writer.start_file(rel,options).map_err(err)?;
        if std::io::copy(&mut input.take(size+1),&mut writer).map_err(|e|e.to_string())?!=size{
            return Err("读取配套资源时文件已改变".into());
        }
    }
    for (name,bytes) in extras{
        total+=bytes.len() as u64;
        if total>http::MAX_PACKAGE{return Err("谱面包超过大小限制".into());}
        writer.start_file(name,options).map_err(err)?;
        writer.write_all(&bytes).map_err(|e|e.to_string())?;
    }
    writer.finish().map_err(err)?;
    Ok(())
}
