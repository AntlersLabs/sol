//! In-page find state shared by the notes view (Edit selection + Preview highlights).

use rune::TextEdit;

pub struct NoteFind {
    pub query: TextEdit,
    pub current: usize,
}

impl NoteFind {
    pub fn new() -> Self {
        Self {
            query: TextEdit::default(),
            current: 0,
        }
    }
}

impl Default for NoteFind {
    fn default() -> Self {
        Self::new()
    }
}

/// Case-insensitive, non-overlapping byte ranges of `query` in `text`. Whitespace-only queries
/// match nothing. Falls back to a char-mapped fold when lowercasing changes byte length.
pub fn find_matches(text: &str, query: &str) -> Vec<(usize, usize)> {
    let query = query.trim();
    if query.is_empty() || text.is_empty() {
        return Vec::new();
    }
    let lower_text = text.to_lowercase();
    let lower_query = query.to_lowercase();
    if lower_text.len() == text.len() {
        return lower_text
            .match_indices(&lower_query)
            .map(|(start, matched)| (start, start + matched.len()))
            .collect();
    }
    let mut lowered = String::with_capacity(lower_text.len());
    let mut map: Vec<usize> = Vec::with_capacity(lower_text.len() + 1);
    for (index, ch) in text.char_indices() {
        for lower_ch in ch.to_lowercase() {
            lowered.push(lower_ch);
            for _ in 0..lower_ch.len_utf8() {
                map.push(index);
            }
        }
    }
    map.push(text.len());
    lowered
        .match_indices(&lower_query)
        .map(|(pos, matched)| (map[pos], map[pos + matched.len()]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_case_insensitive_ranges() {
        assert_eq!(find_matches("Sol and sol", "SOL"), vec![(0, 3), (8, 11)]);
        assert_eq!(
            find_matches("Welcome to Sol", "  "),
            Vec::<(usize, usize)>::new()
        );
        assert_eq!(find_matches("aaa", "aa"), vec![(0, 2)]);
        assert_eq!(
            find_matches("Straße", "STRASSE"),
            Vec::<(usize, usize)>::new()
        );
        assert_eq!(find_matches("Café CAFÉ", "café").len(), 2);
    }
}
