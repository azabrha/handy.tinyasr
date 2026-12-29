//! The last texts, for the "Recent" tray menu.

/// How many texts the history keeps.
pub const MAX: usize = 10;

/// Newest first, at most `MAX` items.
#[derive(Default)]
pub struct History {
    items: Vec<String>,
}

impl History {
    /// Adds a text at the front. Empty or blank text is ignored.
    pub fn push(&mut self, text: String) {
        if text.trim().is_empty() {
            return;
        }
        self.items.insert(0, text);
        self.items.truncate(MAX);
    }

    pub fn items(&self) -> &[String] {
        &self.items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_keeps_10_newest() {
        let mut h = History::default();
        for i in 0..15 {
            h.push(format!("t{i}"));
        }
        let want: Vec<String> = (5..15).rev().map(|i| format!("t{i}")).collect();
        assert_eq!(h.items(), want.as_slice());
    }

    #[test]
    fn history_ignores_empty_text() {
        let mut h = History::default();
        h.push(String::new());
        h.push(" \n\t".to_string());
        assert!(h.items().is_empty());
        h.push("hi".to_string());
        h.push(String::new());
        assert_eq!(h.items(), ["hi".to_string()]);
    }
}
