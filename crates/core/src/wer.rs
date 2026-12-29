//! Word error rate, for the accuracy test: how far the engine text is from a human transcript.

/// Lowercase words without punctuation. Persian and Arabic letter forms and digits are made
/// the same (ي/ی, ك/ک, ۱/1), short vowel marks are removed, and ZWNJ splits words like a
/// space, so writing style does not count as an error.
pub fn words(text: &str) -> Vec<String> {
    let mut clean = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'ي' | 'ى' => 'ی',
            'ك' => 'ک',
            'ة' => 'ه',
            'أ' | 'إ' | 'ٱ' => 'ا',
            '۰'..='۹' => char::from(b'0' + (c as u32 - '۰' as u32) as u8),
            '٠'..='٩' => char::from(b'0' + (c as u32 - '٠' as u32) as u8),
            // Short vowel marks and tatweel: not written in most text.
            '\u{064B}'..='\u{0652}' | '\u{0640}' => continue,
            c if c.is_alphanumeric() || c == '\'' => c,
            _ => ' ',
        };
        clean.push(c);
    }
    clean.split_whitespace().map(str::to_string).collect()
}

/// (word errors, words in the reference): substitutions + deletions + insertions, by edit
/// distance on the `words` of both texts. WER = errors / reference words.
pub fn word_errors(reference: &str, hypothesis: &str) -> (usize, usize) {
    let r = words(reference);
    let h = words(hypothesis);
    // One row of the edit-distance table at a time.
    let mut prev: Vec<usize> = (0..=h.len()).collect();
    for (i, rw) in r.iter().enumerate() {
        let mut row = vec![i + 1; h.len() + 1];
        for (j, hw) in h.iter().enumerate() {
            let substitute = prev[j] + usize::from(rw != hw);
            row[j + 1] = substitute.min(prev[j + 1] + 1).min(row[j] + 1);
        }
        prev = row;
    }
    (prev[h.len()], r.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wer_words_normalize() {
        assert_eq!(words("Hello, WORLD! It's"), ["hello", "world", "it's"]);
        // Arabic letter forms, Persian digits, marks and ZWNJ.
        assert_eq!(words("كتابي ۱۹۶۷ مُدرسه"), ["کتابی", "1967", "مدرسه"]);
        assert_eq!(words("شش‌روزه"), ["شش", "روزه"]);
        assert_eq!(words("  ... "), Vec::<String>::new());
    }

    #[test]
    fn wer_counts_errors() {
        assert_eq!(word_errors("a b c", "a b c"), (0, 3));
        assert_eq!(word_errors("a b c", "a x c"), (1, 3)); // substitution
        assert_eq!(word_errors("a b c", "a c"), (1, 3)); // deletion
        assert_eq!(word_errors("a b c", "a b b c"), (1, 3)); // insertion
        assert_eq!(word_errors("a b c", ""), (3, 3));
        assert_eq!(word_errors("", "a"), (1, 0));
        // Case and punctuation are not errors.
        assert_eq!(
            word_errors("MISTER QUILTER IS", "Mister Quilter is."),
            (0, 3)
        );
    }
}
