use crate::analysis::{Analysis, Role};
use tower_lsp_server::ls_types::{SemanticToken, SemanticTokenType, SemanticTokensLegend};
use zeen_lexer::{TokenKind, token::CompilerKeyword};

#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TokenType {
    Keyword,
    Type,
    String,
    Number,
    Comment,
    Macro,
    Decorator,
    Variable,
    Operator,
    Function,
    Method,
    Parameter,
    Property,
    EnumMember,
}

struct RawToken {
    line: u32,
    start: u32,
    length: u32,
    ty: TokenType,
}

pub fn legend() -> SemanticTokensLegend {
    SemanticTokensLegend {
        // Order must follow `TokenType` enum order (if you don't want to get fucked up)
        token_types: vec![
            SemanticTokenType::KEYWORD,
            SemanticTokenType::TYPE,
            SemanticTokenType::STRING,
            SemanticTokenType::NUMBER,
            SemanticTokenType::COMMENT,
            SemanticTokenType::MACRO,
            SemanticTokenType::DECORATOR,
            SemanticTokenType::VARIABLE,
            SemanticTokenType::OPERATOR,
            SemanticTokenType::FUNCTION,
            SemanticTokenType::METHOD,
            SemanticTokenType::PARAMETER,
            SemanticTokenType::PROPERTY,
            SemanticTokenType::ENUM_MEMBER,
        ],
        token_modifiers: Vec::new(),
    }
}

pub fn tokens_for(text: &str, analysis: &Analysis) -> Vec<SemanticToken> {
    encode(collect_with(text, analysis))
}

pub fn tokens_in_range(
    text: &str,
    analysis: &Analysis,
    start_line: u32,
    end_line: u32,
) -> Vec<SemanticToken> {
    encode(
        collect_with(text, analysis)
            .into_iter()
            .filter(|item| item.line >= start_line && item.line <= end_line)
            .collect(),
    )
}

fn collect_with(text: &str, analysis: &Analysis) -> Vec<RawToken> {
    let starts = line_starts(text);
    let mut overlay: Vec<RawToken> = Vec::new();

    for occurrence in &analysis.occurrences {
        let start = occurrence.offset.min(text.len());
        let end = start.saturating_add(occurrence.len).min(text.len());

        if start >= end {
            continue;
        }

        let (start_line, start_col) = offset_to_line_col(&starts, start);
        let (end_line, _) = offset_to_line_col(&starts, end.saturating_sub(1));

        if start_line != end_line {
            continue;
        }

        overlay.push(RawToken {
            line: start_line,
            start: start_col,
            length: (end - start) as u32,
            ty: role_token_type(occurrence.role),
        });
    }

    let mut items = collect(text, !analysis.occurrences.is_empty());

    items.retain(|item| {
        !overlay.iter().any(|cover| {
            cover.line == item.line
                && item.start < cover.start + cover.length
                && cover.start < item.start + item.length
        })
    });

    items.extend(overlay);
    items.sort_by_key(|item| (item.line, item.start));

    items
}

fn role_token_type(role: Role) -> TokenType {
    match role {
        Role::Function => TokenType::Function,
        Role::Method => TokenType::Method,
        Role::Type => TokenType::Type,
        Role::Variable => TokenType::Variable,
        Role::Parameter => TokenType::Parameter,
        Role::Property => TokenType::Property,
        Role::EnumMember => TokenType::EnumMember,
    }
}

fn is_comptime_type(text: &str) -> bool {
    matches!(
        text,
        "comptime_int"
            | "comptime_float"
            | "comptime_bool"
            | "comptime_char"
            | "comptime_str"
            | "zeen_type"
            | "zeen_decl"
    )
}

