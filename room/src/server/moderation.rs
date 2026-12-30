//! Optional UAPIS review. The only payload field is the message body.
//! Credentials stay in the room process. Redirects and body logging are off.
use super::*;
use reqwest::{
    Client,
    header::{AUTHORIZATION, HeaderValue},
};
use std::{collections::VecDeque, time::SystemTime};
mod quota;
use quota::GuestQuota;

const URL: &str = "https://uapis.cn/api/v1/text/profanitycheck";
const BALANCE: &str = "https://uapis.cn/api/v1/billing/balance";
const EMPTY: &str = "本月访客审核额度已用尽，消息未发送";
const BUSY: &str = "发言审核繁忙，请稍后再发";
const BLOCKED: &str = "这条消息未通过审核，请修改后重发";
const OFFLINE: &str = "发言审核暂时不可用，消息未发送";

pub(super) struct Filter {
    client: Client,
    endpoint: String,
    key: Option<HeaderValue>,
    quota: Mutex<GuestQuota>,
    calls: Mutex<VecDeque<Instant>>,
}

#[derive(Deserialize)]
struct Verdict {
    status: String,
    #[serde(default)]
    forbidden_words: Vec<String>,
}
impl Filter {
    pub fn new(key: Option<&str>) -> io::Result<Self> {
        let key = if let Some(raw) = key {
            let k = raw.trim();
            if k.is_empty() || k.chars().any(char::is_whitespace) {
                return Err(io::Error::other("UAPIS API Key 格式无效"));
            }
            let mut value = HeaderValue::from_str(&format!("Bearer {k}"))
                .map_err(|_| io::Error::other("UAPIS API Key 格式无效"))?;
            value.set_sensitive(true);
            Some(value)
        } else {
            None
        };
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_millis(3500))
            .build()
            .map_err(io::Error::other)?;
        Ok(Self {
            client,
            endpoint: URL.into(),
            key,
            quota: Default::default(),
            calls: Default::default(),
        })
    }
    fn observe(&self, headers: &HeaderMap, denied: bool) -> bool {
        self.quota
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .observe(headers, denied, self.key.is_some(), SystemTime::now())
    }
    pub(super) async fn refresh_quota(&self) {
        let result = self.client.get(BALANCE).send().await;
        if !result.is_ok_and(|r| r.status() == StatusCode::OK && self.observe(r.headers(), false)) {
            println!("UAPIS 访客免费额度    暂时无法查询，将从审核响应更新");
        }
    }
    fn reserve(&self) -> Result<(), &'static str> {
        let mut calls = self.calls.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        while calls
            .front()
            .is_some_and(|t| now.duration_since(*t) >= Duration::from_secs(1))
        {
            calls.pop_front();
        }
        if calls.len() >= 4 {
            return Err(BUSY);
        }
        calls.push_back(now);
        Ok(())
    }
    pub async fn check(&self, text: &str) -> Result<(), &'static str> {
        self.reserve()?;
        let body = serde_json::json!({"text":text}).to_string();
        let mut keyed = self
            .quota
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .exhausted(SystemTime::now());
        let bytes = loop {
            let mut request = self
                .client
                .post(&self.endpoint)
                .header("Content-Type", "application/json")
                .body(body.clone());
            if keyed {
                request = request.header(AUTHORIZATION, self.key.as_ref().ok_or(EMPTY)?.clone());
            }
            let mut response = request.send().await.map_err(|_| OFFLINE)?;
            let limited = response.status() == StatusCode::TOO_MANY_REQUESTS;
            if !limited && response.status() != StatusCode::OK {
                return Err(OFFLINE);
            }
            if !limited && !keyed {
                // This verdict already consumed the credit, even if it was the last.
                self.observe(response.headers(), false);
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|_| OFFLINE)? {
                if bytes.len() + chunk.len() > 16384 {
                    return Err(OFFLINE);
                }
                bytes.extend_from_slice(&chunk);
            }
            if !limited {
                break bytes;
            }
            if keyed || !quota::monthly_denial(response.headers(), &bytes) {
                return Err(BUSY);
            }
            self.observe(response.headers(), true);
            keyed = true;
        };
        let verdict: Verdict = serde_json::from_slice(&bytes).map_err(|_| OFFLINE)?;
        match verdict.status.as_str() {
            "ok" if verdict.forbidden_words.is_empty() => Ok(()),
            "forbidden" | "ok" => Err(BLOCKED),
            _ => Err(OFFLINE),
        }
    }
}

