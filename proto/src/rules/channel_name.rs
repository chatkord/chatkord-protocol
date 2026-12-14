//! How a text channel's name is folded while a server keeps no flexible names: the one rule the server stores by and
//! the client previews by.

/// Characters a folded name drops.
const DROPPED: &str = " !\"#$%&'()*+,/:;<=>?@[\\]^`{|}~";

/// The folded name: lower case, each run of white space one dash, and none of `! " # $ % & ' ( ) * + , / : ; < = > ? @
/// [ \ ] ^ ` { | } ~`; a name left with nothing is one dash. The name must already be trimmed and bounded.
pub fn folded_channel_name(name: &str) -> String {
    let mut folded = String::with_capacity(name.len());
    let mut in_space = false;
    for ch in name.chars().flat_map(char::to_lowercase) {
        if ch.is_whitespace() {
            if !in_space {
                folded.push('-');
            }
            in_space = true;
            continue;
        }
        in_space = false;
        if !DROPPED.contains(ch) {
            folded.push(ch);
        }
    }
    if folded.is_empty() { "-".to_string() } else { folded }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capitals_become_lower_case_and_each_run_of_spaces_one_dash() {
        assert_eq!(folded_channel_name("Game   Night\tAt Ada's"), "game-night-at-adas");
    }

    #[test]
    fn hyphens_and_underscores_are_kept_and_the_listed_signs_dropped() {
        assert_eq!(folded_channel_name("a_b-c!\"#$%&'()*+,/:;<=>?@[\\]^`{|}~d"), "a_b-cd");
    }

    #[test]
    fn a_name_left_with_nothing_is_one_dash() {
        assert_eq!(folded_channel_name("?!"), "-");
    }

    #[test]
    fn a_name_already_folded_is_unchanged() {
        assert_eq!(folded_channel_name("general"), "general");
    }
}
