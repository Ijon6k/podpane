use std::sync::OnceLock;

use regex::{Captures, Regex};

struct SanitizerRegexes {
    pem_block: Option<Regex>,
    bearer: Option<Regex>,
    secret_kv: Option<Regex>,
    ipv4: Option<Regex>,
    ipv6: Option<Regex>,
    win_home: Option<Regex>,
    unix_home: Option<Regex>,
}

fn regexes() -> &'static SanitizerRegexes {
    static REGEXES: OnceLock<SanitizerRegexes> = OnceLock::new();
    REGEXES.get_or_init(|| SanitizerRegexes {
        pem_block: Regex::new(
            r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?-----END [A-Z0-9 ]*PRIVATE KEY-----",
        )
        .ok(),
        bearer: Regex::new(r"(?i)(Bearer\s+)[A-Za-z0-9._~+/=-]{8,}").ok(),
        secret_kv: Regex::new(
            r"(?im)\b([A-Z0-9_]*(?:PASSWORD|PASSWD|SECRET|TOKEN|API_KEY|PRIVATE_KEY|DATABASE_URL|DSN|AUTHORIZATION)[A-Z0-9_]*)\s*([:=])\s*([^\s,\x22']+|\x22[^\x22]*\x22|'[^']*')",
        )
        .ok(),
        ipv4: Regex::new(r"\b(?:\d{1,3}\.){3}\d{1,3}\b").ok(),
        ipv6: Regex::new(r"\b(?:[0-9a-fA-F]{1,4}:){2,7}[0-9a-fA-F]{1,4}\b").ok(),
        win_home: Regex::new(r"(?i)[A-Z]:\\Users\\[^\\\s/]+").ok(),
        unix_home: Regex::new(r"/(?:home|Users)/[^/\s]+").ok(),
    })
}

/// Redacts IP addresses, secret values, private keys, and local usernames from diagnostic text.
pub fn sanitize_text(input: &str) -> String {
    let re = regexes();
    let mut out = input.to_string();

    if let Some(rx) = &re.pem_block {
        out = rx.replace_all(&out, "[REDACTED_PRIVATE_KEY]").into_owned();
    }
    if let Some(rx) = &re.bearer {
        out = rx.replace_all(&out, "${1}[REDACTED_TOKEN]").into_owned();
    }
    if let Some(rx) = &re.secret_kv {
        out = rx
            .replace_all(&out, |caps: &Captures<'_>| {
                format!("{}{}[REDACTED]", &caps[1], &caps[2])
            })
            .into_owned();
    }
    if let Some(rx) = &re.ipv4 {
        out = rx
            .replace_all(&out, |caps: &Captures<'_>| {
                let ip = &caps[0];
                if ip == "127.0.0.1" || ip == "0.0.0.0" || !is_valid_ipv4(ip) {
                    ip.to_string()
                } else {
                    "[REDACTED_IP]".to_string()
                }
            })
            .into_owned();
    }
    if let Some(rx) = &re.ipv6 {
        out = rx.replace_all(&out, "[REDACTED_IP]").into_owned();
    }
    if let Some(rx) = &re.win_home {
        out = rx.replace_all(&out, "~").into_owned();
    }
    if let Some(rx) = &re.unix_home {
        out = rx.replace_all(&out, "~").into_owned();
    }

    out
}

fn is_valid_ipv4(s: &str) -> bool {
    let mut count = 0;
    for part in s.split('.') {
        if part.parse::<u8>().is_err() {
            return false;
        }
        count += 1;
    }
    count == 4
}

#[cfg(test)]
mod tests {
    use super::sanitize_text;

    #[test]
    fn redacts_secrets_ips_keys_and_home_paths_while_preserving_loopback() {
        let raw = concat!(
            "connect 192.168.10.44 and 2001:db8:85a3::8a2e:370:7334; ",
            "loopback 127.0.0.1 and 0.0.0.0 ok; ",
            "DB_PASSWORD=supersecret API_KEY=\"tok_123456\" Authorization: Bearer abcdefgh123456; ",
            "paths C:\\Users\\alice\\repo /home/bob/app /Users/carol/.ssh/id_ed25519\n",
            "-----BEGIN OPENSSH PRIVATE KEY-----\nabc123\n-----END OPENSSH PRIVATE KEY-----"
        );

        let cleaned = sanitize_text(raw);
        assert!(!cleaned.contains("192.168.10.44"));
        assert!(!cleaned.contains("2001:db8"));
        assert!(!cleaned.contains("supersecret"));
        assert!(!cleaned.contains("tok_123456"));
        assert!(!cleaned.contains("abcdefgh123456"));
        assert!(!cleaned.contains("alice"));
        assert!(!cleaned.contains("bob"));
        assert!(!cleaned.contains("carol"));
        assert!(!cleaned.contains("abc123"));
        assert!(cleaned.contains("127.0.0.1"));
        assert!(cleaned.contains("0.0.0.0"));
        assert!(cleaned.contains("[REDACTED_PRIVATE_KEY]"));
    }
}
