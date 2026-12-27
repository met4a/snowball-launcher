//! The chat rules. The server checks every message again, this only gives the writer an answer
//! straight away

use std::collections::VecDeque;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::Regex;

pub const MAX_MESSAGE_LENGTH: usize = 240;
const PER_MINUTE: usize = 12;
const MINUTE: Duration = Duration::from_secs(60);
const GAP: Duration = Duration::from_millis(1500);

const BANNED: &[&str] = &[
    "nigger",
    "nigga",
    "faggot",
    "fag",
    "retard",
    "kys",
    "killyourself",
    "rape",
    "rapist",
    "cunt",
    "whore",
    "slut",
    "bitch",
    "bastard",
    "dick",
    "cock",
    "pussy",
    "penis",
    "vagina",
    "porn",
    "nsfw",
    "sex",
    "anal",
    "blowjob",
    "cum",
    "fuck",
    "shit",
    "asshole",
    "arsehole",
    "wanker",
    "twat",
    "nazi",
    "hitler",
    "suicide",
];

static LINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(https?://|www\.|discord\.gg|discord\.com/invite|[a-z0-9-]+\.(com|net|org|gg|io|xyz|me|tv|co|ru|link|shop|store|app|dev|site|online|club)(/|\b))",
    )
    .expect("valid pattern")
});
static ADDRESS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b\d{1,3}(?:\.\d{1,3}){3}\b").expect("valid pattern"));
static IMAGE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(data:image/|base64,|\.(png|jpe?g|gif|webp|bmp|svg)\b)")
        .expect("valid pattern")
});
static PING_ALL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)@(everyone|here)\b").expect("valid pattern"));

fn is_invisible(ch: char) -> bool {
    ch.is_control()
        || matches!(ch, '\u{200b}'..='\u{200f}' | '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{feff}')
}

/// The letters people swap in to get past a word list
fn unswap(ch: char) -> char {
    match ch {
        '0' => 'o',
        '1' | '!' | '|' => 'i',
        '3' => 'e',
        '4' | '@' => 'a',
        '5' | '$' => 's',
        '7' | '+' => 't',
        '8' => 'b',
        other => other,
    }
}

fn has_banned_word(text: &str) -> bool {
    let letters: String = text
        .to_lowercase()
        .chars()
        .map(unswap)
        .filter(char::is_ascii_lowercase)
        .collect();
    BANNED.iter().any(|word| letters.contains(word))
}

/// The message as it may be sent, or why it may not
pub fn moderate(raw: &str) -> Result<String, String> {
    let visible: String = raw.chars().filter(|ch| !is_invisible(*ch)).collect();
    let mut text = visible.split_whitespace().collect::<Vec<_>>().join(" ");

    if text.is_empty() {
        return Err("Type something first.".into());
    }
    if text.encode_utf16().count() > MAX_MESSAGE_LENGTH {
        return Err(format!("Keep it under {MAX_MESSAGE_LENGTH} characters."));
    }
    if LINK.is_match(&text) || ADDRESS.is_match(&text) {
        return Err("Links and addresses are not allowed in global chat.".into());
    }
    if IMAGE.is_match(&text) {
        return Err("Images cannot be posted in global chat.".into());
    }
    if PING_ALL.is_match(&text) {
        return Err("You cannot ping everyone.".into());
    }
    if has_banned_word(&text) {
        return Err("That word is not allowed here.".into());
    }

    let letters = text.chars().filter(char::is_ascii_alphabetic).count();
    let capitals = text.chars().filter(char::is_ascii_uppercase).count();
    if letters > 6 && capitals * 10 > letters * 7 {
        let mut chars = text.chars();
        let first = chars.next().unwrap_or_default();
        text = std::iter::once(first)
            .chain(chars.as_str().to_lowercase().chars())
            .collect();
    }
    Ok(shorten_repeats(&text))
}

/// Five or more of the same letter in a row become three
fn shorten_repeats(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        let mut count = 1;
        while chars.next_if_eq(&ch).is_some() {
            count += 1;
        }
        let keep = if count >= 5 { 3 } else { count };
        out.extend(std::iter::repeat_n(ch, keep));
    }
    out
}

#[derive(Default)]
pub struct RateLimit {
    sent: VecDeque<Instant>,
}

impl RateLimit {
    /// How long to wait, or nothing when the message may go
    pub fn check(&mut self, now: Instant) -> Option<Duration> {
        while self
            .sent
            .front()
            .is_some_and(|at| now.duration_since(*at) > MINUTE)
        {
            self.sent.pop_front();
        }
        if let Some(last) = self.sent.back()
            && now.duration_since(*last) < GAP
        {
            return Some(GAP - now.duration_since(*last));
        }
        if self.sent.len() >= PER_MINUTE
            && let Some(first) = self.sent.front()
        {
            return Some(MINUTE - now.duration_since(*first));
        }
        self.sent.push_back(now);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordinary_messages_pass_unchanged() {
        assert_eq!(moderate("gg, nice game").unwrap(), "gg, nice game");
        assert_eq!(moderate("  two   spaces ").unwrap(), "two spaces");
    }

    #[test]
    fn links_addresses_images_and_mass_pings_are_refused() {
        for text in [
            "join play.example.net",
            "https://a.b",
            "10.0.0.1:25565",
            "look.png",
            "@everyone hi",
        ] {
            assert!(moderate(text).is_err(), "{text}");
        }
    }

    #[test]
    fn swapped_letters_and_hidden_characters_do_not_hide_a_word() {
        assert!(moderate("n4z1").is_err());
        assert!(moderate("na\u{200b}zi").is_err());
        assert!(moderate("n a z i").is_err());
    }

    #[test]
    fn shouting_and_mashing_are_calmed_down() {
        assert_eq!(moderate("HELLO THERE").unwrap(), "Hello there");
        assert_eq!(moderate("yessssssss").unwrap(), "yesss");
        assert_eq!(moderate("yess").unwrap(), "yess");
    }

    #[test]
    fn length_counts_the_way_the_server_counts() {
        assert!(moderate(&"ab ".repeat(80)).is_ok());
        assert!(moderate(&"ab ".repeat(81)).is_err());
    }

    #[test]
    fn talking_too_fast_has_to_wait() {
        let mut limit = RateLimit::default();
        let start = Instant::now();
        assert_eq!(limit.check(start), None);
        assert!(limit.check(start + Duration::from_millis(500)).is_some());
        for i in 1..PER_MINUTE as u32 {
            assert_eq!(limit.check(start + GAP * i), None);
        }
        assert!(limit.check(start + GAP * 20).is_some());
        assert_eq!(limit.check(start + Duration::from_secs(62)), None);
    }
}
