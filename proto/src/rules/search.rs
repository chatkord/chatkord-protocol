//! What a person asks a search for, as both ends read it: what they typed, bounded, shaped as a name is and split into
//! the words a message must hold (no word of it is syntax to anything), and the filters that narrow what is found.

use super::{TextRefused, text_shape};
use crate::chatkord_v1::{Has, Search, SearchAmong};
use std::collections::BTreeSet;

/// The most Unicode scalar values a search's query holds; a longer one is refused, never cut.
pub const MAX_SEARCH_CHARS: usize = 100;

/// Why a search's query was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QueryRefused {
    /// Over [`MAX_SEARCH_CHARS`].
    TooLong,
    /// A control or direction character.
    ControlCharacter,
    /// No word in it: empty, white space, or only marks no message is found by.
    NoWord,
}

/// A query proved in shape: at most [`MAX_SEARCH_CHARS`] scalar values, no control or direction character, and at
/// least one word, a run between white space that holds a letter or a digit. Made only by [`SearchQuery::parse`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchQuery(Vec<String>);

impl SearchQuery {
    /// The query `typed` makes, refused when it is out of shape or holds no word.
    pub fn parse(typed: &str) -> Result<Self, QueryRefused> {
        let text = text_shape(typed, MAX_SEARCH_CHARS).map_err(|refused| match refused {
            TextRefused::Empty => QueryRefused::NoWord,
            TextRefused::ControlCharacter => QueryRefused::ControlCharacter,
            TextRefused::TooLong => QueryRefused::TooLong,
        })?;
        let words: Vec<String> = text
            .split_whitespace()
            .filter(|word| word.chars().any(char::is_alphanumeric))
            .map(str::to_string)
            .collect();
        if words.is_empty() {
            return Err(QueryRefused::NoWord);
        }
        Ok(Self(words))
    }

    /// Its words in the order typed, at least one; the last is the one still being typed.
    pub fn words(&self) -> &[String] {
        &self.0
    }
}

/// The most members a search names as its authors (`Search.author_ids`), the schema's `most` for that list.
pub const MAX_SEARCH_AUTHORS: usize = 100;

/// How many kinds of [`Holding`] there are, the most `Search.has` lists.
const HOLDINGS: usize = 3;

/// What a message found must hold (`Search.has`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Holding {
    /// An attachment that is a picture.
    Picture,
    /// An attachment of any kind, a picture included.
    File,
    /// A link in its body.
    Link,
}

/// When the messages found were sent, in seconds since the epoch: at or after `after`, before `before`. Made only by
/// [`SearchAsk::parse`], so `after` is before `before` when both are given.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Period {
    after: Option<i64>,
    before: Option<i64>,
}

impl Period {
    /// The first second a message found may be sent at; none for no bound.
    pub fn after(&self) -> Option<i64> {
        self.after
    }

    /// The second every message found was sent before; none for no bound.
    pub fn before(&self) -> Option<i64> {
        self.before
    }

    /// Whether it bounds nothing.
    pub fn is_open(&self) -> bool {
        self.after.is_none() && self.before.is_none()
    }
}

/// Which kind of timeline a search looks in, when it is not everywhere the asker reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Among {
    /// Channels and the threads started in them.
    Channels,
    /// Conversations, direct and group.
    Conversations,
}

/// Why a search was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchRefused {
    /// The query is out of shape, or holds no word while no filter is given.
    Query(QueryRefused),
    /// More than [`MAX_SEARCH_AUTHORS`] authors, or more `has` than there are kinds of [`Holding`].
    TooMany,
    /// A `has` this end does not know, or none.
    UnknownHas,
    /// `sent_after` is not before `sent_before`.
    InvertedPeriod,
    /// An `among` this end does not know, or one given with a `timeline_id`.
    BadAmong,
}

/// A search proved in shape, but for its authors, whose ids only the server reads: its words, if any, and its filters,
/// at least one of the two. Made only by [`SearchAsk::parse`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SearchAsk {
    query: Option<SearchQuery>,
    has: BTreeSet<Holding>,
    period: Period,
    pinned: Option<bool>,
    among: Option<Among>,
}

