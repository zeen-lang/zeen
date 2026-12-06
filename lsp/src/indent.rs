use tower_lsp_server::ls_types::{Position, Range, TextEdit};

use crate::position;

fn previous_code_line(text: &str, line_start: usize) -> Option<&str> {
    let mut end = line_start.checked_sub(1)?;

    loop {
        let start = text
            .get(..end)?
            .rfind('\n')
            .map(|index| index + 1)
            .unwrap_or(0);
        let line = text.get(start..end)?;

        if !line.trim().is_empty() {
            return Some(line);
        }

        if start == 0 {
            return None;
        }

        end = start - 1;
    }
}

pub fn newline_indent(
    text: &str,
    position: Position,
    tab_size: u32,
    insert_spaces: bool,
) -> Option<TextEdit> {
    let offset = position::position_to_offset(text, position);
    let line_start = text
        .get(..offset)?
        .rfind('\n')
        .map(|index| index + 1)
        .unwrap_or(0);
    let current = text.get(line_start..offset)?;

    if !current
        .chars()
        .all(|character| character == ' ' || character == '\t')
    {
        return None;
    }

    let previous = previous_code_line(text, line_start)?;
    let leading = &previous[..previous.len() - previous.trim_start().len()];
    let unit = if insert_spaces {
        " ".repeat(tab_size.max(1) as usize)
    } else {
        "\t".to_string()
    };
    let indent = if previous.trim_end().ends_with('{') {
        format!("{leading}{unit}")
    } else {
        leading.to_string()
    };

    if current == indent {
        return None;
    }

    Some(TextEdit {
        range: Range::new(
            Position::new(position.line, 0),
            Position::new(position.line, current.chars().count() as u32),
        ),
        new_text: indent,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit_at(text: &str) -> Option<String> {
        let position = position::offset_to_position(text, text.len());

        newline_indent(text, position, 4, true).map(|edit| edit.new_text)
    }

    #[test]
    fn indents_after_brace() {
        let text = "fn main() {\n";

        assert_eq!(edit_at(text).as_deref(), Some("    "));
    }

    #[test]
    fn keeps_previous_indent() {
        let text = "fn main() {\n    let x = 1;\n    \n";

        assert_eq!(edit_at(text).as_deref(), Some("    "));
    }

    #[test]
    fn indents_with_tabs_when_requested() {
        let text = "fn main() {\n";
        let position = position::offset_to_position(text, text.len());

        assert_eq!(
            newline_indent(text, position, 4, false)
                .map(|edit| edit.new_text)
                .as_deref(),
            Some("\t")
        );
    }

    #[test]
    fn skips_blank_lines_above() {
        let text = "fn main() {\n\n\n";

        assert_eq!(edit_at(text).as_deref(), Some("    "));
    }

    #[test]
    fn ignores_lines_with_text() {
        let text = "fn main() {\n    let x = 1;";

        assert!(edit_at(text).is_none());
    }
}
