use std::collections::BTreeMap;

use zeen_lexer::{TokenKind, tokenize_with_comments};

#[derive(Debug, Clone)]
pub struct Comment {
    pub offset: usize,
    pub line: usize,
    pub text: String,
}

#[derive(Debug, Clone)]
pub struct LineIndex {
    starts: Vec<usize>,
}

impl LineIndex {
    pub fn new(source: &str) -> Self {
        let mut starts = vec![0];

        for (offset, byte) in source.bytes().enumerate() {
            if byte == b'\n' {
                starts.push(offset + 1);
            }
        }

        Self { starts }
    }

    pub fn line_of(&self, offset: usize) -> usize {
        match self.starts.binary_search(&offset) {
            Ok(line) => line,
            Err(next) => next - 1,
        }
    }
}

pub struct Comments {
    lines: LineIndex,
    leading: Vec<Comment>,
    next_leading: usize,
    trailing: BTreeMap<usize, Vec<Comment>>,
}

impl Comments {
    pub fn new(source: &str) -> Self {
        let lines = LineIndex::new(source);

        let mut leading = Vec::new();
        let mut trailing: BTreeMap<usize, Vec<Comment>> = BTreeMap::new();
        let mut previous_end: Option<usize> = None;

        for token in tokenize_with_comments(source) {
            let span = token.span;

            if token.kind == TokenKind::Comment {
                let line = lines.line_of(span.offset());
                let comment = Comment {
                    offset: span.offset(),
                    line,
                    text: source
                        .get(span.offset()..span.offset() + span.len())
                        .unwrap_or_default()
                        .to_string(),
                };

                let own_line =
                    previous_end.is_none_or(|end| lines.line_of(end.saturating_sub(1)) != line);

                if own_line {
                    leading.push(comment);
                } else {
                    trailing.entry(line).or_default().push(comment);
                }
            }

            previous_end = Some(span.offset() + span.len());
        }

        Self {
            lines,
            leading,
            next_leading: 0,
            trailing,
        }
    }

    pub fn line_of(&self, offset: usize) -> usize {
        self.lines.line_of(offset)
    }

    pub fn take_before(&mut self, offset: usize) -> Vec<Comment> {
        let line = self.lines.line_of(offset);
        let later = self.trailing.split_off(&line);
        let earlier = std::mem::replace(&mut self.trailing, later);

        let mut comments: Vec<Comment> = earlier.into_values().flatten().collect();

        while let Some(comment) = self.leading.get(self.next_leading) {
            if comment.offset >= offset {
                break;
            }

            comments.push(comment.clone());
            self.next_leading += 1;
        }

        comments.sort_by_key(|comment| comment.offset);
        comments
    }

    pub fn take_trailing(&mut self, line: usize) -> Option<String> {
        let comments = self.trailing.remove(&line)?;

        Some(
            comments
                .into_iter()
                .map(|comment| comment.text)
                .collect::<Vec<_>>()
                .join(" "),
        )
    }

    pub fn finish(&mut self) -> Vec<Comment> {
        let mut comments: Vec<Comment> = std::mem::take(&mut self.trailing)
            .into_values()
            .flatten()
            .collect();

        comments.extend_from_slice(&self.leading[self.next_leading..]);
        self.next_leading = self.leading.len();

        comments.sort_by_key(|comment| comment.offset);
        comments
    }
}
