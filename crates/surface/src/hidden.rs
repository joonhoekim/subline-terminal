//! Characters of a pasted text that show nothing: what a page hides in the text copied from it
//! goes to a program unseen. Those that make up what is shown stay: an emoji's joiners, the
//! joiners of the scripts that need them, the marks of a text written right to left.

/// `text` without the characters that show nothing, and how many of them there were.
pub fn stripped(text: &str) -> (String, usize) {
    if text.is_ascii() {
        return (text.to_owned(), 0);
    }
    let chars: Vec<char> = text.chars().collect();
    let right_to_left = chars.iter().copied().any(is_right_to_left);
    let mut kept = String::with_capacity(text.len());
    let mut dropped = 0;
    // Where the tags of a flag taken whole end.
    let mut flag_end = 0;
    for (i, &c) in chars.iter().enumerate() {
        if c == BLACK_FLAG {
            flag_end = flag(&chars, i);
        }
        let before = kept.chars().next_back();
        let shown = match c {
            _ if i < flag_end => true,
            '\u{200d}' => joins(before, chars.get(i + 1).copied()),
            '\u{200c}' => before.is_some_and(needs_joiners) && chars.get(i + 1).copied().is_some_and(needs_joiners),
            '\u{200b}' => before.is_some_and(breaks_unspaced) && chars.get(i + 1).copied().is_some_and(breaks_unspaced),
            '\u{200e}' | '\u{200f}' | '\u{61c}' | '\u{34f}' => right_to_left,
            // Mongolian's own selectors.
            '\u{180b}'..='\u{180f}' => before.is_some_and(|b| matches!(b, '\u{1820}'..='\u{18aa}')),
            LEAD_FILLER | VOWEL_FILLER => fills(&chars, i),
            '\u{fe00}'..='\u{fe0f}' => before.is_some_and(|b| varies(b, chars.get(i + 1).copied())),
            '\u{e0100}'..='\u{e01ef}' => before.is_some_and(is_ideograph),
            _ => !is_hidden(c),
        };
        if shown {
            kept.push(c);
        } else {
            dropped += 1;
        }
    }
    (kept, dropped)
}

/// What stands for the lead or the vowel a Hangul syllable written in jamo has not.
const LEAD_FILLER: char = '\u{115f}';
const VOWEL_FILLER: char = '\u{1160}';

/// Whether the filler at `at` is part of a syllable that shows: one of the two with a letter
/// beside it, or both before a final.
fn fills(chars: &[char], at: usize) -> bool {
    let lead = |c: char| matches!(c, '\u{1100}'..='\u{115e}' | '\u{a960}'..='\u{a97c}');
    let vowel = |c: char| matches!(c, '\u{1161}'..='\u{11a7}' | '\u{d7b0}'..='\u{d7c6}');
    let tail = |c: char| matches!(c, '\u{11a8}'..='\u{11ff}' | '\u{d7cb}'..='\u{d7fb}');
    let is = |i: usize, kind: &dyn Fn(char) -> bool| chars.get(i).copied().is_some_and(kind);
    let before = at.checked_sub(1).map(|i| chars[i]);
    match chars[at] {
        LEAD_FILLER => is(at + 1, &vowel) || (is(at + 1, &|c| c == VOWEL_FILLER) && is(at + 2, &tail)),
        _ => before.is_some_and(lead) || (before == Some(LEAD_FILLER) && is(at + 1, &tail)),
    }
}

const BLACK_FLAG: char = '\u{1f3f4}';

/// Where the flag at `at` ends when it is a region's: the black flag, a few tag characters and
/// the tag that ends them. `at` when it is a flag alone.
fn flag(chars: &[char], at: usize) -> usize {
    let tags = chars[at + 1..].iter().take_while(|c| matches!(c, '\u{e0030}'..='\u{e0039}' | '\u{e0061}'..='\u{e007a}')).count();
    let ended = chars.get(at + 1 + tags) == Some(&'\u{e007f}');
    if ended && (3..=6).contains(&tags) { at + tags + 2 } else { at }
}

