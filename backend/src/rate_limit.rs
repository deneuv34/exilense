use reqwest::header::HeaderMap;
use serde::{Deserialize, Serialize};

/// Single tier of a GGG rate-limit rule (`limit:interval_secs:penalty_secs`)
/// paired with its current state (`current_hits:interval_secs:active_timeout_secs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateLimitTier {
    pub limit: u32,
    pub interval_secs: u64,
    pub penalty_secs: u64,
    pub current_hits: u32,
    pub active_timeout_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RateLimitRuleSnapshot {
    pub rule_name: String,
    pub tiers: Vec<RateLimitTier>,
}

impl RateLimitRuleSnapshot {
    pub fn is_account_scoped(&self) -> bool {
        self.rule_name.eq_ignore_ascii_case("account")
    }
}

/// Parsed representation of GGG's dynamic rate-limit headers:
/// - `X-Rate-Limit-Policy`
/// - `X-Rate-Limit-Rules`
/// - `X-Rate-Limit-{Rule}`
/// - `X-Rate-Limit-{Rule}-State`
/// - `Retry-After`
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GggRateLimitSnapshot {
    pub policy: String,
    pub rules: Vec<RateLimitRuleSnapshot>,
    pub retry_after_secs: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CooldownDecision {
    pub global_cooldown_secs: u64,
    pub account_cooldown_secs: u64,
}

impl CooldownDecision {
    pub fn max_secs(self) -> u64 {
        self.global_cooldown_secs.max(self.account_cooldown_secs)
    }
}

impl GggRateLimitSnapshot {
    pub fn from_headers(headers: &HeaderMap, default_policy: &str) -> Option<Self> {
        let policy = header_str(headers, "x-rate-limit-policy")
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| default_policy.to_string());

        let retry_after_secs =
            header_str(headers, "retry-after").and_then(|s| s.trim().parse::<u64>().ok());

        let rules_header = header_str(headers, "x-rate-limit-rules");
        let mut rules = Vec::new();

        if let Some(raw_rules) = rules_header {
            for rule_name in raw_rules
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let lower = rule_name.to_ascii_lowercase();
                let limit_hdr = format!("x-rate-limit-{lower}");
                let state_hdr = format!("x-rate-limit-{lower}-state");

                let limit_tiers = header_str(headers, &limit_hdr)
                    .map(parse_triples)
                    .unwrap_or_default();
                let state_tiers = header_str(headers, &state_hdr)
                    .map(parse_triples)
                    .unwrap_or_default();

                let mut tiers = Vec::new();
                for (lim, st) in limit_tiers.into_iter().zip(state_tiers) {
                    tiers.push(RateLimitTier {
                        limit: lim.0 as u32,
                        interval_secs: lim.1,
                        penalty_secs: lim.2,
                        current_hits: st.0 as u32,
                        active_timeout_secs: st.2,
                    });
                }

                if !tiers.is_empty() {
                    rules.push(RateLimitRuleSnapshot {
                        rule_name: rule_name.to_string(),
                        tiers,
                    });
                }
            }
        }

        if rules.is_empty() && retry_after_secs.is_none() {
            return None;
        }

        Some(Self {
            policy,
            rules,
            retry_after_secs,
        })
    }

    /// Calculates both reactive (429 / active timeout) and proactive (near-ceiling safety margin)
    /// cooldowns so the backend backs off *before* tripping GGG penalty lockouts.
    pub fn compute_cooldown(&self, is_rate_limited_status: bool) -> CooldownDecision {
        let mut global_secs = 0u64;
        let mut account_secs = 0u64;

        for rule in &self.rules {
            let mut rule_cooldown = 0u64;
            for tier in &rule.tiers {
                if tier.active_timeout_secs > 0 {
                    rule_cooldown = rule_cooldown.max(tier.active_timeout_secs);
                } else if tier.limit > 0 && tier.current_hits >= tier.limit {
                    // Ceiling reached — pause before triggering GGG's penalty timeout
                    let pause = tier.interval_secs.clamp(5, 60);
                    rule_cooldown = rule_cooldown.max(pause);
                } else if tier.limit >= 3 && tier.current_hits + 1 >= tier.limit {
                    // Safety cushion: 1 request remaining before ceiling, apply brief pacing
                    let pace = (tier.interval_secs / u64::from(tier.limit)).clamp(2, 15);
                    rule_cooldown = rule_cooldown.max(pace);
                }
            }

            if rule.is_account_scoped() {
                account_secs = account_secs.max(rule_cooldown);
            } else {
                global_secs = global_secs.max(rule_cooldown);
            }
        }

        if let Some(retry_after) = self.retry_after_secs {
            if is_rate_limited_status || retry_after > 0 {
                // If no account rule explicitly triggered, apply Retry-After conservatively
                // to the account bucket (or globally if global rules are present).
                if self.rules.iter().any(|r| !r.is_account_scoped()) || self.rules.is_empty() {
                    global_secs = global_secs.max(retry_after);
                } else {
                    account_secs = account_secs.max(retry_after);
                }
            }
        } else if is_rate_limited_status && global_secs == 0 && account_secs == 0 {
            global_secs = 60;
        }

        CooldownDecision {
            global_cooldown_secs: global_secs,
            account_cooldown_secs: account_secs,
        }
    }
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|v| v.to_str().ok())
}