fn collect(text: &str, idents: bool) -> Vec<RawToken> {
    let starts = line_starts(text);
    let mut items: Vec<RawToken> = Vec::new();
    let tokens: Vec<_> = zeen_lexer::tokenize_with_comments(text).collect();
    let mut index = 0;

    while index < tokens.len() {
        let token = tokens[index];
        let start = token.span.offset().min(text.len());
        let mut end = start.saturating_add(token.span.len()).min(text.len());
        let mut addr_of_const = false;

        if matches!(token.kind, TokenKind::Ref)
            && let Some(next) = tokens.get(index + 1)
            && matches!(next.kind, TokenKind::Keyword(CompilerKeyword::Const))
            && next.span.offset() == end
        {
            end = end.saturating_add(next.span.len()).min(text.len());
            index += 1;
            addr_of_const = true;
        }

        index += 1;

        let slice = &text[start..end];
        let token_type = if addr_of_const {
            TokenType::Operator
        } else if let Some(token_type) = token_kind_index(token.kind, slice, idents) {
            token_type
        } else {
            continue;
        };

        if start >= end {
            continue;
        }

        let (start_line, _) = offset_to_line_col(&starts, start);
        let (end_line, _) = offset_to_line_col(&starts, end.saturating_sub(1));

        let mut line = start_line;

        while line <= end_line {
            let line_end = line_end_offset(text, &starts, line);
            let seg_start = if line == start_line {
                start
            } else {
                starts[line as usize]
            };

            let seg_end = if line == end_line { end } else { line_end };

            if seg_start < seg_end {
                let col = (seg_start - starts[line as usize]) as u32;
                items.push(RawToken {
                    line,
                    start: col,
                    length: (seg_end - seg_start) as u32,
                    ty: token_type,
                });
            }

            line += 1;
        }
    }

    items
}

fn encode(items: Vec<RawToken>) -> Vec<SemanticToken> {
    let mut out = Vec::with_capacity(items.len());
    let mut prev_line = 0;
    let mut prev_start = 0;

    for (position, item) in items.into_iter().enumerate() {
        let delta_line = item.line - prev_line;
        let delta_start = if position == 0 || delta_line != 0 {
            item.start
        } else {
            item.start - prev_start
        };

        prev_line = item.line;
        prev_start = item.start;

        out.push(SemanticToken {
            delta_line,
            delta_start,
            length: item.length,
            token_type: item.ty as u32,
            token_modifiers_bitset: 0,
        });
    }

    out
}

fn token_kind_index(kind: TokenKind, text: &str, idents: bool) -> Option<TokenType> {
    match kind {
        TokenKind::Keyword(_) => Some(TokenType::Keyword),
        TokenKind::Type(_) => Some(TokenType::Type),
        TokenKind::Literal { kind } => match kind {
            zeen_lexer::token::LiteralKind::Int { .. } | zeen_lexer::token::LiteralKind::Float => {
                Some(TokenType::Number)
            }

            _ => Some(TokenType::String),
        },
        TokenKind::Ident => {
            if is_comptime_type(text) {
                Some(TokenType::Type)
            } else if idents {
                Some(TokenType::Variable)
            } else {
                None
            }
        }
        TokenKind::MacroIdent => Some(TokenType::Macro),

        TokenKind::PreprocessorIdent
        | TokenKind::PreprocessorVar
        | TokenKind::PreprocessorDebug
        | TokenKind::PreprocessorRelease => Some(TokenType::Decorator),

        TokenKind::Comment => Some(TokenType::Comment),
        TokenKind::Unknown | TokenKind::LexError | TokenKind::Eof => None,

        _ => Some(TokenType::Operator),
    }
}

fn line_starts(text: &str) -> Vec<usize> {
    let mut starts = vec![0];

    for (index, byte) in text.bytes().enumerate() {
        if byte == b'\n' {
            starts.push(index + 1);
        }
    }

    starts
}

fn offset_to_line_col(line_starts: &[usize], offset: usize) -> (u32, u32) {
    let mut line = 0;

    for (index, start) in line_starts.iter().enumerate() {
        if *start <= offset {
            line = index;
        } else {
            break;
        }
    }

    (line as u32, (offset - line_starts[line]) as u32)
}

