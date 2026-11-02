pub fn truncate_chars(input: &str, max_chars: usize) -> String {
    let mut chars = input.chars();
    let truncated = chars.by_ref().take(max_chars).collect::<String>();
    if chars.next().is_some() {
        format!("{truncated}...")
    } else {
        truncated
    }
}

pub fn collapse_whitespace(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn count_words(input: &str) -> usize {
    let cjk = input
        .chars()
        .filter(|character| {
            matches!(
                *character as u32,
                0x3400..=0x4dbf
                    | 0x4e00..=0x9fff
                    | 0xf900..=0xfaff
                    | 0x3040..=0x30ff
                    | 0xac00..=0xd7af
            )
        })
        .count();
    let words = input.split_whitespace().count();
    cjk.max(words)
}

#[cfg(test)]
mod tests {
    use super::{collapse_whitespace, count_words, truncate_chars};

    #[test]
    fn truncates_on_character_boundaries() {
        assert_eq!(truncate_chars("你好世界", 2), "你好...");
        assert_eq!(truncate_chars("你好", 4), "你好");
    }

    #[test]
    fn normalizes_and_counts_text() {
        assert_eq!(collapse_whitespace("a \n  b\tc"), "a b c");
        assert!(count_words("hello world") >= 2);
        assert!(count_words("你好世界") >= 4);
    }
}