/// Whether `c` shows nothing wherever it stands: what turns the direction of the text round
/// it, a space of no width, an operator, a filler or a tag not to be seen.
fn is_hidden(c: char) -> bool {
    matches!(c,
        '\u{ad}' | '\u{17b4}' | '\u{17b5}' | '\u{202a}'..='\u{202e}'
        | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{fff9}'..='\u{fffb}' | '\u{1d173}'..='\u{1d17a}' | '\u{e0000}'..='\u{e0fff}')
}

/// Whether the joiner between `before` and `after` makes one character of two that show.
fn joins(before: Option<char>, after: Option<char>) -> bool {
    let Some(before) = before else { return false };
    (joins_emoji(before) && after.is_some_and(joins_emoji)) || (needs_joiners(before) && after.is_none_or(|a| needs_joiners(a) || !a.is_alphanumeric()))
}

/// Whether `c` is part of an emoji two are joined from: one itself, its skin, or the selector
/// that shows it as one.
fn joins_emoji(c: char) -> bool {
    use unicode_properties::UnicodeEmoji;
    c == '\u{fe0f}' || (!c.is_ascii() && c.is_emoji_char())
}

/// Whether `c` is of a script written with joiners: Arabic, Syriac, N'Ko and the like, those of
/// India and the neighbouring countries, Mongolian.
fn needs_joiners(c: char) -> bool {
    matches!(c, '\u{600}'..='\u{8ff}' | '\u{900}'..='\u{dff}' | '\u{f00}'..='\u{109f}' | '\u{1780}'..='\u{18af}' | '\u{1900}'..='\u{1cff}' | '\u{a800}'..='\u{abff}' | '\u{fb50}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}' | '\u{10a00}'..='\u{10aff}' | '\u{11000}'..='\u{11fff}' | '\u{1e900}'..='\u{1e95f}')
}

/// Whether `c` is of a script that writes no space between words, where a space of no width
/// says where a line may break: Thai, Lao, Myanmar, Khmer.
fn breaks_unspaced(c: char) -> bool {
    matches!(c, '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{1950}'..='\u{19df}')
}

fn is_right_to_left(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefc}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
        && c != '\u{61c}'
}

fn is_ideograph(c: char) -> bool {
    matches!(c, '\u{3400}'..='\u{4dbf}' | '\u{4e00}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

/// Whether a selector chooses how `base` is shown: a symbol's, an ideograph's or Myanmar's, or
/// that of a key's cap (`1️⃣`). One after a selector chooses nothing.
fn varies(base: char, after: Option<char>) -> bool {
    use unicode_properties::UnicodeEmoji;
    let is_selector = matches!(base, '\u{fe00}'..='\u{fe0f}');
    let symbol = !base.is_ascii() && (base.is_emoji_char() || !base.is_alphabetic() || is_ideograph(base) || needs_joiners(base));
    !is_selector && !base.is_whitespace() && (symbol || (after == Some('\u{20e3}') && matches!(base, '0'..='9' | '#' | '*')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[track_caller]
    fn same(text: &str) {
        assert_eq!(stripped(text), (text.to_owned(), 0), "{}", text.escape_unicode());
    }

    #[test]
    fn what_shows_nothing_goes_and_is_counted() {
        for (text, kept, dropped) in [
            ("rm\u{200b} -rf", "rm -rf", 1),
            ("a\u{202e}b\u{2066}c\u{2069}", "abc", 3),
            ("\u{feff}ls", "ls", 1),
            ("so\u{ad}ft \u{2060}\u{2063}\u{3164}x", "soft x", 4),
            ("hi\u{e0069}\u{e0067}\u{e006e}", "hi", 3),
            ("a\u{fe01}\u{e0101}b", "ab", 2),
            ("p\u{200d}q\u{200c}r", "pqr", 2),
            ("left\u{200f}right", "leftright", 1),
            ("ls\u{1160}\u{1160}\u{115f}\u{1160} x", "ls x", 4),
        ] {
            assert_eq!(stripped(text), (kept.to_owned(), dropped), "{}", text.escape_unicode());
        }
    }

    #[test]
    fn data_written_in_selectors_after_an_emoji_goes() {
        assert_eq!(stripped("😀\u{fe0f}\u{fe01}\u{fe02}\u{e0101}"), ("😀\u{fe0f}".to_owned(), 3));
        assert_eq!(stripped("🏴\u{e0068}\u{e0069}"), ("🏴".to_owned(), 2), "tags that name no region");
    }

    #[test]
    fn joined_emoji_stay_whole() {
        for text in ["👨‍👩‍👧‍👦", "🏳️‍🌈", "👩🏽‍💻", "❤️‍🔥", "1️⃣ #️⃣", "🏴\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}", "🇰🇷", "☁︎"]
        {
            same(text);
        }
    }

    #[test]
    fn scripts_that_need_joiners_and_marks_keep_them() {
        for text in [
            "می\u{200c}خواهم",
            "क्\u{200d}ष",
            "ක්\u{200d}ය",
            "ভাষা",
            "ภาษา\u{200b}ไทย",
            "שלום\u{200f}!",
            "葛\u{e0100}",
            "ᠠ\u{180b}",
            "\u{115f}\u{1161}\u{11ab}",
            "\u{1100}\u{1160} \u{1100}\u{1160}\u{11ab} \u{115f}\u{1160}\u{11ab}",
            "\u{a960}\u{1160} \u{115f}\u{d7b0}\u{d7cb}",
            "\u{1112}\u{1161}\u{11ab}",
            "한국어 日本語 e\u{301}",
        ] {
            same(text);
        }
    }
}