fn line_end_offset(text: &str, line_starts: &[usize], line: u32) -> usize {
    let next = line as usize + 1;

    if next < line_starts.len() {
        line_starts[next] - 1
    } else {
        text.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tower_lsp_server::ls_types::Uri;

    const BUILTIN_SAMPLE: &str = "implement builtin i32 {\n    pub fn is_even(*const self) bool {\n        return (*self) % 2 == 0;\n    }\n}\n\nfn main() {\n    let n: i32 = 4;\n    @println(\"{}\", n.is_even());\n}\n";

    fn decoded(text: &str, tokens: &[SemanticToken]) -> Vec<(u32, u32, u32, u32)> {
        let starts = line_starts(text);
        let mut line = 0;
        let mut start = 0;
        let mut out = Vec::new();

        for token in tokens {
            if token.delta_line == 0 {
                start += token.delta_start;
            } else {
                line += token.delta_line;
                start = token.delta_start;
            }

            let offset = starts[line as usize] + start as usize;

            assert!(offset < text.len());

            out.push((line, start, token.length, token.token_type));
        }

        out
    }

    fn offset_position(text: &str, offset: usize) -> (u32, u32) {
        let starts = line_starts(text);
        offset_to_line_col(&starts, offset)
    }

    const INCOMPLETE_USE_SAMPLE: &str = "use std.c\n\nfn main() {\n    let x: i32 = 1;\n}\n";

    #[test]
    fn incomplete_use_leaves_identifiers_to_grammar() {
        let uri: Uri = "file:///tmp/zeen-lsp-semantic-use.zn".parse().unwrap();
        let output = crate::diagnostics::check(&uri, INCOMPLETE_USE_SAMPLE, &[]);
        let tokens = decoded(
            INCOMPLETE_USE_SAMPLE,
            &tokens_for(INCOMPLETE_USE_SAMPLE, &output.analysis),
        );

        for name in ["std", "c", "main"] {
            let offset = INCOMPLETE_USE_SAMPLE.find(name).unwrap();
            let (line, start) = offset_position(INCOMPLETE_USE_SAMPLE, offset);

            assert!(
                !tokens
                    .iter()
                    .any(|token| token.0 == line && token.1 == start),
                "{name} should fall back to the grammar while the use is unfinished"
            );
        }

        let use_offset = INCOMPLETE_USE_SAMPLE.find("use").unwrap();
        let (use_line, use_start) = offset_position(INCOMPLETE_USE_SAMPLE, use_offset);

        assert!(
            tokens
                .iter()
                .any(|token| token.0 == use_line && token.1 == use_start)
        );
    }

    const STRUCT_INIT_SAMPLE: &str = "struct Foo {\n    x: i32,\n}\n\nfn main() {\n    const _: Foo = .{\n        .x = 123,\n    };\n}\n";

    #[test]
    fn struct_init_field_name_covers_only_the_name() {
        let uri: Uri = "file:///tmp/zeen-lsp-semantic-struct-init.zn"
            .parse()
            .unwrap();
        let output = crate::diagnostics::check(&uri, STRUCT_INIT_SAMPLE, &[]);
        assert!(crate::diagnostics::only_errors(&output.diagnostics).is_empty());

        let tokens = decoded(
            STRUCT_INIT_SAMPLE,
            &tokens_for(STRUCT_INIT_SAMPLE, &output.analysis),
        );

        let field = STRUCT_INIT_SAMPLE.find("x = 123").unwrap();
        let (field_line, field_start) = offset_position(STRUCT_INIT_SAMPLE, field);
        let field_token = tokens
            .iter()
            .find(|token| token.0 == field_line && token.1 == field_start)
            .unwrap();

        assert_eq!(field_token.2, 1);
        assert_eq!(field_token.3, TokenType::Property as u32);

        let value = STRUCT_INIT_SAMPLE.find("123").unwrap();
        let (value_line, value_start) = offset_position(STRUCT_INIT_SAMPLE, value);
        let value_token = tokens
            .iter()
            .find(|token| token.0 == value_line && token.1 == value_start)
            .unwrap();

        assert_eq!(value_token.3, TokenType::Number as u32);
    }

    const COMPLETE_SAMPLE: &str = "fn main() {\n    let value: i32 = 1;\n    value;\n}\n";

    #[test]
    fn complete_code_keeps_variable_tokens() {
        let uri: Uri = "file:///tmp/zeen-lsp-semantic-complete.zn".parse().unwrap();
        let output = crate::diagnostics::check(&uri, COMPLETE_SAMPLE, &[]);
        assert!(crate::diagnostics::only_errors(&output.diagnostics).is_empty());

        let tokens = decoded(
            COMPLETE_SAMPLE,
            &tokens_for(COMPLETE_SAMPLE, &output.analysis),
        );

        for offset in COMPLETE_SAMPLE
            .match_indices("value")
            .map(|(index, _)| index)
        {
            let (line, start) = offset_position(COMPLETE_SAMPLE, offset);
            let token = tokens
                .iter()
                .find(|token| token.0 == line && token.1 == start)
                .unwrap();

            assert_eq!(token.3, TokenType::Variable as u32, "offset {offset}");
        }
    }

    #[test]
    fn builtin_implement_methods_use_method_tokens() {
        let uri: Uri = "file:///tmp/zeen-lsp-semantic-builtin.zn".parse().unwrap();
        let output = crate::diagnostics::check(&uri, BUILTIN_SAMPLE, &[]);
        assert!(crate::diagnostics::only_errors(&output.diagnostics).is_empty());

        let tokens = decoded(
            BUILTIN_SAMPLE,
            &tokens_for(BUILTIN_SAMPLE, &output.analysis),
        );
        let method_type = TokenType::Method as u32;

        let decl = BUILTIN_SAMPLE.find("is_even").unwrap();
        let (decl_line, decl_start) = offset_position(BUILTIN_SAMPLE, decl);
        let decl_token = tokens
            .iter()
            .find(|token| token.0 == decl_line && token.1 == decl_start)
            .unwrap();

        assert_eq!(decl_token.3, method_type);

        let call = BUILTIN_SAMPLE.find("n.is_even").unwrap() + "n.".len();
        let (call_line, call_start) = offset_position(BUILTIN_SAMPLE, call);
        let call_token = tokens
            .iter()
            .find(|token| token.0 == call_line && token.1 == call_start)
            .unwrap();

        assert_eq!(call_token.3, method_type);
    }

    const BUILTIN_INTERFACE_SAMPLE: &str = "interface Show {\n    fn show(*const self) []const char;\n}\n\nimplement Show : builtin i32 {\n    fn show(*const self) []const char {\n        return \"i32\";\n    }\n}\n\nfn main() {\n    let n: i32 = 5;\n    @println(\"{}\", n.show());\n}\n";

    #[test]
    fn builtin_interface_impl_methods_use_method_tokens() {
        let uri: Uri = "file:///tmp/zeen-lsp-semantic-builtin-interface.zn"
            .parse()
            .unwrap();
        let output = crate::diagnostics::check(&uri, BUILTIN_INTERFACE_SAMPLE, &[]);
        assert!(crate::diagnostics::only_errors(&output.diagnostics).is_empty());

        let tokens = decoded(
            BUILTIN_INTERFACE_SAMPLE,
            &tokens_for(BUILTIN_INTERFACE_SAMPLE, &output.analysis),
        );
        let method_type = TokenType::Method as u32;

        let decl = BUILTIN_INTERFACE_SAMPLE
            .match_indices("fn show")
            .nth(1)
            .unwrap()
            .0
            + "fn ".len();
        let (decl_line, decl_start) = offset_position(BUILTIN_INTERFACE_SAMPLE, decl);
        let decl_token = tokens
            .iter()
            .find(|token| token.0 == decl_line && token.1 == decl_start)
            .unwrap();

        assert_eq!(decl_token.3, method_type);

        let call = BUILTIN_INTERFACE_SAMPLE.find("n.show").unwrap() + "n.".len();
        let (call_line, call_start) = offset_position(BUILTIN_INTERFACE_SAMPLE, call);
        let call_token = tokens
            .iter()
            .find(|token| token.0 == call_line && token.1 == call_start)
            .unwrap();

        assert_eq!(call_token.3, method_type);
    }

    const ASSOCIATED_TYPE_SAMPLE: &str = "interface Source {\n    alias Item;\n\n    pub fn read(*self) Item;\n}\n\nstruct Number {\n    value: i32,\n}\n\nimplement Source : Number {\n    alias Item = i32;\n\n    fn read(*self) Item {\n        return self.value;\n    }\n}\n\nfn read_item[S: Source](source: *S) S.Item {\n    return source.read();\n}\n\nfn main() {\n    let number = Number { .value = 3 };\n    let value: i32 = read_item(&number);\n    @println(\"{}\", value);\n}\n";

    #[test]
    fn associated_types_use_type_tokens() {
        let uri: Uri = "file:///tmp/zeen-lsp-semantic-associated.zn"
            .parse()
            .unwrap();
        let output = crate::diagnostics::check(&uri, ASSOCIATED_TYPE_SAMPLE, &[]);
        assert!(crate::diagnostics::only_errors(&output.diagnostics).is_empty());

        let tokens = decoded(
            ASSOCIATED_TYPE_SAMPLE,
            &tokens_for(ASSOCIATED_TYPE_SAMPLE, &output.analysis),
        );
        let type_token = TokenType::Type as u32;

        let interface_decl = ASSOCIATED_TYPE_SAMPLE.find("alias Item;").unwrap() + "alias ".len();
        let implement_decl = ASSOCIATED_TYPE_SAMPLE
            .match_indices("alias Item")
            .nth(1)
            .unwrap()
            .0
            + "alias ".len();
        let projection = ASSOCIATED_TYPE_SAMPLE.find("S.Item").unwrap() + "S.".len();

        for offset in [interface_decl, implement_decl, projection] {
            let (line, start) = offset_position(ASSOCIATED_TYPE_SAMPLE, offset);
            let token = tokens
                .iter()
                .find(|token| token.0 == line && token.1 == start)
                .unwrap();

            assert_eq!(token.3, type_token, "offset {offset}");
        }
    }

    const PIPE_CLOSURE_SAMPLE: &str = "fn main() {\n    let double: fn(i32) i32 = |value| value * 2;\n    @println(\"{}\", double(2));\n}\n";

    #[test]
    fn pipe_closure_params_use_parameter_tokens() {
        let uri: Uri = "file:///tmp/zeen-lsp-semantic-pipe-closure.zn"
            .parse()
            .unwrap();
        let output = crate::diagnostics::check(&uri, PIPE_CLOSURE_SAMPLE, &[]);
        assert!(crate::diagnostics::only_errors(&output.diagnostics).is_empty());

        let tokens = decoded(
            PIPE_CLOSURE_SAMPLE,
            &tokens_for(PIPE_CLOSURE_SAMPLE, &output.analysis),
        );
        let parameter_token = TokenType::Parameter as u32;

        let declaration = PIPE_CLOSURE_SAMPLE.find("value").unwrap();
        let usage = PIPE_CLOSURE_SAMPLE.find("value * 2").unwrap();

        for offset in [declaration, usage] {
            let (line, start) = offset_position(PIPE_CLOSURE_SAMPLE, offset);
            let token = tokens
                .iter()
                .find(|token| token.0 == line && token.1 == start)
                .unwrap();

            assert_eq!(token.3, parameter_token, "offset {offset}");
        }
    }

    const ADDR_OF_CONST_SAMPLE: &str =
        "fn main() {\n    let value = 1;\n    let ptr: *const i32 = &const value;\n}\n";

    #[test]
    fn addr_of_const_is_single_operator_token() {
        let uri: Uri = "file:///tmp/zeen-lsp-semantic-addr-of-const.zn"
            .parse()
            .unwrap();
        let output = crate::diagnostics::check(&uri, ADDR_OF_CONST_SAMPLE, &[]);
        assert!(crate::diagnostics::only_errors(&output.diagnostics).is_empty());

        let tokens = decoded(
            ADDR_OF_CONST_SAMPLE,
            &tokens_for(ADDR_OF_CONST_SAMPLE, &output.analysis),
        );

        let offset = ADDR_OF_CONST_SAMPLE.find("&const").unwrap();
        let (line, start) = offset_position(ADDR_OF_CONST_SAMPLE, offset);
        let token = tokens
            .iter()
            .find(|token| token.0 == line && token.1 == start)
            .unwrap();

        assert_eq!(token.2, "&const".len() as u32);
        assert_eq!(token.3, TokenType::Operator as u32);
        assert!(
            !tokens
                .iter()
                .any(|token| token.0 == line && token.1 == start + 1),
            "`const` should not be a separate keyword token"
        );
    }
}
