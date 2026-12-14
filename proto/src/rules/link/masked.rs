//! A link written as `[shown](target)`, drawn as its shown text: where a body holds one, as an inline parser
//! reads it, and where its text holds a link to another place, so it is read as it is written.

use super::{LinkTarget, Scheme, find_links, link_from, scheme_start};
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;

/// The most bytes a masked link's shown text may hold: its `]` at most 2,048 bytes after its `[`.
pub const MAX_MASKED_SHOWN_BYTES: usize = 2_047;

/// The most bytes a masked link's target may hold.
pub const MAX_MASKED_TARGET_BYTES: usize = 2_048;

/// A link of a body written `[shown](target)` or `[shown](<target>)`, its target a link [`find_links`] finds, drawn
/// as its shown text: byte ranges of the body, the shown text between the brackets, the target and the whole form,
/// brackets and parentheses in. Made only by [`masked_links`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Masked {
    shown: Range<usize>,
    target: Range<usize>,
    whole: Range<usize>,
}

impl Masked {
    /// The text drawn in the link's place, as written: never empty, never holding a link to another place.
    pub fn shown(&self) -> Range<usize> {
        self.shown.clone()
    }

    /// The link it goes to, as [`find_links`] finds it.
    pub fn target(&self) -> Range<usize> {
        self.target.clone()
    }

    /// The whole form, from its `[` to its last `)`.
    pub fn whole(&self) -> Range<usize> {
        self.whole.clone()
    }
}

/// The masked links of `body`, in order and apart. A form is read only where an inline parser reads one: an unescaped `[` and
/// its own `]`, nested brackets in, at most [`MAX_MASKED_SHOWN_BYTES`] between them, then `(`, the target and `)`, the
/// target in `<` `>` or its parentheses balanced; no title, and no link written inside the shown text. A form is
/// still its text where its shown text is blank or an email address, its target is past [`MAX_MASKED_TARGET_BYTES`],
/// names credentials or holds a `"`, or its shown text holds a link to another place: its target stays a plain
/// link, and a message holding one is never refused for it.
pub fn masked_links(body: &str) -> Vec<Masked> {
    let links = find_links(body);
    Scan::of(body)
        .forms()
        .into_iter()
        .filter(|form| {
            links.binary_search_by(|link| (link.start, link.end).cmp(&(form.target.start, form.target.end))).is_ok()
        })
        .filter(|form| holds(body, form))
        .collect()
}

/// Whether a form whose target is a link is drawn as its shown text.
fn holds(body: &str, form: &Masked) -> bool {
    let (Some(shown), Some(written)) = (body.get(form.shown.clone()), body.get(form.target.clone())) else {
        return false;
    };
    let Some(target) = LinkTarget::parse(written) else { return false };
    written.len() <= MAX_MASKED_TARGET_BYTES
        && !written.contains('"')
        && !target.has_userinfo()
        && shows_something(shown)
        && !email_like(shown.trim())
        && !holds_another_link(shown, written)
}

/// Whether `shown`, as a reader sees it, holds an `http://` or `https://` link that does not go where `target` goes,
/// wherever it stands in the text: a scheme with nothing after it is no link, and one followed by what is not a link
/// counts as another. Both are read without markup marks or invisible characters and in their compatibility form, so
/// neither bold, an escape, a zero-width character nor a full-width letter or dot hides a link.
fn holds_another_link(shown: &str, target: &str) -> bool {
    let (shown, target) = (seen(shown), seen(target));
    let Some(target) = LinkTarget::parse(&target) else { return true };
    let mut at = 0;
    while let Some(colon) = shown.get(at..).and_then(|rest| rest.find("://")).map(|offset| at + offset) {
        let Some(start) = scheme_start(&shown, colon) else {
            at = colon + 3;
            continue;
        };
        at = match link_from(&shown, start, colon) {
            Some(link)
                if shown.get(link.clone()).and_then(LinkTarget::parse).is_some_and(|it| same_place(&it, &target)) =>
            {
                link.end
            }
            None if shown.get(colon + 3..).and_then(|rest| rest.chars().next()).is_none_or(char::is_whitespace) => {
                colon + 3
            }
            _ => return true,
        };
    }
    false
}

/// `text` as a reader sees it: in its compatibility form, without markup marks or invisible characters, an
/// ideographic or full-width dot a `.`.
fn seen(text: &str) -> String {
    text.nfkc()
        .filter(|character| !matches!(character, '*' | '_' | '~' | '|' | '`' | '\\') && !invisible(*character))
        .map(|character| if matches!(character, '\u{3002}' | '\u{ff0e}' | '\u{ff61}') { '.' } else { character })
        .collect()
}

