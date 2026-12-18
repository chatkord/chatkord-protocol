//! What an operator's notice says: the one set of bounds the server that keeps one, the session that sets one and
//! the window that posts one all read, so a notice is refused the same way wherever it is written.

use crate::chatkord_v1::NoticeText as WireNoticeText;
use crate::rules::{LinkTarget, TextRefused, lines_shape};
use std::fmt;

/// The longest a notice's message may be, in characters; a longer one is refused, never cut.
pub const MAX_NOTICE_CHARS: usize = 1_000;

/// The longest a notice's link may be, in bytes; a longer one is refused, never cut.
pub const MAX_NOTICE_LINK_BYTES: usize = 2_048;

/// A notice's text as its operator wrote it, made only by [`NoticeText::parse`]: the message trimmed, the link
/// `https://` or none, and an end that follows its start and has not passed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeText {
    /// The message, trimmed, its new lines kept.
    pub message: String,
    /// The link everyone may open; none for none.
    pub link: Option<String>,
    /// When clients start showing it; none for once it is set.
    pub starts_at: Option<i64>,
    /// When clients stop showing it; none for not until it is removed.
    pub ends_at: Option<i64>,
}

/// Why a notice's text was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeRefused {
    /// The message, as the [`TextRefused`] says: empty, a control or text-direction character other than a new
    /// line, or over [`MAX_NOTICE_CHARS`] characters.
    Message(TextRefused),
    /// The link was not an address, not `https://`, or over [`MAX_NOTICE_LINK_BYTES`] bytes.
    Link,
    /// The end was not after the start.
    EndBeforeStart,
    /// The end had already passed when the notice was set.
    EndPassed,
}

impl fmt::Display for NoticeRefused {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Message(refused) => write!(formatter, "the message is {refused}"),
            Self::Link => formatter.write_str("the link is not an https address within its bound"),
            Self::EndBeforeStart => formatter.write_str("the end is not after the start"),
            Self::EndPassed => formatter.write_str("the end has already passed"),
        }
    }
}

impl NoticeText {
    /// The wire's text, checked as it is taken at `at`: the message trimmed and shaped, a blank link read as none,
    /// and an end after the start and past `at`.
    pub fn parse(text: &WireNoticeText, at: i64) -> Result<Self, NoticeRefused> {
        let message = lines_shape(&text.message, MAX_NOTICE_CHARS).map_err(NoticeRefused::Message)?.to_string();
        let link = match text.link.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(link)
                if link.len() <= MAX_NOTICE_LINK_BYTES && LinkTarget::parse(link).is_some_and(|t| t.is_https()) =>
            {
                Some(link.to_string())
            }
            Some(_) => return Err(NoticeRefused::Link),
        };
        if let (Some(start), Some(end)) = (text.starts_at, text.ends_at)
            && end <= start
        {
            return Err(NoticeRefused::EndBeforeStart);
        }
        if text.ends_at.is_some_and(|end| end <= at) {
            return Err(NoticeRefused::EndPassed);
        }
        Ok(Self { message, link, starts_at: text.starts_at, ends_at: text.ends_at })
    }
}