impl SearchAsk {
    /// The search `asked` makes. A query with no word is no query when a filter is given, its authors one; a `has`
    /// named twice is the same as once.
    pub fn parse(asked: &Search) -> Result<Self, SearchRefused> {
        if asked.author_ids.len() > MAX_SEARCH_AUTHORS || asked.has.len() > HOLDINGS {
            return Err(SearchRefused::TooMany);
        }
        let has = asked
            .has
            .iter()
            .map(|&number| match Has::try_from(number) {
                Ok(Has::Picture) => Ok(Holding::Picture),
                Ok(Has::File) => Ok(Holding::File),
                Ok(Has::Link) => Ok(Holding::Link),
                Ok(Has::Unspecified) | Err(_) => Err(SearchRefused::UnknownHas),
            })
            .collect::<Result<BTreeSet<_>, _>>()?;
        let period = Period { after: asked.sent_after, before: asked.sent_before };
        if let (Some(after), Some(before)) = (period.after, period.before)
            && after >= before
        {
            return Err(SearchRefused::InvertedPeriod);
        }
        let among = match asked.among.map(SearchAmong::try_from) {
            None => None,
            Some(Ok(SearchAmong::AmongChannels)) if asked.timeline_id.is_none() => Some(Among::Channels),
            Some(Ok(SearchAmong::AmongConversations)) if asked.timeline_id.is_none() => Some(Among::Conversations),
            Some(_) => return Err(SearchRefused::BadAmong),
        };
        let filtered = !asked.author_ids.is_empty() || !has.is_empty() || !period.is_open() || asked.pinned.is_some();
        let query = match SearchQuery::parse(&asked.query) {
            Ok(query) => Some(query),
            Err(QueryRefused::NoWord) if filtered => None,
            Err(refused) => return Err(SearchRefused::Query(refused)),
        };
        Ok(Self { query, has, period, pinned: asked.pinned, among })
    }

    /// The words a message found holds; none when only the filters choose.
    pub fn query(&self) -> Option<&SearchQuery> {
        self.query.as_ref()
    }

    /// What a message found holds, each of them.
    pub fn has(&self) -> &BTreeSet<Holding> {
        &self.has
    }

    /// When a message found was sent.
    pub fn period(&self) -> Period {
        self.period
    }

    /// Only pinned messages when true, only unpinned when false; none for either.
    pub fn pinned(&self) -> Option<bool> {
        self.pinned
    }

