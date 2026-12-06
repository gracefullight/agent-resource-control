//! Redaction applied to every free-text field before a diagnostics entry is
//! written (`diagnostics.local`, Phase 4 closeout Lane C):
//!
//! - the home directory (as given, canonical, and its `/private` alias)
//!   becomes `~`;
//! - credentialed URLs keep their scheme and host, and the `user:pass`
//!   before `@` becomes `[redacted]`;
//! - the value of a secret-like key (`TOKEN`, `KEY`, `SECRET`, `PASSWORD`,
//!   `COOKIE`, `AUTH`, `CREDENTIAL`, `SESSION`, ...) is masked as
//!   `KEY=value`, as `--key value` or `--key=value` argv, and as a JSON
//!   object member (environment maps included);
//! - `Bearer` tokens, `Cookie:`/`Authorization:` header values and
//!   well-known token prefixes are masked;
//! - conversation text (`prompt`, `messages`, `content`, `transcript`, ...)
//!   is never written.
//!
//! Text is bounded to [`MAX_TEXT_CHARS`] characters and JSON to
//! [`MAX_DEPTH`] levels.
use serde_json::Value;
use std::{ffi::OsStr, path::Path};

pub(crate) const MASK: &str = "[redacted]";
pub(crate) const MAX_TEXT_CHARS: usize = 512;
pub(crate) const MAX_DEPTH: usize = 8;

const SECRET_WORDS: [&str; 12] = [
    "TOKEN",
    "SECRET",
    "PASSWORD",
    "PASSWD",
    "PASSPHRASE",
    "KEY",
    "COOKIE",
    "CREDENTIAL",
    "AUTH",
    "SESSION",
    "PRIVATE",
    "SIGNATURE",
];
const CONVERSATION_KEYS: [&str; 12] = [
    "prompt",
    "prompts",
    "conversation",
    "transcript",
    "message_text",
    "messages",
    "content",
    "completion",
    "input_text",
    "output_text",
    "body",
    "chat",
];
const TOKEN_PREFIXES: [&str; 7] = ["ghp_", "gho_", "ghs_", "github_pat_", "sk-", "xox", "AKIA"];
const HEADERS: [&str; 3] = ["cookie:", "authorization:", "set-cookie:"];

/// Whether `key` names a secret (case-insensitive, leading dashes ignored).
pub(crate) fn secret_like(key: &str) -> bool {
    let key = key.trim_start_matches('-').to_ascii_uppercase();
    !key.is_empty() && SECRET_WORDS.iter().any(|word| key.contains(word))
}

fn conversation_like(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    CONVERSATION_KEYS.contains(&key.as_str())
}

pub(crate) struct Redactor {
    /// Home spellings, longest first.
    homes: Vec<String>,
}

impl Redactor {
    pub(crate) fn from_home(home: Option<&OsStr>) -> Self {
        let mut homes = Vec::new();
        if let Some(home) = home.and_then(OsStr::to_str) {
            let trimmed = home.trim_end_matches('/');
            let mut spellings = vec![trimmed.to_owned()];
            if let Ok(canonical) = std::fs::canonicalize(Path::new(trimmed)) {
                if let Some(text) = canonical.to_str() {
                    spellings.push(text.to_owned());
                }
            }
            for spelling in spellings.clone() {
                if let Some(rest) = spelling.strip_prefix("/private") {
                    spellings.push(rest.to_owned());
                } else if spelling.starts_with("/var/") || spelling.starts_with("/tmp/") {
                    spellings.push(format!("/private{spelling}"));
                }
            }
            for spelling in spellings {
                if spelling.len() > 1 && !homes.contains(&spelling) {
                    homes.push(spelling);
                }
            }
        }
        homes.sort_by_key(|home| std::cmp::Reverse(home.len()));
        Self { homes }
    }

    /// One redacted, bounded free-text field.
    pub(crate) fn text(&self, text: &str) -> String {
        let mut out = self.homes.iter().fold(text.to_owned(), |t, h| home(&t, h));
        out = headers(&out);
        out = words(&out);
        if out.chars().count() > MAX_TEXT_CHARS {
            out = out.chars().take(MAX_TEXT_CHARS).collect::<String>() + "…";
        }
        out
    }

