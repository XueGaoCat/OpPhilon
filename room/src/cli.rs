//! Run without arguments for a portable server next to the executable.
//! Explicit flags still support services and development from any directory.
use opphilon_room::{PORT, server::Server};
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, Write},
    net::SocketAddr,
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Uapis {
    api_key: String,
    use_guest_quota: bool,
}
#[derive(Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Config {
    bind: SocketAddr,
    charts: PathBuf,
    assets: PathBuf,
    chartbot_key_file: PathBuf,
    #[serde(skip_serializing_if = "opphilon_room::QqContact::is_empty")]
    qq_contact: opphilon_room::QqContact,
    bot_addr: SocketAddr,
    uapis: Uapis,
    #[cfg(feature = "qq")]
    #[serde(skip_serializing_if = "Option::is_none")]
    qq: Option<opphilon_room::server::QqConfig>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            bind: ([127, 0, 0, 1], PORT).into(),
            charts: "RoomCharts".into(),
            assets: PathBuf::new(),
            chartbot_key_file: PathBuf::new(),
            qq_contact: Default::default(),
            bot_addr: ([127, 0, 0, 1], 19791).into(),
            uapis: Uapis::default(),
            #[cfg(feature = "qq")]
            qq: None,
        }
    }
}

impl Config {
    fn template(authbot: bool) -> Self {
        let mut cfg = Self::default();
        if authbot {
            cfg.bind = ([0, 0, 0, 0], PORT).into();
            #[cfg(feature = "qq")]
            {
                cfg.qq = Some(Default::default());
            }
        }
        cfg
    }

    fn save_template(path: &Path, authbot: bool) -> io::Result<()> {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(path)?;
        let template = Self::template(authbot);
        if authbot {
            let mut data = serde_json::to_value(template)?;
            if let Some(obj) = data.as_object_mut() {
                obj.remove("chartbot_key_file");
                obj.remove("bot_addr");
            }
            serde_json::to_writer_pretty(&mut file, &data)?;
        } else {
            serde_json::to_writer_pretty(&mut file, &template)?;
        }
        writeln!(file)
    }
    fn read(path: &Path) -> io::Result<Self> {
        let content = fs::read_to_string(path)?;
        let mut cfg: Self =
            serde_json::from_str(content.trim_start_matches('\u{feff}')).map_err(|e| {
                io::Error::other(format!(
                    "配置文件第 {} 行第 {} 列无效，请检查字段和类型",
                    e.line(),
                    e.column()
                ))
            })?;
        let base = path.parent().unwrap_or(Path::new("."));
        for field in [&mut cfg.charts, &mut cfg.assets, &mut cfg.chartbot_key_file] {
            if !field.as_os_str().is_empty() && field.is_relative() {
                *field = base.join(&*field);
            }
        }
        #[cfg(feature = "qq")]
        if let Some(qq) = &mut cfg.qq
            && qq.identity_file.is_relative()
        {
            qq.identity_file = base.join(&qq.identity_file);
        }
        Ok(cfg)
    }
    fn start(self, authbot: bool) -> io::Result<Server> {
        #[cfg(feature = "qq")]
        let mut qq = self.qq;
        #[cfg(feature = "qq")]
        if let Some(config) = qq.as_mut() {
            if let Ok(id) = env::var("OPPHILON_QQ_APP_ID")
                && !id.trim().is_empty()
            {
                config.app_id = id;
            }
            if let Ok(secret) = env::var("OPPHILON_QQ_APP_SECRET")
                && !secret.trim().is_empty()
            {
                config.app_secret = secret;
            }
            if config.app_id.trim().is_empty() && config.app_secret.trim().is_empty() {
                if authbot {
                    return Err(io::Error::other(
                        "请在 server.json 的 qq 中填写 Bot 的 app_id 和 app_secret",
                    ));
                }
                println!("QQ 验证    未启用（qq.app_id / qq.app_secret 为空，访客模式启动）");
                qq = None;
            }
        }
        #[cfg(feature = "qq")]
        let integrated = qq.is_some();
        #[cfg(not(feature = "qq"))]
        let integrated = false;
        if authbot && !integrated {
            return Err(io::Error::other("AuthBot 需要 server.json 中的 qq 配置"));
        }
        if integrated && !self.chartbot_key_file.as_os_str().is_empty() {
            return Err(io::Error::other("内置 QQ 验证与外部 ChartBot 只能启用一种"));
        }
        if self.charts.as_os_str().is_empty() {
            return Err(io::Error::other("charts 不能为空"));
        }
        let mut server = Server::bind(self.bind, &self.charts)?;
        if !self.assets.as_os_str().is_empty() {
            server = server.mount(&self.assets)?;
        }
        #[cfg(feature = "qq")]
        if let Some(config) = qq {
            server = server.qq(config)?;
        }
        if !self.chartbot_key_file.as_os_str().is_empty() {
            server = server.chartbot(self.bot_addr, &self.chartbot_key_file)?;
            server = server.qq_contact(self.qq_contact)?;
            println!(
                "ChartBot 群聊 / 私聊验证已启用    {}",
                server.bot_addr().unwrap()
            );
        } else if !integrated {
            println!("访客模式    仅建议在可信局域网内使用");
        }
        let key = env::var("OPPHILON_UAPIS_KEY")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(self.uapis.api_key);
        if !key.trim().is_empty() || self.uapis.use_guest_quota {
            let api_key = (!key.trim().is_empty()).then_some(key.as_str());
            server = server.uapis(api_key)?;
            println!(
                "UAPIS 发言审核    {}",
                if api_key.is_some() {
                    "优先使用访客免费额度，用尽后使用 API Key"
                } else {
                    "仅使用访客免费额度"
                }
            );
        } else {
            println!("UAPIS 发言审核    未启用");
        }
        println!(
            "OpPhilon   {}   /   {} charts   /   {}",
            server.addr(),
            server.songs(),
            self.charts.display()
        );
        Ok(server)
    }
}
fn usage() {
    println!(
        "OpPhilon Server\n  --config <server.json>    加载指定配置\n  --init                    生成配置后退出，不覆盖已有配置\n  --bind <IP:port>          游戏监听地址\n  --charts <folder>         常驻 PEZ / ZIP 曲库\n  --assets <ZIP or folder>  整包或分章节 AssetsPacks\n  --chartbot-key <file>     启用 ChartBot 登录\n  --bot-addr <IP:port>      本机 Bot 接口\n  --uapis                   启用审核，未配置密钥时使用访客额度\n  密钥可填入 server.json 的 uapis.api_key 或环境变量 OPPHILON_UAPIS_KEY"
    );
    #[cfg(feature = "qq")]
    println!(
        "  内置 QQ 登录：server.json 的 qq.app_id / qq.app_secret\n    transport: websocket（默认，无需公网回调）或 webhook（回调 /v1/qq）\n    mode: group / private / both；groups 填 group_openid 白名单，留空允许全部\n    环境变量 OPPHILON_QQ_APP_ID、OPPHILON_QQ_APP_SECRET 可覆盖凭据\n  QQ 验证：在群内 @机器人 直接发送游戏显示的验证码，再直接发送四位确认数字\n    管理：@机器人 发送 取消 / 状态 / 下线；旧的 /opphilon 前缀仍兼容"
    );
}

