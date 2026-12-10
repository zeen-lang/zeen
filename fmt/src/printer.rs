use lasso::Spur;
use miette::SourceSpan;

use zeen_ast::{
    Declaration, DeclarationKind, ExprConditionalBlock, Expression, ExpressionKind,
    PreprocessorDirective, Statement, StatementKind, TypeExpr, TypeKind,
    declarations::{
        AliasDecl, CallableBound, ComptimeBlock, ConditionalBlock, EnumVariantPayload, FnParam,
        GenericType, StructField, WhereClause, WhereClauseKind,
    },
    expressions::{Arm, BinaryOp, FieldInit, Literal, Pattern, TargetVarKind, UnaryOp},
    statements::StmtConditionalBlock,
    types::ConstParamType,
};

use crate::comments::{Comment, Comments};
use crate::doc::{
    Doc, break_parent, concat, exempt, group, hardline, if_break, join, line, nest, nest_n, render,
    softline, text,
};

const PREC_LOWEST: u8 = 0;
const PREC_RANGE: u8 = 1;
const PREC_UNARY: u8 = 12;
const PREC_POSTFIX: u8 = 13;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pad {
    None,
    Space,
}

struct Item {
    blank: bool,
    doc: Doc,
}

pub struct Printer<'a> {
    source: &'a str,
    interner: &'a lasso::Rodeo,
    comments: Comments,
}

impl<'a> Printer<'a> {
    pub fn new(source: &'a str, interner: &'a lasso::Rodeo) -> Self {
        Self {
            source,
            interner,
            comments: Comments::new(source),
        }
    }

    pub fn format(mut self, program: &[&'a Declaration<'a>]) -> String {
        let items = self.program(program);
        let leftover = self.comments.finish();

        let mut docs = vec![self.stack(items, false)];

        if !leftover.is_empty() {
            docs.push(hardline());
            docs.push(hardline());
            docs.push(self.comments_joined(leftover));
        }

        render(&concat(docs))
    }

    fn program(&mut self, program: &[&'a Declaration<'a>]) -> Vec<Item> {
        let mut items = Vec::new();
        let mut index = 0;

        while index < program.len() {
            if matches!(program[index].kind, DeclarationKind::Use { .. }) {
                let start = index;

                while index < program.len()
                    && matches!(program[index].kind, DeclarationKind::Use { .. })
                {
                    index += 1;
                }

                self.use_run(&program[start..index], &mut items);
                continue;
            }

            let declaration = program[index];
            let leading = self.comments.take_before(declaration.source.span.offset());

            let doc = self.declaration(declaration);
            let doc = self.with_trailing(declaration.source.span, doc);

            items.push(Item {
                blank: true,
                doc: concat([self.comments_after(leading), doc]),
            });

            index += 1;
        }

        items
    }

    fn use_run(&mut self, declarations: &[&'a Declaration<'a>], items: &mut Vec<Item>) {
        let mut entries: Vec<(String, Item)> = Vec::new();
        let mut previous_end: Option<usize> = None;

        for declaration in declarations {
            let leading = self.comments.take_before(declaration.source.span.offset());
            let line = leading.first().map_or_else(
                || self.comments.line_of(declaration.source.span.offset()),
                |comment| comment.line,
            );
            let blank = previous_end.is_some_and(|end| line >= end + 2);

            let doc = self.declaration(declaration);
            let doc = self.with_trailing(declaration.source.span, doc);
            let doc = concat([self.comments_after(leading), doc]);

            let module = match &declaration.kind {
                DeclarationKind::Use { module, .. } => self.name(module.0),
                _ => String::new(),
            };

            previous_end = Some(self.span_end_line(declaration.source.span));
            entries.push((
                module,
                Item {
                    blank: blank || entries.is_empty(),
                    doc,
                },
            ));
        }

        let mut start = 0;

        while start < entries.len() {
            let mut end = start + 1;

            while end < entries.len() && !entries[end].1.blank {
                end += 1;
            }

            entries[start..end].sort_by(|left, right| compare_paths(&left.0, &right.0));
            start = end;
        }

        items.extend(entries.into_iter().map(|(_, item)| item));
    }