    /// A redacted JSON value: secret-like and conversation members masked,
    /// every string redacted as [`Self::text`], argv flags masked across
    /// array elements.
    pub(crate) fn value(&self, value: &Value) -> Value {
        self.walk(value, 0)
    }

    fn walk(&self, value: &Value, depth: usize) -> Value {
        if depth >= MAX_DEPTH {
            return Value::String(MASK.into());
        }
        match value {
            Value::String(text) => Value::String(self.text(text)),
            Value::Object(map) => Value::Object(
                map.iter()
                    .map(|(key, member)| {
                        let masked =
                            !member.is_null() && (secret_like(key) || conversation_like(key));
                        let member = if masked {
                            Value::String(MASK.into())
                        } else {
                            self.walk(member, depth + 1)
                        };
                        (self.text(key), member)
                    })
                    .collect(),
            ),
            Value::Array(items) => {
                let mut masked_next = false;
                let mut out = Vec::with_capacity(items.len());
                for item in items {
                    if masked_next && item.is_string() {
                        out.push(Value::String(MASK.into()));
                        masked_next = false;
                        continue;
                    }
                    masked_next = item.as_str().is_some_and(|text| {
                        text.starts_with('-') && !text.contains('=') && secret_like(text)
                    });
                    out.push(self.walk(item, depth + 1));
                }
                Value::Array(out)
            }
            other => other.clone(),
        }
    }
}

