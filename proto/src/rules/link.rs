//! A link as both ends read it: the one parse every consumer of a link's text shares, so the server that accepts a
//! span, a client that draws it and the page it may fetch cannot disagree about where it goes.

use std::ops::Range;

mod masked;

pub use masked::{MAX_MASKED_SHOWN_BYTES, MAX_MASKED_TARGET_BYTES, Masked, masked_links};

/// The schemes a link may have, as spelled in lower case.
const SCHEMES: [(&str, Scheme); 2] = [("https://", Scheme::Https), ("http://", Scheme::Http)];

/// What a link's scheme says it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scheme {
    /// `https://`, a page over TLS.
    Https,
    /// `http://`, a page in the clear.
    Http,
}

/// A link's text read into its parts, borrowing it: a scheme of [`Scheme`] in either case, a host that is not empty
/// (a name, an address, or a bracketed IPv6 address), an optional port, and the rest. Made only by [`LinkTarget::parse`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LinkTarget<'a> {
    scheme: Scheme,
    userinfo: bool,
    host: &'a str,
    port: Option<u16>,
    rest: &'a str,
}

impl<'a> LinkTarget<'a> {
    /// The parts of `text`, or none when it is not a link: another scheme, an empty host, a port that is not a number
    /// of a `u16`, or white space or a control character anywhere.
    pub fn parse(text: &'a str) -> Option<Self> {
        if text.chars().any(|character| character.is_whitespace() || character.is_control()) {
            return None;
        }
        let (scheme, after) = SCHEMES.iter().find_map(|(word, scheme)| {
            text.get(..word.len())
                .filter(|head| head.eq_ignore_ascii_case(word))
                .and_then(|_| text.get(word.len()..))
                .map(|after| (*scheme, after))
        })?;
        let end = after.find(['/', '?', '#']).unwrap_or(after.len());
        let (authority, rest) = after.split_at(end);
        let (userinfo, hostport) = match authority.rsplit_once('@') {
            Some((_, hostport)) => (true, hostport),
            None => (false, authority),
        };
        let (host, port) = match hostport.strip_prefix('[') {
            Some(inside) => {
                let (address, tail) = inside.split_once(']')?;
                let port = if tail.is_empty() { None } else { Some(tail.strip_prefix(':')?.parse().ok()?) };
                (hostport.get(..address.len() + 2).filter(|_| !address.is_empty())?, port)
            }
            None => match hostport.split_once(':') {
                Some((host, port)) => (host, Some(port.parse().ok()?)),
                None => (hostport, None),
            },
        };
        (!host.is_empty()).then_some(Self { scheme, userinfo, host, port, rest })
    }

    /// Its scheme.
    pub fn scheme(&self) -> Scheme {
        self.scheme
    }

    /// Whether it is a page over TLS.
    pub fn is_https(&self) -> bool {
        self.scheme == Scheme::Https
    }

    /// Whether the text names credentials before the host (a user and an `@`), which can make a link read as one place and
    /// go to another.
    pub fn has_userinfo(&self) -> bool {
        self.userinfo
    }

    /// The host as written, an IPv6 address in its brackets, never empty.
    pub fn host(&self) -> &'a str {
        self.host
    }

    /// The port, when one is written.
    pub fn port(&self) -> Option<u16> {
        self.port
    }

    /// What follows the host and port: a path, a query or a fragment, or nothing.
    pub fn rest(&self) -> &'a str {
        self.rest
    }
}

/// The byte ranges of the plain links in `text`, in order and apart, as found at send: `http://` or
/// `https://` at a word's start, running to white space or a `)` or `](` it did not open, without the punctuation
/// that ends a sentence or a bracket the link did not open. Each is one [`LinkTarget::parse`] takes.
pub fn find_links(text: &str) -> Vec<Range<usize>> {
    links_counting(text).0
}

/// [`find_links`], and the characters it examined: a few times the text's at most, whatever it holds.
fn links_counting(text: &str) -> (Vec<Range<usize>>, usize) {
    let mut found = Vec::new();
    let mut examined = 0;
    let mut at = 0;
    while let Some(rest) = text.get(at..) {
        let Some(offset) = rest.find("://") else { break };
        let colon = at + offset;
        examined += offset + 3;
        match link_around(text, colon, &mut examined) {
            Some(link) => {
                at = link.end;
                found.push(link);
            }
            None => at = colon + 3,
        }
    }
    (found, examined)
}

/// The link whose `://` is at `colon`, if a scheme we open starts a word just before it.
fn link_around(text: &str, colon: usize, examined: &mut usize) -> Option<Range<usize>> {
    let start = scheme_start(text, colon)?;
    let before = text.get(..start).and_then(|head| head.chars().next_back());
    if before.is_some_and(char::is_alphanumeric) {
        return None;
    }
    link_counting(text, start, colon, examined)
}