fn configure(mut args: Vec<String>, authbot: bool) -> io::Result<Option<Config>> {
    if args.iter().any(|a| matches!(a.as_str(), "--help" | "-h")) {
        usage();
        if authbot {
            println!(
                "AuthBot 需要 server.json 中的 qq.app_id 和 qq.app_secret，或环境变量 OPPHILON_QQ_APP_ID / OPPHILON_QQ_APP_SECRET"
            );
        }
        return Ok(None);
    }
    let portable = args.is_empty();
    let init = args.iter().any(|a| a == "--init");
    let explicit = args.iter().position(|a| a == "--config");
    let path = if let Some(i) = explicit {
        if i + 1 >= args.len() {
            return Err(io::Error::other("--config 缺少文件名"));
        }
        let path = PathBuf::from(&args[i + 1]);
        args.drain(i..i + 2);
        path
    } else if portable || authbot {
        env::current_exe()?.with_file_name("server.json")
    } else {
        "server.json".into()
    };
    if init || portable && !path.exists() {
        Config::save_template(&path, authbot)?;
        println!("已生成配置    {}", path.display());
        if init || authbot {
            if authbot {
                println!("请填入 qq.app_id、qq.app_secret 后重新启动。");
            }
            return Ok(None);
        }
    }
    let mut config = if authbot || portable || explicit.is_some() {
        println!("配置文件    {}", path.display());
        Config::read(&path)?
    } else {
        Config::default()
    };
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let mut next = || {
            iter.next()
                .ok_or_else(|| io::Error::other("缺少参数值，请用 --help 查看用法"))
        };
        match arg.as_str() {
            "--bind" => {
                config.bind = next()?
                    .parse()
                    .map_err(|_| io::Error::other("无效的监听地址"))?
            }
            "--charts" => config.charts = next()?.into(),
            "--assets" => config.assets = next()?.into(),
            "--chartbot-key" => config.chartbot_key_file = next()?.into(),
            "--bot-addr" => {
                config.bot_addr = next()?
                    .parse()
                    .map_err(|_| io::Error::other("无效的 Bot 地址"))?
            }
            "--uapis" => config.uapis.use_guest_quota = true,
            _ => return Err(io::Error::other("不支持的参数，请用 --help 查看用法")),
        }
    }
    Ok(Some(config))
}

pub async fn run(authbot: bool) -> io::Result<()> {
    let args = env::args().skip(1).collect();
    if let Some(cfg) = configure(args, authbot)? {
        cfg.start(authbot)?.serve().await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn config_is_portable_and_never_overwrites_secrets() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("server.json");
        Config::save_template(&file, false).unwrap();
        let cfg = Config::read(&file).unwrap();
        assert!(cfg.uapis.api_key.is_empty() && !cfg.uapis.use_guest_quota);
        assert_eq!(cfg.charts, dir.path().join("RoomCharts"));
        fs::write(
            &file,
            "\u{feff}{\"uapis\":{\"api_key\":\"test\"},\"assets\":\"packs\"}",
        )
        .unwrap();
        assert!(Config::save_template(&file, false).is_err());
        let cfg = Config::read(&file).unwrap();
        assert_eq!(cfg.uapis.api_key, "test");
        assert_eq!(cfg.assets, dir.path().join("packs"));
    }
}
