use tower_lsp_server::ls_types::{Position, Range, TextEdit};

use crate::position::offset_to_position;

pub fn format_document(text: &str) -> Option<String> {
    let formatted = zeen_fmt::format_source(text).ok()?;

    (formatted != text).then_some(formatted)
}

pub fn replace_all(text: &str, formatted: String) -> TextEdit {
    let range = Range::new(Position::new(0, 0), offset_to_position(text, text.len()));

    TextEdit::new(range, formatted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_skips_unchanged_sources() {
        assert_eq!(
            format_document("fn main() {\n    let x = 1;\n}\n").as_deref(),
            Some("fn main() {\n  let x = 1;\n}\n")
        );
        assert_eq!(format_document("fn main() {\n  let x = 1;\n}\n"), None);
    }

    #[test]
    fn ignores_sources_that_do_not_parse() {
        assert_eq!(format_document("fn main( {\n"), None);
    }

    #[test]
    fn edit_covers_the_whole_document() {
        let edit = replace_all("fn a() {}\nfn b() {}\n", String::new());

        assert_eq!(edit.range.start, Position::new(0, 0));
        assert_eq!(edit.range.end, Position::new(2, 0));
    }
}
