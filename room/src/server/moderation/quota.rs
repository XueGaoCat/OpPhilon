use super::*;
use std::time::SystemTime;

// Both headers can contain several policies on one line or span multiple lines.
// Only visitor-quota is monthly. visitor-rate can reach zero every second.
fn visitor_param(headers: &HeaderMap, header: &str, name: &str) -> Option<u64> {
    headers
        .get_all(header)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|line| line.split(','))
        .find_map(|bucket| {
            let mut fields = bucket.split(';').map(str::trim);
            if fields.next()?.trim_matches('"') != "visitor-quota" {
                return None;
            }
            fields.find_map(|field| {
                let (k, value) = field.split_once('=')?;
                (k.trim() == name)
                    .then(|| value.trim().parse().ok())
                    .flatten()
            })
        })
}

#[derive(Default)]
pub(super) struct GuestQuota {
    remaining: Option<u64>,
    limit: Option<u64>,
    reset: Option<SystemTime>,
}

impl GuestQuota {
    pub(super) fn exhausted(&mut self, now: SystemTime) -> bool {
        if self.reset.is_some_and(|deadline| now >= deadline) {
            *self = Self::default();
        }
        self.remaining == Some(0)
    }

    pub(super) fn observe(
        &mut self,
        headers: &HeaderMap,
        denied: bool,
        has_key: bool,
        now: SystemTime,
    ) -> bool {
        let remaining = if denied {
            0
        } else if let Some(r) = visitor_param(headers, "ratelimit", "r") {
            r
        } else {
            return false;
        };
        self.exhausted(now);
        // Concurrent checks (including the startup balance query) can complete
        // out of order. A late reply cannot restore spent credits.
        if self.remaining.is_some_and(|old| old < remaining) {
            return true;
        }
        self.limit = visitor_param(headers, "ratelimit-policy", "q").or(self.limit);
        if let Some(seconds) = visitor_param(headers, "ratelimit", "t").filter(|t| *t <= 31 * 86400)
        {
            self.reset = Some(now + Duration::from_secs(seconds));
        } else if self.reset.is_none() {
            // Do not keep using a key indefinitely if reset metadata is missing.
            self.reset = Some(now + Duration::from_secs(60));
        }
        self.remaining = Some(remaining);
        let total = self.limit.map(|n| format!(" / {n}")).unwrap_or_default();
        let mode = match (remaining, has_key) {
            (0, true) => "后续使用 API Key",
            (0, false) => "未配置 API Key，暂停发言",
            _ => "使用访客额度，不带 Key",
        };
        println!("UAPIS 访客免费额度    本月剩余 {remaining}{total} 积分    {mode}");
        true
    }
}

pub(super) fn monthly_denial(headers: &HeaderMap, body: &[u8]) -> bool {
    if headers
        .get("uapi-debit-status")
        .is_some_and(|v| v == "quota_exhausted")
    {
        return true;
    }
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(body) else {
        return false;
    };
    [&json["code"], &json["error"], &json["error"]["code"]]
        .iter()
        .any(|v| v.as_str() == Some("VISITOR_MONTHLY_QUOTA_EXHAUSTED"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn use_visitor_window_ignore_late_replies_and_reset() {
        let mut headers = HeaderMap::new();
        headers.append(
            "ratelimit",
            HeaderValue::from_static(r#""visitor-rate";r=4;t=1"#),
        );
        headers.append(
            "ratelimit",
            HeaderValue::from_static(r#""visitor-quota";r=0;uapi-unit="credits";t=100"#),
        );
        headers.insert(
            "ratelimit-policy",
            HeaderValue::from_static(r#""visitor-rate";q=4;w=1,"visitor-quota";q=3500;w=2678400"#),
        );
        let mut quota = GuestQuota::default();
        let now = SystemTime::now();
        assert!(quota.observe(&headers, false, true, now));
        assert_eq!(quota.limit, Some(3500));
        headers.insert(
            "ratelimit",
            HeaderValue::from_static(r#""visitor-quota";r=12;t=120"#),
        );
        quota.observe(&headers, false, true, now);
        assert!(quota.exhausted(now + Duration::from_secs(99)));
        let next_month = now + Duration::from_secs(100);
        assert!(!quota.exhausted(next_month));
        quota.observe(&headers, false, true, next_month);
        assert_eq!(quota.remaining, Some(12));
    }
}