// No account, QQ message, API credit or external network is used by these tests.
#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Bytes, routing::post};

    // Record every request, including retries, so extra sends fail assertions.
    async fn fixture(key: Option<&str>) -> (Filter, Arc<Mutex<Vec<(String, bool)>>>) {
        let log = Arc::new(Mutex::new(Vec::new()));
        let calls = log.clone();
        let router = Router::new().route(
            "/check",
            post(move |headers: HeaderMap, body: Bytes| async move {
                let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
                let text = json["text"].as_str().unwrap();
                let keyed = headers.contains_key(AUTHORIZATION);
                calls.lock().unwrap().push((text.to_owned(), keyed));
                let ok = r#"{"status":"ok"}"#;
                let limited = StatusCode::TOO_MANY_REQUESTS;
                if keyed {
                    assert_eq!(headers[AUTHORIZATION], "Bearer synthetic-key");
                    if text == "again" {
                        return (limited, [("uapi-debit-status", "quota_exhausted")])
                            .into_response();
                    }
                    return ([("ratelimit", r#""billing-quota";r=200"#)], ok).into_response();
                }
                match text {
                    "first" => (
                        [(
                            "ratelimit",
                            r#""visitor-rate";r=0,"visitor-quota";r=1;uapi-unit="credits";t=3600"#,
                        )],
                        ok,
                    )
                        .into_response(),
                    "last" => (
                        [("ratelimit", r#""visitor-quota";r=0;t=3600"#)],
                        r#"{"status":"forbidden"}"#,
                    )
                        .into_response(),
                    "empty" => {
                        (limited, r#"{"code":"VISITOR_MONTHLY_QUOTA_EXHAUSTED"}"#).into_response()
                    }
                    "again" => {
                        (limited, [("uapi-debit-status", "quota_exhausted")]).into_response()
                    }
                    "busy" => (limited, [("uapi-debit-status", "rate_limited")]).into_response(),
                    "broken" => StatusCode::BAD_GATEWAY.into_response(),
                    _ => ok.into_response(),
                }
            }),
        );
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut filter = Filter::new(key).unwrap();
        filter.endpoint = format!("http://{}/check", socket.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(socket, router).await.unwrap() });
        (filter, log)
    }

    #[tokio::test]
    async fn last_guest_verdict_is_final_and_next_message_uses_key() {
        let (filter, log) = fixture(Some("synthetic-key")).await;
        assert_eq!(filter.check("first").await, Ok(()));
        assert_eq!(filter.check("last").await, Err(BLOCKED));
        assert_eq!(filter.check("next").await, Ok(()));
        assert_eq!(
            *log.lock().unwrap(),
            [
                ("first".into(), false),
                ("last".into(), false),
                ("next".into(), true)
            ]
        );
    }

    #[tokio::test]
    async fn only_explicit_guest_exhaustion_retries() {
        let (filter, log) = fixture(Some("synthetic-key")).await;
        assert_eq!(filter.check("busy").await, Err(BUSY));
        assert_eq!(filter.check("broken").await, Err(OFFLINE));
        assert_eq!(filter.check("empty").await, Ok(()));
        assert_eq!(filter.check("next").await, Ok(()));
        assert_eq!(
            *log.lock().unwrap(),
            [
                ("busy".into(), false),
                ("broken".into(), false),
                ("empty".into(), false),
                ("empty".into(), true),
                ("next".into(), true)
            ]
        );
    }

    #[tokio::test]
    async fn exhaustion_fails_closed_without_a_key_or_if_retry_fails() {
        let (filter, log) = fixture(None).await;
        assert_eq!(filter.check("empty").await, Err(EMPTY));
        assert_eq!(filter.check("next").await, Err(EMPTY));
        assert_eq!(*log.lock().unwrap(), [("empty".into(), false)]);
        let (filter, log) = fixture(Some("synthetic-key")).await;
        assert_eq!(filter.check("again").await, Err(BUSY));
        assert_eq!(
            *log.lock().unwrap(),
            [("again".into(), false), ("again".into(), true)]
        );
    }

    #[tokio::test]
    async fn only_checked_text_passes() {
        async fn verify(headers: HeaderMap, body: Bytes) -> Response {
            assert!(!headers.contains_key(AUTHORIZATION));
            let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
            assert_eq!(json.as_object().unwrap().len(), 1);
            match json["text"].as_str().unwrap() {
                "hello" => r#"{"status":"ok","forbidden_words":[]}"#.into_response(),
                "blocked" => {
                    r#"{"status":"forbidden","masked_text":"***","forbidden_words":["x"]}"#
                        .into_response()
                }
                "unknown" => r#"{"status":"unexpected"}"#.into_response(),
                _ => StatusCode::TOO_MANY_REQUESTS.into_response(),
            }
        }
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut filter = Filter::new(Some("synthetic-key")).unwrap();
        filter.endpoint = format!("http://{}/check", socket.local_addr().unwrap());
        let t = tokio::spawn(async move {
            axum::serve(socket, Router::new().route("/check", post(verify)))
                .await
                .unwrap()
        });
        assert_eq!(filter.check("hello").await, Ok(()));
        assert_eq!(filter.check("blocked").await, Err(BLOCKED));
        assert_eq!(filter.check("unknown").await, Err(OFFLINE));
        assert_eq!(filter.check("limit").await, Err(BUSY));
        assert_eq!(filter.check("hello").await, Err(BUSY));
        t.abort();
    }
}
