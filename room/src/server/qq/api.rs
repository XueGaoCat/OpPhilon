use super::{Bot, QqConfig, Reply};
use reqwest::{Method, Url};
use serde_json::{Value, json};
use std::{
    io,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::{Mutex, Semaphore};

const API: &str = "https://api.bot.qq.com";

pub(super) struct Client {
    http: reqwest::Client,
    app: String,
    secret: String,
    token: Mutex<Option<(Instant, String)>>,
    replies: Arc<Semaphore>,
    pub(super) base: String,
}

impl Client {
    pub fn new(cfg: &QqConfig) -> io::Result<Self> {
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(5))
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(io::Error::other)?;
        Ok(Self {
            http,
            app: cfg.app_id.clone(),
            secret: cfg.app_secret.clone(),
            token: Mutex::new(None),
            replies: Arc::new(Semaphore::new(24)),
            base: API.into(),
        })
    }

    pub async fn token(&self) -> Result<String, &'static str> {
        let mut cached = self.token.lock().await;
        if let Some((expires, token)) = &*cached
            && *expires > Instant::now()
        {
            return Ok(token.clone());
        }
        let response = self
            .http
            .post(format!("{}/app/getAppAccessToken", self.base))
            .json(&json!({"appId":self.app, "clientSecret":self.secret}))
            .send()
            .await
            .map_err(|_| "QQ 令牌请求失败")?;
        let data = read(response).await?;
        let token = data["access_token"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("QQ 未返回令牌，请核对 AppID 和 AppSecret")?
            .to_owned();
        let ttl = data["expires_in"]
            .as_u64()
            .or_else(|| data["expires_in"].as_str()?.parse().ok())
            .unwrap_or(7200)
            .clamp(1, 86400);
        *cached = Some((
            Instant::now() + Duration::from_secs(ttl.saturating_sub(60.min(ttl / 2))),
            token.clone(),
        ));
        Ok(token)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
    ) -> Result<Value, &'static str> {
        for attempt in 0..2 {
            let token = self.token().await?;
            let mut request = self
                .http
                .request(method.clone(), format!("{}{path}", self.base))
                .header("Authorization", format!("QQBot {token}"));
            if let Some(data) = &body {
                request = request.json(data);
            }
            let response = request.send().await.map_err(|_| "QQ API 请求失败")?;
            if attempt == 0 && response.status() == reqwest::StatusCode::UNAUTHORIZED {
                let mut cache = self.token.lock().await;
                if cache.as_ref().is_some_and(|(_, v)| v == &token) {
                    *cache = None;
                }
                continue;
            }
            return read(response).await;
        }
        Err("QQ 鉴权失败")
    }

    pub async fn gateway(&self) -> Result<Url, &'static str> {
        let data = self.call(Method::GET, "/gateway/bot", None).await?;
        let url =
            Url::parse(data["url"].as_str().unwrap_or_default()).map_err(|_| "QQ 网关地址无效")?;
        if url.scheme() != "wss"
            || !url.host_str().is_some_and(|h| h.ends_with(".qq.com"))
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err("QQ 网关地址无效");
        }
        Ok(url)
    }

    async fn send(&self, reply: Reply) -> Result<(), &'static str> {
        let route = if reply.group { "groups" } else { "users" };
        let mut url = Url::parse(&self.base).map_err(|_| "QQ API 地址无效")?;
        url.path_segments_mut()
            .map_err(|_| "QQ API 地址无效")?
            .extend(["v2", route, &reply.target, "messages"]);
        let body = json!({"msg_type":0,"msg_id":reply.id,"msg_seq":1,"content":reply.content});
        self.call(Method::POST, url.path(), Some(body)).await?;
        Ok(())
    }
}

impl Bot {
    pub(super) fn reply(self: &Arc<Self>, reply: Reply) {
        let Ok(permit) = self.api.replies.clone().try_acquire_owned() else {
            eprintln!("QQ 回复队列已满");
            return;
        };
        let bot = self.clone();
        tokio::spawn(async move {
            let _permit = permit;
            if let Err(e) = bot.api.send(reply).await {
                eprintln!("QQ 回复失败    {e}");
            }
        });
    }
}

async fn read(mut res: reqwest::Response) -> Result<Value, &'static str> {
    if !res.status().is_success() {
        return Err("QQ API 拒绝请求，请检查凭据和权限");
    }
    let mut data = Vec::new();
    while let Some(bytes) = res.chunk().await.map_err(|_| "QQ API 响应中断")? {
        if data.len() + bytes.len() > 65536 {
            return Err("QQ API 响应过大");
        }
        data.extend_from_slice(&bytes);
    }
    let value: Value = serde_json::from_slice(&data).map_err(|_| "QQ API 响应格式有误")?;
    if value["code"].as_i64().is_some_and(|code| code != 0) {
        return Err("QQ API 业务错误，请检查应用和消息权限");
    }
    Ok(value)
}
