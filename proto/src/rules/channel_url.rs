//! The address a link channel opens: one parse, so the server that stores it and the client that opens it cannot
//! disagree about what it is.

use super::link::LinkTarget;
use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};

/// The most characters a link channel's address holds once trimmed; a longer one is refused, never cut.
pub const MAX_URL_CHARS: usize = 2048;

/// The most characters a host name holds.
const MAX_HOST_CHARS: usize = 253;

/// The most characters one label of a host name holds.
const MAX_LABEL_CHARS: usize = 63;

/// A link channel's address: `http` or `https`, a host, no credentials, a port (if any) from 1, and no white space,
/// control character, `<` or `>`, 1 to [`MAX_URL_CHARS`] characters. The host is an IPv4 address, a bracketed IPv6
/// address, or a name of at least two labels, each of letters, digits and inner hyphens, the last a word of at least
/// two letters or an `xn--` label. Made only by [`ChannelUrl::parse`], which takes its own text again unchanged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelUrl(String);

/// Text that is not a link channel's address.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ChannelUrlRefused;

impl fmt::Display for ChannelUrlRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("A link channel's address must be a web address (http or https) of at most 2048 characters.")
    }
}

impl ChannelUrl {
    /// The address as stored, trimmed.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The address `text` names once trimmed, or the refusal.
    pub fn parse(text: &str) -> Result<Self, ChannelUrlRefused> {
        let text = text.trim();
        let counted = text.chars().take(MAX_URL_CHARS + 1).count();
        if counted == 0 || counted > MAX_URL_CHARS || text.contains(['<', '>']) {
            return Err(ChannelUrlRefused);
        }
        let target = LinkTarget::parse(text).ok_or(ChannelUrlRefused)?;
        if target.has_userinfo() || target.port() == Some(0) || !is_host(target.host()) {
            return Err(ChannelUrlRefused);
        }
        Ok(Self(text.to_string()))
    }
}

/// Whether `host`, as a link writes it, is an IPv4 address, a bracketed IPv6 address or a name with a top label.
fn is_host(host: &str) -> bool {
    if let Some(inside) = host.strip_prefix('[') {
        return inside.strip_suffix(']').is_some_and(|address| address.parse::<Ipv6Addr>().is_ok());
    }
    host.parse::<Ipv4Addr>().is_ok() || is_name(host)
}

/// Whether `host` is a name of two labels or more: each 1 to 63 letters, digits or inner hyphens, the last at least
/// two letters or an `xn--` label, at most 253 characters in all.
fn is_name(host: &str) -> bool {
    let label = |label: &str| {
        (1..=MAX_LABEL_CHARS).contains(&label.chars().count())
            && label.chars().all(|c| c.is_alphanumeric() || c == '-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    let top = |label: &str| {
        label.to_ascii_lowercase().starts_with("xn--")
            || (label.chars().count() >= 2 && label.chars().all(char::is_alphabetic))
    };
    host.chars().count() <= MAX_HOST_CHARS
        && host.split('.').all(label)
        && host.rsplit_once('.').is_some_and(|(_, last)| top(last))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_web_address_is_taken_trimmed_and_anything_else_refused() {
        assert_eq!(
            ChannelUrl::parse("  https://example.invalid/a?b=1#c ").map(|url| url.as_str().to_string()),
            Ok("https://example.invalid/a?b=1#c".to_string())
        );
        for good in [
            "http://203.0.113.9:8080/",
            "https://[2001:db8::1]/",
            "HTTPS://Board.Example.Invalid",
            "https://xn--bcher-kva.example/",
            "https://bücher.example/",
            "https://a-b.example.invalid:65535/x",
        ] {
            assert!(ChannelUrl::parse(good).is_ok(), "{good:?}");
        }
        for bad in [
            "",
            "   ",
            "example.invalid",
            "ftp://example.invalid",
            "javascript:alert(1)",
            "https://",
            "https://ada@example.invalid/",
            "https://ada:pw@example.invalid/",
            "https://localhost/",
            "https://example.invalid./",
            "https://exa mple.invalid/",
            "https://example.invalid/\u{7}",
            "https://example.invalid/<script>",
            "https://[a]/",
            "https://[203.0.113.9]/",
            "https://1.2.3/",
            "https://203.0.113.9.4/",
            "https://exa_mple.invalid/",
            "https://-a.example/",
            "https://a-.example/",
            "https://a..example/",
            "https://example.i/",
            "https://example.invalid:0/",
        ] {
            assert_eq!(ChannelUrl::parse(bad), Err(ChannelUrlRefused), "{bad:?}");
        }
    }

    #[test]
    fn an_address_is_bounded_in_characters_and_refused_never_cut() {
        let prefix = "https://example.invalid/";
        let at = |len: usize| format!("{prefix}{}", "é".repeat(len - prefix.len()));
        assert!(ChannelUrl::parse(&at(MAX_URL_CHARS)).is_ok());
        assert_eq!(ChannelUrl::parse(&at(MAX_URL_CHARS + 1)), Err(ChannelUrlRefused));
        let label = "a".repeat(MAX_LABEL_CHARS);
        assert!(ChannelUrl::parse(&format!("https://{label}.example/")).is_ok());
        assert!(ChannelUrl::parse(&format!("https://{label}a.example/")).is_err());
        let host = [label.as_str(); 4].join(".");
        assert!(host.len() > MAX_HOST_CHARS);
        assert!(ChannelUrl::parse(&format!("https://{host}/")).is_err());
    }

    #[test]
    fn an_address_as_stored_is_taken_again_unchanged() {
        let stored = ChannelUrl::parse(" https://example.invalid/a ").expect("an address");
        assert_eq!(ChannelUrl::parse(stored.as_str()), Ok(stored));
    }
}