/// Where the scheme we open whose `://` is at `colon` starts, in either case, wherever it stands.
fn scheme_start(text: &str, colon: usize) -> Option<usize> {
    SCHEMES.iter().find_map(|(scheme, _)| {
        let start = colon.checked_sub(scheme.len() - 3)?;
        text.get(start..colon + 3)?.eq_ignore_ascii_case(scheme).then_some(start)
    })
}

/// Whether `host`, a link's text from after `://` to its first `/`, `?` or `#`, is a name or address and, with the
/// scheme before it, one [`LinkTarget::parse`] takes.
fn is_host_of_link(text: &str, start: usize, colon: usize, host: &str) -> bool {
    host.chars().any(char::is_alphanumeric)
        && host.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | ':' | '[' | ']'))
        && text.get(start..colon + 3 + host.len()).is_some_and(|link| LinkTarget::parse(link).is_some())
}

/// A character that always ends a link's run: white space, a control character or a `<`.
fn ends_run(c: char) -> bool {
    c == '<' || c.is_whitespace() || c.is_control()
}

/// A character that ends a sentence, so a link's run gives it back when it comes last.
fn ends_sentence(c: char) -> bool {
    matches!(c, '.' | ',' | ':' | ';' | '"' | '\'' | '!' | '?' | '*' | '~' | '|' | '>')
}

/// [`link_counting`] without the count.
fn link_from(text: &str, start: usize, colon: usize) -> Option<Range<usize>> {
    link_counting(text, start, colon, &mut 0)
}

/// Whether `c`, at `at` in `tail` with `parens` and `brackets` open before it, is a `)` or a `](` nothing opened.
fn unopened_close(tail: &str, at: usize, c: char, parens: usize, brackets: usize) -> bool {
    match c {
        ')' => parens == 0,
        ']' => brackets == 0 && tail.get(at + 1..).is_some_and(|after| after.starts_with('(')),
        _ => false,
    }
}