    /// The kind of timeline to look in; none for everywhere the asker reads.
    pub fn among(&self) -> Option<Among> {
        self.among
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(query: &str) -> Search {
        Search { query: query.into(), ..Search::default() }
    }

    #[test]
    fn a_filter_lets_the_words_be_left_out_and_a_search_with_neither_is_refused() {
        assert_eq!(SearchAsk::parse(&asked("")), Err(SearchRefused::Query(QueryRefused::NoWord)));
        assert_eq!(SearchAsk::parse(&asked(" - ")), Err(SearchRefused::Query(QueryRefused::NoWord)));
        let filters = [
            Search { author_ids: vec!["1".into()], ..Search::default() },
            Search { has: vec![Has::Link.into()], ..Search::default() },
            Search { sent_after: Some(0), ..Search::default() },
            Search { sent_before: Some(0), ..Search::default() },
            Search { pinned: Some(true), ..Search::default() },
            Search { pinned: Some(false), ..Search::default() },
        ];
        for filter in filters {
            let ask = SearchAsk::parse(&filter);
            assert_eq!(ask.as_ref().map(SearchAsk::query), Ok(None), "{filter:?}");
            let worded = SearchAsk::parse(&Search { query: "hello".into(), ..filter });
            assert_eq!(worded.map(|ask| ask.query().map(|query| query.words().len())), Ok(Some(1)));
        }
        let long = Search { query: "a".repeat(MAX_SEARCH_CHARS + 1), pinned: Some(true), ..Search::default() };
        assert_eq!(SearchAsk::parse(&long), Err(SearchRefused::Query(QueryRefused::TooLong)), "a filter never cuts");
    }

    #[test]
    fn a_has_is_known_and_named_once_and_a_period_runs_forwards() {
        let has = |has: Vec<i32>| SearchAsk::parse(&Search { has, ..asked("a") }).map(|ask| ask.has().clone());
        let link = i32::from(Has::Link);
        assert_eq!(
            has(vec![link, i32::from(Has::Picture), link]),
            Ok(BTreeSet::from([Holding::Picture, Holding::Link]))
        );
        assert_eq!(has(vec![i32::from(Has::Unspecified)]), Err(SearchRefused::UnknownHas));
        assert_eq!(has(vec![99]), Err(SearchRefused::UnknownHas));
        let period = |sent_after, sent_before| SearchAsk::parse(&Search { sent_after, sent_before, ..asked("a") });
        assert_eq!(period(Some(5), Some(5)), Err(SearchRefused::InvertedPeriod));
        assert_eq!(period(Some(6), Some(5)), Err(SearchRefused::InvertedPeriod));
        let kept = period(Some(4), Some(5)).map(|ask| (ask.period().after(), ask.period().before()));
        assert_eq!(kept, Ok((Some(4), Some(5))));
    }

    #[test]
    fn a_search_among_names_a_known_kind_and_never_comes_with_a_timeline() {
        let among = |among: Option<i32>, timeline_id: Option<&str>| {
            SearchAsk::parse(&Search { among, timeline_id: timeline_id.map(Into::into), ..asked("a") })
                .map(|ask| ask.among())
        };
        assert_eq!(among(None, None), Ok(None));
        assert_eq!(among(Some(SearchAmong::AmongChannels.into()), None), Ok(Some(Among::Channels)));
        assert_eq!(among(Some(SearchAmong::AmongConversations.into()), None), Ok(Some(Among::Conversations)));
        assert_eq!(among(Some(SearchAmong::Unspecified.into()), None), Err(SearchRefused::BadAmong));
        assert_eq!(among(Some(99), None), Err(SearchRefused::BadAmong));
        assert_eq!(among(Some(SearchAmong::AmongChannels.into()), Some("t")), Err(SearchRefused::BadAmong));
        assert_eq!(among(None, Some("t")), Ok(None), "a timeline alone is as before");
    }

    #[test]
    fn the_lists_a_search_holds_are_bounded_and_refused_past_it_never_cut() {
        let search = crate::chatkord_v1::wire_message::Body::Search(Search::default());
        assert_eq!(crate::envelope::most_of(&search, 4), Some(MAX_SEARCH_AUTHORS), "the schema's most is the bound");
        let authors = |count: usize| Search { author_ids: vec!["1".into(); count], ..Search::default() };
        assert!(SearchAsk::parse(&authors(MAX_SEARCH_AUTHORS)).is_ok());
        assert_eq!(SearchAsk::parse(&authors(MAX_SEARCH_AUTHORS + 1)), Err(SearchRefused::TooMany));
        let has = |count: usize| Search { has: vec![i32::from(Has::Link); count], ..Search::default() };
        assert!(SearchAsk::parse(&has(HOLDINGS)).is_ok());
        assert_eq!(SearchAsk::parse(&has(HOLDINGS + 1)), Err(SearchRefused::TooMany));
    }

    #[test]
    fn a_query_is_the_words_typed_in_order() {
        assert_eq!(
            SearchQuery::parse("  Hello   wor-ld \"q\" ").map(|query| query.words().to_vec()),
            Ok(vec!["Hello".into(), "wor-ld".into(), "\"q\"".into()])
        );
        assert_eq!(
            SearchQuery::parse("- * :").map(|query| query.words().len()),
            Err(QueryRefused::NoWord),
            "marks alone"
        );
        assert_eq!(SearchQuery::parse("a - b").map(|query| query.words().len()), Ok(2), "a mark alone is no word");
    }

    #[test]
    fn a_query_over_the_bound_or_with_a_control_character_or_no_word_is_refused_not_cut() {
        assert_eq!(SearchQuery::parse(&"a".repeat(MAX_SEARCH_CHARS)).map(|query| query.words().len()), Ok(1));
        assert_eq!(SearchQuery::parse(&"a".repeat(MAX_SEARCH_CHARS + 1)), Err(QueryRefused::TooLong));
        assert_eq!(
            SearchQuery::parse(&"é".repeat(MAX_SEARCH_CHARS)).map(|query| query.words().len()),
            Ok(1),
            "scalars, not bytes"
        );
        assert_eq!(SearchQuery::parse("a\nb"), Err(QueryRefused::ControlCharacter));
        assert_eq!(SearchQuery::parse("a\u{202E}b"), Err(QueryRefused::ControlCharacter));
        assert_eq!(SearchQuery::parse(""), Err(QueryRefused::NoWord));
        assert_eq!(SearchQuery::parse("   "), Err(QueryRefused::NoWord));
    }
}