    fn declaration(&mut self, declaration: &Declaration<'a>) -> Doc {
        match &declaration.kind {
            DeclarationKind::FnDecl {
                name,
                generics,
                params,
                return_type,
                where_clauses,
                body,
                is_pub,
                is_extern,
            } => {
                let mut docs = vec![self.visibility(*is_pub)];

                if *is_extern {
                    docs.push(text("extern "));
                }

                docs.push(text("fn "));
                docs.push(text(self.name(name.0)));
                docs.push(self.generics(*generics));
                docs.push(self.params(params, params_force(body, *return_type)));
                docs.push(self.return_type(*return_type));
                docs.push(self.where_clauses(*where_clauses));

                match body {
                    Some(body) => docs.push(concat([text(" "), self.block_statement(body)])),
                    None => docs.push(text(";")),
                }

                concat(docs)
            }

            DeclarationKind::StructDecl {
                name,
                is_pub,
                generics,
                fields,
                methods,
            } => self.struct_decl(*is_pub, false, name.0, *generics, fields, methods),

            DeclarationKind::ComptimeStruct {
                name,
                is_pub,
                fields,
                methods,
            } => self.struct_decl(*is_pub, true, name.0, None, fields, methods),

            DeclarationKind::InterfaceDecl {
                name,
                is_pub,
                generics,
                aliases,
                methods,
            } => {
                let members = self.members(aliases, methods);

                concat([
                    self.visibility(*is_pub),
                    text("interface "),
                    text(self.name(name.0)),
                    self.generics(*generics),
                    self.member_body(members),
                ])
            }

            DeclarationKind::ImplementDecl {
                interface,
                interface_args,
                builtin,
                object,
                generics,
                where_clauses,
                aliases,
                methods,
            } => {
                let mut docs = vec![text("implement"), self.generics(*generics)];

                match (builtin, interface) {
                    (Some(_), _) => {
                        docs.push(text(" builtin "));
                        docs.push(text(self.name(object.0)));
                    }

                    (None, Some(interface)) => {
                        docs.push(text(" "));
                        docs.push(text(self.name(interface.0)));
                        docs.push(self.type_args(interface_args));
                        docs.push(text(" : "));
                        docs.push(text(self.name(object.0)));
                        docs.push(self.type_args(object.2));
                    }

                    (None, None) => {
                        docs.push(text(" "));
                        docs.push(text(self.name(object.0)));
                        docs.push(self.type_args(object.2));
                    }
                }

                docs.push(self.where_clauses(*where_clauses));

                let members = self.members(aliases, methods);
                docs.push(self.member_body(members));

                concat(docs)
            }

            DeclarationKind::EnumDecl {
                name,
                is_pub,
                generics,
                variants,
                methods,
            } => {
                let mut items = Vec::new();
                let mut previous_end: Option<usize> = None;

                for variant in variants.iter() {
                    let leading = self.comments.take_before(self.type_span(variant).offset());
                    let line = leading.first().map_or_else(
                        || self.comments.line_of(self.type_span(variant).offset()),
                        |comment| comment.line,
                    );
                    let blank = previous_end.is_some_and(|end| line >= end + 2);

                    let mut doc = vec![text(self.name(variant.name))];

                    match &variant.payload {
                        Some(EnumVariantPayload::Single(ty)) => {
                            doc.push(text(": "));
                            doc.push(self.type_expr(ty));
                        }

                        Some(EnumVariantPayload::Anonymous(fields)) => {
                            doc.push(text(": "));
                            doc.push(self.payload_fields(fields));
                        }

                        None => {}
                    }

                    let span = self.type_span(variant);
                    let doc = self.with_trailing(span, concat([concat(doc), text(",")]));

                    items.push(Item {
                        blank,
                        doc: concat([self.comments_after(leading), doc]),
                    });
                    previous_end = Some(self.span_end_line(span));
                }

                for method in methods.iter() {
                    items.push(self.member_item(method, previous_end, true));
                }

                concat([
                    self.visibility(*is_pub),
                    text("enum "),
                    text(self.name(name.0)),
                    self.generics(*generics),
                    self.member_body(items),
                ])
            }

            DeclarationKind::ExternVar { name, ty, is_pub } => concat([
                self.visibility(*is_pub),
                text("extern let "),
                text(self.name(name.0)),
                text(": "),
                self.type_expr(ty),
                text(";"),
            ]),

            DeclarationKind::GlobalVar {
                name,
                ty,
                value,
                is_const,
                is_pub,
            } => concat([
                self.visibility(*is_pub),
                text(if *is_const { "const " } else { "let " }),
                text(self.name(name.0)),
                text(": "),
                self.type_expr(ty),
                text(" = "),
                self.expression(value, PREC_LOWEST),
                text(";"),
            ]),

            DeclarationKind::ExternLink { path } | DeclarationKind::ExternInclude { path } => {
                let keyword = if matches!(declaration.kind, DeclarationKind::ExternLink { .. }) {
                    "extern link "
                } else {
                    "extern include "
                };

                concat([
                    text(keyword),
                    exempt(format!("\"{}\"", self.name(*path))),
                    text(";"),
                ])
            }

            DeclarationKind::Use { module, is_pub } => concat([
                self.visibility(*is_pub),
                text("use "),
                text(self.name(module.0)),
                text(";"),
            ]),

            DeclarationKind::Alias(alias) => self.alias(alias),

            DeclarationKind::AssociatedType(associated) => {
                let mut docs = vec![text("alias "), text(self.name(associated.name.0))];

                if let Some(bounds) = associated.bounds {
                    docs.push(text(": "));
                    docs.push(join(
                        bounds
                            .iter()
                            .map(|(name, _)| text(self.name(*name)))
                            .collect(),
                        text(" + "),
                    ));
                }

                if let Some(default) = associated.default {
                    docs.push(text(" = "));
                    docs.push(self.type_expr(default));
                }

                docs.push(text(";"));
                concat(docs)
            }

            DeclarationKind::ComptimeConst {
                name,
                value,
                is_pub,
            } => concat([
                self.visibility(*is_pub),
                text("comptime "),
                text(self.name(name.0)),
                text(" = "),
                self.expression(value, PREC_LOWEST),
                text(";"),
            ]),

            DeclarationKind::ComptimeFn {
                name,
                params,
                return_type,
                body,
                is_pub,
            } => {
                let mut docs = vec![
                    self.visibility(*is_pub),
                    text("comptime fn "),
                    text(self.name(name.0)),
                    self.params(params, params_force(body, *return_type)),
                    self.return_type(*return_type),
                ];

                match body {
                    Some(body) => docs.push(concat([text(" "), self.block_statement(body)])),
                    None => docs.push(text(";")),
                }

                concat(docs)
            }

            DeclarationKind::ComptimeBlock(block) => {
                concat([text("comptime"), self.comptime_block(block)])
            }

            DeclarationKind::ConditionalBlock(block) => self.conditional_block(block),
        }
    }