/// Whether two links go to one place, as links compare: scheme, host in any case, port, path (none is `/`),
/// query and fragment.
fn same_place(written: &LinkTarget<'_>, target: &LinkTarget<'_>) -> bool {
    written.host().eq_ignore_ascii_case(target.host()) && place(written) == place(target)
}

/// What [`same_place`] compares of a link but its host.
fn place<'a>(link: &LinkTarget<'a>) -> (Scheme, Option<u16>, bool, &'a str, &'a str) {
    let rest = link.rest();
    let (path, after) = rest.split_at(rest.find(['?', '#']).unwrap_or(rest.len()));
    (link.scheme(), link.port(), link.has_userinfo(), if path.is_empty() { "/" } else { path }, after)
}

/// Whether `text` reads as an email address: one `@`, neither first nor last, a `.` after it, no white space.
fn email_like(text: &str) -> bool {
    match text.split_once('@') {
        Some((user, domain)) => {
            !user.is_empty()
                && !domain.is_empty()
                && !domain.contains('@')
                && domain.contains('.')
                && !text.contains([' ', '\t', '\r', '\n'])
        }
        None => false,
    }
}

/// Whether `text` holds a character a reader sees.
fn shows_something(text: &str) -> bool {
    text.chars().any(|character| !character.is_whitespace() && !invisible(character))
}

