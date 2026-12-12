pub const WIDTH: usize = 100;
pub const INDENT: usize = 2;

#[derive(Debug, Clone)]
pub enum Doc {
    Nil,
    Text(String),
    Exempt(String),
    Concat(Vec<Doc>),
    Line,
    SoftLine,
    HardLine,
    Nest(usize, Box<Doc>),
    Group(Box<Doc>),
    IfBreak { broken: Box<Doc>, flat: Box<Doc> },
    BreakParent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Flat,
    Break,
}

struct Cmd<'a> {
    indent: usize,
    mode: Mode,
    doc: &'a Doc,
}

pub fn text(value: impl Into<String>) -> Doc {
    Doc::Text(value.into())
}

pub fn exempt(value: impl Into<String>) -> Doc {
    Doc::Exempt(value.into())
}

pub fn concat(docs: impl IntoIterator<Item = Doc>) -> Doc {
    Doc::Concat(docs.into_iter().collect())
}

pub fn group(doc: Doc) -> Doc {
    Doc::Group(Box::new(doc))
}

pub fn nest(doc: Doc) -> Doc {
    Doc::Nest(1, Box::new(doc))
}

pub fn nest_n(levels: usize, doc: Doc) -> Doc {
    Doc::Nest(levels, Box::new(doc))
}

pub fn line() -> Doc {
    Doc::Line
}

pub fn softline() -> Doc {
    Doc::SoftLine
}

pub fn hardline() -> Doc {
    Doc::HardLine
}

pub fn if_break(broken: Doc, flat: Doc) -> Doc {
    Doc::IfBreak {
        broken: Box::new(broken),
        flat: Box::new(flat),
    }
}

pub fn break_parent() -> Doc {
    Doc::BreakParent
}

pub fn join(items: Vec<Doc>, separator: Doc) -> Doc {
    let mut docs = Vec::with_capacity(items.len() * 2);

    for (index, item) in items.into_iter().enumerate() {
        if index > 0 {
            docs.push(separator.clone());
        }

        docs.push(item);
    }

    concat(docs)
}

pub fn render(doc: &Doc) -> String {
    let mut output = String::new();
    let mut column = 0usize;

    let mut stack = vec![Cmd {
        indent: 0,
        mode: Mode::Break,
        doc,
    }];

    while let Some(cmd) = stack.pop() {
        match cmd.doc {
            Doc::Nil | Doc::BreakParent => {}

            Doc::Text(value) => {
                output.push_str(value);
                column += width(value);
            }

            Doc::Exempt(value) => {
                output.push_str(value);
            }

            Doc::Concat(docs) => {
                for child in docs.iter().rev() {
                    stack.push(Cmd {
                        indent: cmd.indent,
                        mode: cmd.mode,
                        doc: child,
                    });
                }
            }

            Doc::Nest(levels, child) => stack.push(Cmd {
                indent: cmd.indent + levels * INDENT,
                mode: cmd.mode,
                doc: child,
            }),

            Doc::Group(child) => {
                let mode = if fits(WIDTH.saturating_sub(column), &stack, child, cmd.indent) {
                    Mode::Flat
                } else {
                    Mode::Break
                };

                stack.push(Cmd {
                    indent: cmd.indent,
                    mode,
                    doc: child,
                });
            }

            Doc::Line => match cmd.mode {
                Mode::Flat => {
                    output.push(' ');
                    column += 1;
                }

                Mode::Break => newline(&mut output, cmd.indent, &mut column),
            },

            Doc::SoftLine => {
                if cmd.mode == Mode::Break {
                    newline(&mut output, cmd.indent, &mut column);
                }
            }

            Doc::HardLine => newline(&mut output, cmd.indent, &mut column),

            Doc::IfBreak { broken, flat } => stack.push(Cmd {
                indent: cmd.indent,
                mode: cmd.mode,
                doc: match cmd.mode {
                    Mode::Break => broken,
                    Mode::Flat => flat,
                },
            }),
        }
    }

    let trimmed = output.trim_end();

    if trimmed.is_empty() {
        return String::new();
    }

    let mut result = trimmed.to_string();
    result.push('\n');
    result
}

fn fits(remaining: usize, stack: &[Cmd<'_>], first: &Doc, first_indent: usize) -> bool {
    let mut remaining = remaining as isize;
    let mut pending: Vec<(&Doc, usize, Mode)> = Vec::new();

    for cmd in stack.iter() {
        pending.push((cmd.doc, cmd.indent, cmd.mode));
    }

    pending.push((first, first_indent, Mode::Flat));

    while let Some((doc, indent, mode)) = pending.pop() {
        match doc {
            Doc::Nil => {}

            Doc::Text(value) => {
                remaining -= width(value) as isize;

                if remaining < 0 {
                    return false;
                }
            }

            Doc::Exempt(_) => {}

            Doc::Concat(docs) => {
                for child in docs.iter().rev() {
                    pending.push((child, indent, mode));
                }
            }

            Doc::Nest(levels, child) => pending.push((child, indent + levels * INDENT, mode)),

            Doc::Group(child) => pending.push((child, indent, Mode::Flat)),

            Doc::Line | Doc::SoftLine => match mode {
                Mode::Flat => {
                    let cost = if matches!(doc, Doc::Line) { 1 } else { 0 };
                    remaining -= cost;

                    if remaining < 0 {
                        return false;
                    }
                }

                Mode::Break => return true,
            },

            Doc::HardLine | Doc::BreakParent => match mode {
                Mode::Flat => return false,
                Mode::Break => return true,
            },

            Doc::IfBreak { broken, flat } => pending.push((
                match mode {
                    Mode::Break => broken,
                    Mode::Flat => flat,
                },
                indent,
                mode,
            )),
        }
    }

    true
}

fn newline(output: &mut String, indent: usize, column: &mut usize) {
    while output.ends_with(' ') {
        output.pop();
    }

    output.push('\n');

    for _ in 0..indent {
        output.push(' ');
    }

    *column = indent;
}

fn width(value: &str) -> usize {
    value.chars().count()
}