fn parse_triples(raw: &str) -> Vec<(u64, u64, u64)> {
    raw.split(',')
        .filter_map(|part| {
            let nums: Vec<u64> = part
                .trim()
                .split(':')
                .filter_map(|n| n.trim().parse::<u64>().ok())
                .collect();
            if nums.len() == 3 {
                Some((nums[0], nums[1], nums[2]))
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use reqwest::header::{HeaderName, HeaderValue};

    fn make_headers(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (k, v) in pairs {
            map.insert(
                HeaderName::from_bytes(k.as_bytes()).unwrap(),
                HeaderValue::from_str(v).unwrap(),
            );
        }
        map
    }

    #[test]
    fn parses_ggg_multi_tier_headers_and_triggers_proactive_cushion() {
        let headers = make_headers(&[
            ("X-Rate-Limit-Policy", "backend-item-request-limit"),
            ("X-Rate-Limit-Rules", "Account,Ip"),
            ("X-Rate-Limit-Ip", "45:60:120,180:1800:600"),
            ("X-Rate-Limit-Ip-State", "2:60:0,12:1800:0"),
            ("X-Rate-Limit-Account", "30:60:60,100:1800:600"),
            ("X-Rate-Limit-Account-State", "29:60:0,42:1800:0"),
        ]);

        let snap = GggRateLimitSnapshot::from_headers(&headers, "default").expect("snapshot");
        assert_eq!(snap.policy, "backend-item-request-limit");
        assert_eq!(snap.rules.len(), 2);

        let decision = snap.compute_cooldown(false);
        assert_eq!(decision.global_cooldown_secs, 0);
        // 29/30 hits in 60s window triggers proactive pacing (60/30 = 2s)
        assert_eq!(decision.account_cooldown_secs, 2);
    }

    #[test]
    fn respects_active_timeout_and_retry_after_on_429() {
        let headers = make_headers(&[
            ("X-Rate-Limit-Policy", "character-request-limit"),
            ("X-Rate-Limit-Rules", "Account"),
            ("X-Rate-Limit-Account", "30:60:60,100:1800:600"),
            ("X-Rate-Limit-Account-State", "1:60:0,103:1800:600"),
            ("Retry-After", "600"),
        ]);

        let snap = GggRateLimitSnapshot::from_headers(&headers, "default").expect("snapshot");
        let decision = snap.compute_cooldown(true);
        assert_eq!(decision.account_cooldown_secs, 600);
        assert_eq!(decision.global_cooldown_secs, 0);
    }
}
