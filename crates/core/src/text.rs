//! Words from the engine to text.

/// Words to text, the same rule as `tools/tinyasr-ref`: a space before each word unless it is
/// the first word or joined to the one before; paragraph breaks ("\n", "\n\n") as they are.
pub fn words_to_text(words: &[tinyasr::Word]) -> String {
    let mut out = String::new();
    for (i, w) in words.iter().enumerate() {
        if w.text == "\n" || w.text == "\n\n" {
            out.push_str(&w.text);
            continue;
        }
        if i > 0 && !w.join {
            out.push(' ');
        }
        out.push_str(&w.text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::words_to_text;
    use tinyasr::Word;

    fn w(text: &str, join: bool) -> Word {
        Word {
            text: text.into(),
            start: 0.0,
            end: 0.0,
            join,
        }
    }

    #[test]
    fn spaces_joins_and_paragraphs() {
        let ws = [
            w("Hello,", false),
            w("world.", false),
            w("\n\n", true),
            w("Next", true),
            w("ក", false),
            w("ា", true),
        ];
        assert_eq!(words_to_text(&ws), "Hello, world.\n\nNext កា");
        assert_eq!(words_to_text(&[]), "");
    }
}
