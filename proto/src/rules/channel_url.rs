//! The address a link channel opens: one parse, so the server that stores it and the client that opens it cannot
//! disagree about what it is.

use super::link::LinkTarget;
use std::fmt;

/// The most characters a link channel's address holds once trimmed; a longer one is refused, never cut.
pub const MAX_URL_CHARS: usize = 2048;

/// A link channel's address: `http` or `https`, a host that is a name with a dot or an IP address, no credentials and
/// no white space or control character, 1 to [`MAX_URL_CHARS`] characters. Made only by [`ChannelUrl::parse`].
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
        if counted == 0 || counted > MAX_URL_CHARS {
            return Err(ChannelUrlRefused);
        }
        let target = LinkTarget::parse(text).ok_or(ChannelUrlRefused)?;
        let host = target.host();
        let named = host.starts_with('[') || host.parse::<std::net::Ipv4Addr>().is_ok();
        if target.has_userinfo() || host.ends_with('.') || !(named || host.contains('.')) {
            return Err(ChannelUrlRefused);
        }
        Ok(Self(text.to_string()))
    }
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
        assert!(ChannelUrl::parse("http://203.0.113.9:8080/").is_ok());
        assert!(ChannelUrl::parse("https://[2001:db8::1]/").is_ok());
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
    }
}