/// The link whose scheme starts at `start` and whose `://` is at `colon`: to white space, a control character, a `<`,
/// or a `)` or `](` it did not open, less the punctuation that ends a sentence; none where that is not a link. The
/// look ends at the first `/` or `#` after a host that is not a link's, and at a `?` after one unless only
/// punctuation follows, so a run of failing schemes costs each its own host and not the run's end.
fn link_counting(text: &str, start: usize, colon: usize, examined: &mut usize) -> Option<Range<usize>> {
    let before = text.get(..start).and_then(|head| head.chars().next_back());
    let tail = text.get(colon + 3..)?;
    let (mut parens, mut brackets) = (0usize, 0usize);
    let (mut host_seen, mut after_refused_query, mut refused) = (false, false, false);
    let run = tail
        .char_indices()
        .find(|(at, c)| {
            *examined += 1;
            if after_refused_query {
                if ends_run(*c) || unopened_close(tail, *at, *c, parens, brackets) {
                    return true;
                }
                refused = !(ends_sentence(*c) || matches!(c, ']' | '_'));
                return refused;
            }
            if !host_seen && matches!(c, '/' | '?' | '#') {
                host_seen = true;
                if !tail.get(..*at).is_some_and(|host| is_host_of_link(text, start, colon, host)) {
                    after_refused_query = *c == '?';
                    refused = !after_refused_query;
                    return refused;
                }
            }
            match c {
                '(' => {
                    parens += 1;
                    false
                }
                ')' if parens > 0 => {
                    parens -= 1;
                    false
                }
                '[' => {
                    brackets += 1;
                    false
                }
                ']' if brackets > 0 => {
                    brackets -= 1;
                    false
                }
                _ => ends_run(*c) || unopened_close(tail, *at, *c, parens, brackets),
            }
        })
        .map_or(tail.len(), |(at, _)| at);
    if refused {
        return None;
    }
    let mut link = tail.get(..run)?;
    let (opened, mut closed) = (link.matches('[').count(), link.matches(']').count());
    *examined += link.len();
    while let Some(last) = link.chars().next_back() {
        let unopened = match last {
            ']' => closed > opened,
            '_' => before == Some('_'),
            c => ends_sentence(c),
        };
        if !unopened {
            break;
        }
        closed -= usize::from(last == ']');
        link = link.get(..link.len() - last.len_utf8())?;
    }
    let host_ends = link.find(['/', '?', '#']).unwrap_or(link.len());
    // The parse the server accepts a span by, so a link found here is always one it takes.
    link.get(..host_ends)
        .is_some_and(|host| is_host_of_link(text, start, colon, host))
        .then_some(start..colon + 3 + link.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn links(text: &str) -> Vec<&str> {
        find_links(text).into_iter().map(|range| text.get(range).expect("a range of the text")).collect()
    }

    #[test]
    fn find_links_matches_the_client_s() {
        assert_eq!(links("see https://example.invalid/a?b=c#d, then"), ["https://example.invalid/a?b=c#d"]);
        assert_eq!(links("(http://example.invalid/wiki/A_(b)) and."), ["http://example.invalid/wiki/A_(b)"]);
        assert_eq!(links("**https://example.invalid**"), ["https://example.invalid"]);
        assert_eq!(
            links("a HTTPS://example.invalid b http://x.invalid"),
            ["HTTPS://example.invalid", "http://x.invalid"]
        );
    }

    #[test]
    fn a_closing_parenthesis_the_link_did_not_open_ends_it() {
        assert_eq!(links("[a](https://a.invalid)[b](https://b.invalid)"), ["https://a.invalid", "https://b.invalid"]);
        assert_eq!(links("(https://example.invalid)b"), ["https://example.invalid"]);
        assert_eq!(links("https://example.invalid/a_(b)c)d"), ["https://example.invalid/a_(b)c"]);
    }

    #[test]
    fn a_bracket_and_parenthesis_the_link_did_not_open_end_it() {
        assert_eq!(links("[https://a.invalid/x](https://b.invalid/y)"), ["https://a.invalid/x", "https://b.invalid/y"]);
        assert_eq!(links("https://a.invalid/[x](y)"), ["https://a.invalid/[x](y)"]);
        assert_eq!(links("https://a.invalid/x]y"), ["https://a.invalid/x]y"]);
        assert_eq!(links("https://a.invalid/x]]"), ["https://a.invalid/x"]);
    }

    fn hostile_bodies() -> Vec<String> {
        let fill = |unit: &str| unit.repeat(16_000 / unit.len());
        vec![
            fill("https://"),
            fill("https://a_b/"),
            fill("https://a/\u{1}"),
            fill("https://a:99999/"),
            fill("https://[https://"),
            fill("https://a,?"),
            fill("https://a.invalid,/"),
            fill("https://a(https://"),
            fill("https://a/x)https://"),
            fill("https://a/](https://"),
            fill("(https://a/x)"),
        ]
    }

    #[test]
    fn a_hostile_body_is_looked_at_in_one_pass() {
        for body in hostile_bodies() {
            let (_, examined) = links_counting(&body);
            assert!(examined <= 4 * body.len(), "{examined} characters examined of {}", body.len());
        }
    }

    #[test]
    fn a_control_character_ends_a_link_and_a_host_that_is_not_one_finds_none() {
        assert_eq!(links("https://a.invalid/x\u{1}y"), ["https://a.invalid/x"]);
        assert_eq!(links("https://a.invalid,/x https://b.invalid,?"), ["https://b.invalid"]);
        assert!(links("https://a_b/x https://a:99999/x https://[a]b/").is_empty());
        assert_eq!(links("https://https://a.invalid/x"), ["https://a.invalid/x"]);
    }

    #[test]
    fn only_our_schemes_at_a_word_start_with_a_host_are_links() {
        assert!(links("ftp://example.invalid file:///etc/passwd").is_empty());
        assert!(links("xhttps://example.invalid").is_empty());
        assert!(links("https:// nothing").is_empty());
        assert!(links("https://...").is_empty());
        assert!(links("javascript://example.invalid").is_empty());
    }

    #[test]
    fn a_link_reads_into_scheme_host_port_and_rest() {
        let link = LinkTarget::parse("HTTPS://Example.invalid:8443/a/b?c=d#e").expect("a link");
        assert_eq!(
            (link.scheme(), link.host(), link.port(), link.rest()),
            (Scheme::Https, "Example.invalid", Some(8443), "/a/b?c=d#e")
        );
        assert!(link.is_https() && !link.has_userinfo());
        let bare = LinkTarget::parse("http://example.invalid").expect("a link");
        assert_eq!((bare.scheme(), bare.host(), bare.port(), bare.rest()), (Scheme::Http, "example.invalid", None, ""));
        let query = LinkTarget::parse("https://example.invalid?x=1").expect("a link");
        assert_eq!((query.host(), query.rest()), ("example.invalid", "?x=1"));
        let v6 = LinkTarget::parse("https://[2001:db8::1]:444/x").expect("a link");
        assert_eq!((v6.host(), v6.port(), v6.rest()), ("[2001:db8::1]", Some(444), "/x"));
        assert_eq!(LinkTarget::parse("https://[::1]/").map(|link| (link.host(), link.port())), Some(("[::1]", None)));
    }

    #[test]
    fn credentials_before_the_host_are_named_and_the_host_is_the_one_after_them() {
        let link = LinkTarget::parse("https://example.invalid@evil.invalid/x").expect("a link");
        assert!(link.has_userinfo());
        assert_eq!(link.host(), "evil.invalid");
    }

    #[test]
    fn what_is_not_a_link_is_none() {
        for bad in [
            "click here",
            "ftp://example.invalid",
            "https://",
            "https:///path",
            "javascript:alert(1)",
            "https://a b",
            "https://example.invalid/\u{7}",
            "https://example.invalid:99999/",
            "https://example.invalid:/",
            "https://example.invalid:x/",
            "https://[::1",
            "https://[]/",
            "https://[::1]x/",
            "https://@/",
            "",
            "https:/example.invalid",
        ] {
            assert_eq!(LinkTarget::parse(bad), None, "{bad:?}");
        }
    }
}
