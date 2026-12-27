use std::sync::atomic::{AtomicBool, Ordering};

/// Services this launcher never talks to, whatever the terms or a leftover setting say
const BLOCKED_DOMAINS: &[&str] = &["polyfrost.org"];

/// Snowball's own online services, off limits for someone who didn't accept the terms
const GATED_DOMAINS: &[&str] = &["snowball-mc.workers.dev", "sentry.io"];

static DECLINED: AtomicBool = AtomicBool::new(false);

pub fn init(declined: bool) {
    DECLINED.store(declined, Ordering::SeqCst);
}

pub fn decline() {
    DECLINED.store(true, Ordering::SeqCst);
}

#[must_use]
pub fn declined() -> bool {
    DECLINED.load(Ordering::Relaxed)
}

#[must_use]
pub fn blocks_url(url: &str) -> bool {
    match host_of(url) {
        Some(host) => within(&host, BLOCKED_DOMAINS) || (declined() && within(&host, GATED_DOMAINS)),
        None => declined(),
    }
}

/// Whether declining the terms turns this address off
#[must_use]
pub fn is_gated_url(url: &str) -> bool {
    host_of(url).is_none_or(|host| within(&host, GATED_DOMAINS))
}

fn host_of(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    Some(parsed.host_str()?.trim_end_matches('.').to_ascii_lowercase())
}

fn within(host: &str, domains: &[&str]) -> bool {
    domains
        .iter()
        .any(|domain| host == *domain || host.ends_with(&format!(".{domain}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocked_services_stay_blocked_without_asking_about_the_terms() {
        for url in [
            "https://polyfrost.org/share/ABCD",
            "https://plus.polyfrost.org/account/login",
            "wss://PLUS.POLYFROST.ORG./websocket",
            "https://data-v2.polyfrost.org/oneclient/tos.json",
            "https://meta.polyfrost.org/fabric/v0/manifest.json",
            "https://status.polyfrost.org/index.json",
        ] {
            assert!(blocks_url(url), "expected {url} to be blocked");
        }
    }

    #[test]
    fn leaves_everything_else_alone() {
        for url in [
            "https://api.modrinth.com/v2/search",
            "https://launcher-meta.modrinth.com/fabric/v0/manifest.json",
            "https://sessionserver.mojang.com/session",
            "https://notpolyfrost.org",
            "https://polyfrost.org.attacker.com",
            "https://evil-sentry.io.attacker.com",
        ] {
            assert!(!blocks_url(url), "unexpected block on {url}");
            assert!(!is_gated_url(url), "unexpected gate on {url}");
        }
    }

    #[test]
    fn the_terms_gate_snowballs_chat_and_the_crash_reporter() {
        assert!(is_gated_url("https://snowball-chat.snowball-mc.workers.dev/stats"));
        assert!(is_gated_url("wss://snowball-chat.snowball-mc.workers.dev/ws"));
        assert!(is_gated_url("https://o4511714343124992.ingest.us.sentry.io/1"));
    }

    #[test]
    fn unparseable_urls_fail_closed() {
        assert!(is_gated_url("not a url"));
        assert!(is_gated_url(""));
        assert!(is_gated_url("file:///etc/hosts"));
    }
}