/// Whether a notice with these times shows at `at`: from its start (once it is set, when it has none) until its
/// end (until it is removed, when it has none).
pub fn notice_shows(starts_at: Option<i64>, ends_at: Option<i64>, at: i64) -> bool {
    starts_at.is_none_or(|start| at >= start) && ends_at.is_none_or(|end| at < end)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chatkord_v1::NoticeText as Wire;

    const AT: i64 = 1_700_000_000;

    fn wire(message: &str) -> Wire {
        Wire { message: message.to_string(), ..Wire::default() }
    }

    fn times(starts_at: Option<i64>, ends_at: Option<i64>) -> Wire {
        Wire { message: "Back soon.".into(), starts_at, ends_at, ..Wire::default() }
    }

    #[test]
    fn the_notice_message_is_trimmed_keeps_its_new_lines_and_is_bounded() {
        let kept = NoticeText::parse(&wire("  Maintenance on Saturday.\nBack by 10:15.  "), AT).expect("valid");
        assert_eq!(kept.message, "Maintenance on Saturday.\nBack by 10:15.");
        assert_eq!(NoticeText::parse(&wire("   "), AT), Err(NoticeRefused::Message(TextRefused::Empty)));
        let longest = "n".repeat(MAX_NOTICE_CHARS);
        assert_eq!(NoticeText::parse(&wire(&longest), AT).expect("exactly the bound").message, longest);
        let over = "n".repeat(MAX_NOTICE_CHARS + 1);
        assert_eq!(NoticeText::parse(&wire(&over), AT), Err(NoticeRefused::Message(TextRefused::TooLong)));
        for control in ['\t', '\r', '\u{202E}', '\u{200F}'] {
            let held = format!("a{control}b");
            assert_eq!(
                NoticeText::parse(&wire(&held), AT),
                Err(NoticeRefused::Message(TextRefused::ControlCharacter)),
                "{control:?}"
            );
        }
    }

    #[test]
    fn the_notice_link_is_https_only_and_bounded() {
        let with = |link: &str| Wire { message: "Back soon.".into(), link: Some(link.to_string()), ..Wire::default() };
        for link in ["https://example.invalid", "https://example.invalid:8443/status?x=1"] {
            assert_eq!(NoticeText::parse(&with(link), AT).expect("https").link.as_deref(), Some(link), "{link:?}");
        }
        for link in ["http://example.invalid", "example.invalid", "https:/x", "https://exa mple.invalid"] {
            assert_eq!(NoticeText::parse(&with(link), AT), Err(NoticeRefused::Link), "{link:?}");
        }
        let longest = format!("https://example.invalid/{}", "s".repeat(MAX_NOTICE_LINK_BYTES - 24));
        assert_eq!(longest.len(), MAX_NOTICE_LINK_BYTES);
        assert!(NoticeText::parse(&with(&longest), AT).is_ok(), "exactly the bound");
        assert_eq!(
            NoticeText::parse(&with(&format!("{longest}x")), AT),
            Err(NoticeRefused::Link),
            "one byte over is refused, never cut"
        );
        assert_eq!(NoticeText::parse(&with(""), AT).expect("blank is none").link, None);
        assert_eq!(NoticeText::parse(&with("   "), AT).expect("spaces are none").link, None);
    }

    #[test]
    fn a_notice_end_follows_its_start_and_has_not_passed() {
        let kept = NoticeText::parse(&times(Some(AT - 10), Some(AT + 10)), AT).expect("one that is running");
        assert_eq!((kept.starts_at, kept.ends_at), (Some(AT - 10), Some(AT + 10)));
        assert!(NoticeText::parse(&times(Some(AT + 60), Some(AT + 120)), AT).is_ok(), "one that will start");
        assert_eq!(NoticeText::parse(&times(Some(AT + 10), Some(AT + 10)), AT), Err(NoticeRefused::EndBeforeStart));
        assert_eq!(NoticeText::parse(&times(Some(AT + 10), Some(AT)), AT), Err(NoticeRefused::EndBeforeStart));
        assert_eq!(NoticeText::parse(&times(None, Some(AT)), AT), Err(NoticeRefused::EndPassed));
        assert_eq!(NoticeText::parse(&times(None, Some(AT - 1)), AT), Err(NoticeRefused::EndPassed));
        let unset = NoticeText::parse(&times(None, None), AT).expect("no times");
        assert_eq!((unset.starts_at, unset.ends_at), (None, None));
    }

    #[test]
    fn a_notice_shows_from_its_start_and_goes_at_its_end() {
        assert!(notice_shows(None, None, AT));
        assert!(notice_shows(Some(AT), None, AT), "shows from its start");
        assert!(!notice_shows(Some(AT + 1), None, AT), "not before its start");
        assert!(notice_shows(None, Some(AT + 1), AT));
        assert!(!notice_shows(None, Some(AT), AT), "gone at its end");
        assert!(notice_shows(Some(AT - 10), Some(AT + 10), AT));
    }
}