/// Replace `home` by `~` where it ends at a path boundary.
fn home(text: &str, home: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(home) {
        let after = &rest[at + home.len()..];
        let boundary = after
            .chars()
            .next()
            .is_none_or(|c| !(c.is_alphanumeric() || matches!(c, '.' | '_' | '-')));
        out.push_str(&rest[..at]);
        out.push_str(if boundary { "~" } else { home });
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Mask header values to the end of their line.
fn headers(text: &str) -> String {
    text.split_inclusive('\n')
        .map(|line| {
            let lower = line.to_ascii_lowercase();
            match HEADERS
                .iter()
                .filter_map(|h| lower.find(h).map(|at| at + h.len()))
                .min()
            {
                Some(end) => {
                    let newline = if line.ends_with('\n') { "\n" } else { "" };
                    format!("{} {MASK}{newline}", &line[..end])
                }
                None => line.to_owned(),
            }
        })
        .collect()
}

/// Word-level masks, whitespace preserved.
fn words(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut mask_next = false;
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String, mask_next: &mut bool| {
        if word.is_empty() {
            return;
        }
        if *mask_next {
            out.push_str(MASK);
            *mask_next = false;
        } else {
            *mask_next = word.eq_ignore_ascii_case("bearer")
                || (word.starts_with('-') && !word.contains('=') && secret_like(word));
            out.push_str(&mask_word(word));
        }
        word.clear();
    };
    for c in text.chars() {
        if c.is_whitespace() {
            flush(&mut word, &mut out, &mut mask_next);
            out.push(c);
        } else {
            word.push(c);
        }
    }
    flush(&mut word, &mut out, &mut mask_next);
    out
}

fn mask_word(word: &str) -> String {
    if TOKEN_PREFIXES.iter().any(|prefix| {
        word.trim_start_matches(['"', '\'', '('])
            .starts_with(prefix)
            && word.len() > prefix.len() + 7
    }) {
        return MASK.into();
    }
    assignments(&userinfo(word))
}

/// `user:pass@` becomes `[redacted]@`.
fn userinfo(word: &str) -> String {
    let stop = |c: char| "/\\\"'<>()[]{},;=".contains(c);
    let mut out = String::with_capacity(word.len());
    let mut start = 0;
    for (at, _) in word.match_indices('@') {
        if at < start {
            continue;
        }
        let head = &word[start..at];
        let from = head.rfind(stop).map_or(0, |i| i + 1);
        let candidate = &head[from..];
        out.push_str(&head[..from]);
        match candidate.split_once(':') {
            Some((user, pass)) if !user.is_empty() && !pass.is_empty() => out.push_str(MASK),
            _ => out.push_str(candidate),
        }
        out.push('@');
        start = at + 1;
    }
    out.push_str(&word[start..]);
    out
}

/// `KEY=value` with a secret-like `KEY` becomes `KEY=[redacted]`; the value
/// ends at `&`, `;`, `,` or a quote.
fn assignments(word: &str) -> String {
    let key_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.');
    let end_char = |c: char| matches!(c, '&' | ';' | ',' | '"' | '\'');
    let mut out = String::with_capacity(word.len());
    let mut rest = word;
    while let Some(eq) = rest.find('=') {
        let head = &rest[..eq];
        let key_start = head.rfind(|c| !key_char(c)).map_or(0, |i| i + 1);
        out.push_str(head);
        out.push('=');
        let after = &rest[eq + 1..];
        if secret_like(&head[key_start..]) {
            let end = after.find(end_char).unwrap_or(after.len());
            if end > 0 {
                out.push_str(MASK);
            }
            rest = &after[end..];
        } else {
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn redactor() -> Redactor {
        Redactor::from_home(Some("/Users/fixture-user/".as_ref()))
    }

    #[test]
    fn the_home_path_becomes_a_tilde_only_at_a_path_boundary() {
        let r = redactor();
        assert_eq!(r.text("/Users/fixture-user/pkg x"), "~/pkg x");
        assert_eq!(r.text("at /Users/fixture-user"), "at ~");
        assert_eq!(
            r.text("/Users/fixture-user2/pkg"),
            "/Users/fixture-user2/pkg"
        );
        let tmp = Redactor::from_home(Some("/var/folders/x/home".as_ref()));
        assert_eq!(tmp.text("/private/var/folders/x/home/a"), "~/a");
        assert_eq!(Redactor::from_home(Some("/".as_ref())).text("/etc"), "/etc");
    }

    #[test]
    fn credentialed_urls_keep_scheme_and_host_only() {
        let r = redactor();
        assert_eq!(
            r.text("clone https://alice:pw-1@example.invalid/a.git failed"),
            "clone https://[redacted]@example.invalid/a.git failed"
        );
        assert_eq!(r.text("u=alice:pw@host"), "u=[redacted]@host");
        assert_eq!(
            r.text("mail alice@example.invalid"),
            "mail alice@example.invalid"
        );
    }

    #[test]
    fn secret_like_assignments_and_flags_are_masked() {
        let r = redactor();
        assert_eq!(
            r.text("GITHUB_TOKEN=abc123 PATH=/usr/bin api_key=k1&x=2"),
            "GITHUB_TOKEN=[redacted] PATH=/usr/bin api_key=[redacted]&x=2"
        );
        assert_eq!(
            r.text("tool --token s3cr3t --password=hunter2 --verbose yes"),
            "tool --token [redacted] --password=[redacted] --verbose yes"
        );
        assert_eq!(
            r.text("Authorization: Bearer abc.def"),
            "Authorization: [redacted]"
        );
        assert_eq!(
            r.text("use bearer abc.def now"),
            "use bearer [redacted] now"
        );
        assert_eq!(
            r.text("Cookie: sid=1; theme=dark\nnext"),
            "Cookie: [redacted]\nnext"
        );
        assert_eq!(r.text("key ghp_0123456789abcdef"), "key [redacted]");
    }

    #[test]
    fn json_members_argv_and_environment_are_masked() {
        let r = redactor();
        let value = r.value(&json!({
            "argv": ["tool", "--api-key", "k-123", "--out", "/Users/fixture-user/o"],
            "env": {"AWS_SECRET_ACCESS_KEY": "s-1", "LANG": "C", "HOME": "/Users/fixture-user"},
            "prompt": "please refactor my secret project",
            "messages": [{"role": "user"}],
            "session_id": "vendor-session",
            "cookie": "sid=1",
            "count": 3,
            "none": null,
        }));
        assert_eq!(
            value,
            json!({
                "argv": ["tool", "--api-key", MASK, "--out", "~/o"],
                "env": {"AWS_SECRET_ACCESS_KEY": MASK, "LANG": "C", "HOME": "~"},
                "prompt": MASK,
                "messages": MASK,
                "session_id": MASK,
                "cookie": MASK,
                "count": 3,
                "none": null,
            })
        );
    }

    #[test]
    fn text_and_depth_are_bounded() {
        let r = redactor();
        let long = "a".repeat(MAX_TEXT_CHARS + 50);
        assert_eq!(r.text(&long).chars().count(), MAX_TEXT_CHARS + 1);
        let mut deep = json!("leaf");
        for _ in 0..(MAX_DEPTH + 2) {
            deep = json!({ "n": deep });
        }
        assert!(!r.value(&deep).to_string().contains("leaf"));
    }
}