/// Whether a character draws nothing: a soft hyphen, a joiner, a direction mark, a filler, a blank braille cell or a
/// variation selector.
fn invisible(character: char) -> bool {
    matches!(
        character,
        '\0' | '\u{00ad}'
            | '\u{034f}'
            | '\u{061c}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
            | '\u{180e}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

/// A body's brackets, parentheses and `>`s, each read once, so every form is found in one pass whatever the body
/// holds. Every position is of an ASCII byte, so a range between two is whole characters.
struct Scan<'a> {
    bytes: &'a [u8],
    /// Each unescaped `[` and the `]` that closes it, nested ones counted, by the `[`.
    brackets: Vec<(usize, usize)>,
    /// Each `(` and the `)` that closes it, by the `(`.
    parens: Vec<(usize, usize)>,
    /// Each `>`.
    angles: Vec<usize>,
    /// Each `]` followed by `(` with a `[` since the `]` before it, and the last such `[`: link syntax.
    syntax: Vec<(usize, usize)>,
}

impl<'a> Scan<'a> {
    fn of(body: &'a str) -> Self {
        let bytes = body.as_bytes();
        let (mut brackets, mut parens, mut angles, mut syntax) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let (mut open_brackets, mut open_parens) = (Vec::new(), Vec::new());
        let mut at = 0;
        while let Some(&byte) = bytes.get(at) {
            match byte {
                b'\\' => at += 1,
                b'[' => open_brackets.push(at),
                b']' => brackets.extend(open_brackets.pop().map(|open| (open, at))),
                _ => {}
            }
            at += 1;
        }
        let (mut last_open, mut last_close) = (None, None);
        for (at, &byte) in bytes.iter().enumerate() {
            match byte {
                b'(' => open_parens.push(at),
                b')' => parens.extend(open_parens.pop().map(|open| (open, at))),
                b'>' => angles.push(at),
                b'[' => last_open = Some(at),
                b']' => {
                    if let Some(open) = last_open.filter(|open| last_close.is_none_or(|close| *open > close))
                        && bytes.get(at + 1) == Some(&b'(')
                    {
                        syntax.push((at, open));
                    }
                    last_close = Some(at);
                }
                _ => {}
            }
        }
        brackets.sort_unstable();
        parens.sort_unstable();
        Scan { bytes, brackets, parens, angles, syntax }
    }

    /// Every `[shown](target)` form, in order, as an inline parser takes them: a form, or a bracket's text read
    /// as text, is passed over whole.
    fn forms(&self) -> Vec<Masked> {
        let mut forms = Vec::new();
        let mut at = 0;
        while let Some(&byte) = self.bytes.get(at) {
            at = match byte {
                b'\\' => at + 2,
                b'[' => match self.closing(&self.brackets, at).filter(|close| close - at <= MAX_MASKED_SHOWN_BYTES + 1)
                {
                    Some(close) if self.has_link_syntax(at + 1, close) => {
                        self.target(close).map_or(close + 1, |(_, end)| end)
                    }
                    Some(close) if self.bytes.get(close + 1) == Some(&b'(') => match self.target(close) {
                        Some((target, end)) => {
                            forms.push(Masked { shown: at + 1..close, target, whole: at..end });
                            end
                        }
                        None => close + 1,
                    },
                    _ => at + 1,
                },
                _ => at + 1,
            };
        }
        forms
    }

    /// The target after the `](` whose `]` is at `close`, and where the form ends; none where no `(` follows it.
    fn target(&self, close: usize) -> Option<(Range<usize>, usize)> {
        let start = close + 2;
        if self.bytes.get(close + 1) != Some(&b'(') {
            return None;
        }
        match self.bytes.get(start)? {
            b'<' => {
                let angle = *self.angles.get(self.angles.partition_point(|angle| *angle <= start))?;
                (self.bytes.get(angle + 1) == Some(&b')')).then_some((start + 1..angle, angle + 2))
            }
            _ => self.closing(&self.parens, close + 1).map(|paren| (start..paren, paren + 1)),
        }
    }

    /// The closer of the opener at `open`, if it has one.
    fn closing(&self, pairs: &[(usize, usize)], open: usize) -> Option<usize> {
        pairs
            .binary_search_by_key(&open, |(opener, _)| *opener)
            .ok()
            .and_then(|at| pairs.get(at))
            .map(|(_, close)| *close)
    }

    /// Whether `start..end` holds link syntax, a `[` and later its `](`, which a masked link's text refuses.
    fn has_link_syntax(&self, start: usize, end: usize) -> bool {
        let before = self.syntax.partition_point(|(close, _)| close + 1 < end);
        before.checked_sub(1).and_then(|last| self.syntax.get(last)).is_some_and(|(_, open)| *open >= start)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each masked link of `body` as its shown text and its target.
    fn masked(body: &str) -> Vec<(&str, &str)> {
        masked_links(body)
            .iter()
            .map(|link| (body.get(link.shown()).expect("shown"), body.get(link.target()).expect("target")))
            .collect()
    }

    fn none(body: &str) {
        assert_eq!(masked(body), [] as [(&str, &str); 0], "{body:?}");
    }

    #[test]
    fn a_masked_link_is_its_shown_text_its_target_and_the_whole_form() {
        let body = "see [the docs](https://example.invalid/docs) now";
        let [link] = masked_links(body).try_into().expect("one");
        assert_eq!(
            (body.get(link.shown()), body.get(link.target()), body.get(link.whole())),
            (Some("the docs"), Some("https://example.invalid/docs"), Some("[the docs](https://example.invalid/docs)"))
        );
        assert_eq!(masked("[café ☕](https://example.invalid)"), [("café ☕", "https://example.invalid")]);
        assert_eq!(
            masked("[a](https://a.invalid)[b](https://b.invalid), [c](http://c.invalid)"),
            [("a", "https://a.invalid"), ("b", "https://b.invalid"), ("c", "http://c.invalid")]
        );
    }

    #[test]
    fn a_target_in_angle_brackets_is_its_text_without_them() {
        let body = "[a](<https://example.invalid/x>)";
        let [link] = masked_links(body).try_into().expect("one");
        assert_eq!((body.get(link.target()), link.whole()), (Some("https://example.invalid/x"), 0..body.len()));
        none("[a](<https://example.invalid/x>b)");
        none("[a](<https://example.invalid/x)");
    }

    #[test]
    fn a_target_s_parentheses_are_balanced_and_a_title_is_not_read() {
        assert_eq!(masked("[A](https://example.invalid/wiki/A_(b))."), [("A", "https://example.invalid/wiki/A_(b)")]);
        none("[a](https://example.invalid \"title\")");
        none("[a](https://example.invalid");
        none("[a] (https://example.invalid)");
        none("[a]");
    }

    #[test]
    fn shown_text_nests_brackets_and_keeps_its_escapes() {
        assert_eq!(masked("[a [b] c](https://example.invalid)"), [("a [b] c", "https://example.invalid")]);
        assert_eq!(masked(r"[a \] b](https://example.invalid)"), [(r"a \] b", "https://example.invalid")]);
        assert_eq!(masked("[a][b](https://example.invalid)"), [("b", "https://example.invalid")]);
        assert_eq!(masked("[a [b](https://example.invalid)"), [("b", "https://example.invalid")]);
    }

    #[test]
    fn an_escaped_opener_is_text() {
        none(r"\[a](https://example.invalid)");
        assert_eq!(masked(r"\\[a](https://example.invalid)"), [("a", "https://example.invalid")]);
    }

    #[test]
    fn a_link_written_inside_shown_text_makes_the_whole_form_text() {
        none("[a [b](https://b.invalid) c](https://a.invalid)");
        none("[a [b](https://b.invalid) c]");
    }

    #[test]
    fn blank_shown_text_is_not_masked() {
        for blank in [
            "[](https://example.invalid)",
            "[ ](https://example.invalid)",
            "[\u{200b}\u{feff}](https://example.invalid)",
        ] {
            none(blank);
        }
    }

    #[test]
    fn shown_text_and_target_are_bounded() {
        let longest = "a".repeat(MAX_MASKED_SHOWN_BYTES);
        assert_eq!(masked(&format!("[{longest}](https://example.invalid)")).len(), 1);
        none(&format!("[{longest}a](https://example.invalid)"));
        let head = "https://example.invalid/";
        let target = format!("{head}{}", "a".repeat(MAX_MASKED_TARGET_BYTES - head.len()));
        assert_eq!(masked(&format!("[a]({target})")).len(), 1);
        none(&format!("[a]({target}a)"));
    }

    #[test]
    fn a_target_that_is_not_a_link_we_open_is_not_masked() {
        none("[a](javascript:alert(1))");
        none("[a](ftp://example.invalid)");
        none("[a](/relative)");
        none("[a](https://ada@example.invalid)");
        none("[a](https://example.invalid/\"b)");
    }

    #[test]
    fn shown_text_that_is_an_email_address_is_not_masked() {
        none("[ada@example.invalid](https://example.invalid)");
    }

    #[test]
    fn shown_text_holding_a_link_to_another_place_is_not_masked_and_its_target_stays_a_link() {
        for spoof in [
            "[https://a.example.invalid](https://b.example.invalid)",
            "[see https://a.example.invalid now](https://b.example.invalid)",
            "[https://example.invalid/a](https://example.invalid/b)",
            "[https://example.invalid/a](https://example.invalid/a?b)",
            "[http://example.invalid](https://example.invalid)",
            "[https://b.example.invalid or https://a.example.invalid](https://b.example.invalid)",
            "[https://example.invalid@a.example.invalid](https://example.invalid)",
            "[https://a.example.invalid/x](https://b.example.invalid/x)",
            "[https://ex%61mple.invalid](https://example.invalid)",
            "[**https**://a.example.invalid](https://b.example.invalid)",
            "[https://**a**.example.invalid](https://b.example.invalid)",
            "[ht\u{200b}tps://a.example.invalid](https://b.example.invalid)",
            "[https://a\u{ff0e}example\u{3002}invalid](https://b.example.invalid)",
            "[\u{ff48}\u{ff54}\u{ff54}\u{ff50}\u{ff53}\u{ff1a}\u{ff0f}\u{ff0f}a.example.invalid](https://b.example.invalid)",
            "[https://\u{ff41}.example.invalid](https://b.example.invalid)",
            r"[https\://a.example.invalid](https://b.example.invalid)",
            "[xhttps://a.example.invalid](https://b.example.invalid)",
            "[HTTPS://A.EXAMPLE.INVALID](https://b.example.invalid)",
            "[https://...](https://b.example.invalid)",
        ] {
            none(spoof);
            assert!(!find_links(spoof).is_empty(), "{spoof:?}");
        }
    }

    #[test]
    fn shown_text_holding_the_target_s_own_link_is_masked() {
        for (shown, target) in [
            ("https://Example.invalid", "https://example.invalid/"),
            ("https://example.invalid/docs", "https://example.invalid/docs"),
            ("https://example.invalid/wiki/A_(b)", "https://example.invalid/wiki/A_(b)"),
            ("read https://example.invalid/a?b#c here", "https://example.invalid/a?b#c"),
            ("**https://example.invalid**", "https://example.invalid"),
            ("the https:// scheme", "https://example.invalid"),
        ] {
            let body = format!("[{shown}]({target})");
            assert_eq!(masked(&body), [(shown, target)], "{body:?}");
        }
    }

    #[test]
    fn shown_text_naming_a_host_address_or_file_without_a_scheme_is_masked() {
        for name in [
            "[Node.js](https://nodejs.example.invalid)",
            "[README.md](https://example.invalid/readme)",
            "[example.invalid](https://b.example.invalid)",
            "[sign in at a.example.invalid/login](https://b.example.invalid/login)",
            "[192.0.2.1](https://b.example.invalid)",
            "[[2001:db8::1]](https://b.example.invalid)",
            "[version 1.2.3, e.g. this](https://example.invalid)",
        ] {
            assert_eq!(masked(name).len(), 1, "{name:?}");
        }
    }
}