    fn struct_decl(
        &mut self,
        is_pub: bool,
        is_comptime: bool,
        name: Spur,
        generics: Option<&[GenericType<'a>]>,
        fields: &[StructField<'a>],
        methods: &[&Declaration<'a>],
    ) -> Doc {
        let mut items = Vec::new();
        let mut previous_end: Option<usize> = None;

        for field in fields {
            let span = field.ty.span;
            let leading = self.comments.take_before(span.offset());
            let line = leading.first().map_or_else(
                || self.comments.line_of(span.offset()),
                |comment| comment.line,
            );
            let blank = previous_end.is_some_and(|end| line >= end + 2);

            let mut doc = vec![
                self.visibility(field.is_pub),
                text(self.name(field.name)),
                text(": "),
            ];
            doc.push(self.type_expr(field.ty));

            let doc = self.with_trailing(span, concat([concat(doc), text(",")]));

            items.push(Item {
                blank,
                doc: concat([self.comments_after(leading), doc]),
            });
            previous_end = Some(self.span_end_line(span));
        }

        for method in methods.iter() {
            items.push(self.member_item(
                method,
                previous_end,
                !fields.is_empty() || previous_end.is_some(),
            ));
        }

        let mut docs = vec![self.visibility(is_pub)];

        if is_comptime {
            docs.push(text("comptime "));
        }

        docs.push(text("struct "));
        docs.push(text(self.name(name)));
        docs.push(self.generics(generics));
        docs.push(self.member_body(items));

        concat(docs)
    }

}
