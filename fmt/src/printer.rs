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
    blank: usize,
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
        let items = self.declaration_items(program);
        let empty = items.is_empty();
        let leftover = self.comments.finish();

        let mut docs = vec![self.stack(items)];

        if !leftover.is_empty() {
            if !empty {
                docs.push(hardline());
                docs.push(hardline());
            }

            docs.push(self.comments_joined(leftover));
        }

        render(&concat(docs))
    }

    fn declaration_items(&mut self, declarations: &[&'a Declaration<'a>]) -> Vec<Item> {
        let mut items = Vec::new();
        let mut index = 0;
        let mut previous_end: Option<usize> = None;

        while index < declarations.len() {
            if matches!(declarations[index].kind, DeclarationKind::Use { .. }) {
                let start = index;

                while index < declarations.len()
                    && matches!(declarations[index].kind, DeclarationKind::Use { .. })
                {
                    index += 1;
                }

                self.use_run(&declarations[start..index], previous_end, &mut items);
                previous_end = Some(self.declaration_end_line(declarations[index - 1]));
                continue;
            }

            let declaration = declarations[index];
            let leading = self.comments.take_before(declaration.source.span.offset());
            let line = leading.first().map_or_else(
                || self.comments.line_of(declaration.source.span.offset()),
                |comment| comment.line,
            );

            let doc = self.declaration(declaration);
            let doc = self.with_trailing(declaration.source.span, doc);

            items.push(Item {
                blank: self.blank_lines(previous_end, line),
                doc: concat([
                    self.comments_after(leading, declaration.source.span.offset()),
                    doc,
                ]),
            });

            previous_end = Some(self.declaration_end_line(declaration));
            index += 1;
        }

        items
    }

    fn use_run(
        &mut self,
        declarations: &[&'a Declaration<'a>],
        start_end: Option<usize>,
        items: &mut Vec<Item>,
    ) {
        let mut entries: Vec<(String, Item)> = Vec::new();
        let mut previous_end = start_end;

        for declaration in declarations {
            let leading = self.comments.take_before(declaration.source.span.offset());
            let line = leading.first().map_or_else(
                || self.comments.line_of(declaration.source.span.offset()),
                |comment| comment.line,
            );
            let blank = self.blank_lines(previous_end, line);

            let doc = self.declaration(declaration);
            let doc = self.with_trailing(declaration.source.span, doc);
            let doc = concat([
                self.comments_after(leading, declaration.source.span.offset()),
                doc,
            ]);

            let module = match &declaration.kind {
                DeclarationKind::Use { module, .. } => self.name(module.0),
                _ => String::new(),
            };

            previous_end = Some(self.span_end_line(declaration.source.span));
            entries.push((module, Item { blank, doc }));
        }

        let mut start = 0;

        while start < entries.len() {
            let mut end = start + 1;

            while end < entries.len() && entries[end].1.blank == 0 {
                end += 1;
            }

            let blank = std::mem::take(&mut entries[start].1.blank);
            entries[start..end].sort_by(|left, right| compare_paths(&left.0, &right.0));
            entries[start].1.blank = blank;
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
                    text("interface"),
                    self.generics(*generics),
                    text(" "),
                    text(self.name(name.0)),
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
                    (Some(_), Some(interface)) => {
                        docs.push(text(" "));
                        docs.push(text(self.name(interface.0)));
                        docs.push(self.type_args(interface_args));
                        docs.push(text(" : builtin "));
                        docs.push(text(self.name(object.0)));
                    }

                    (Some(_), None) => {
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
                    let blank = self.blank_lines(previous_end, line);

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
                        doc: concat([self.comments_after(leading, span.offset()), doc]),
                    });
                    previous_end = Some(self.span_end_line(span));
                }

                for method in methods.iter() {
                    items.push(self.member_item(method, previous_end));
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
            let blank = self.blank_lines(previous_end, line);

            let mut doc = vec![
                self.visibility(field.is_pub),
                text(self.name(field.name)),
                text(": "),
            ];
            doc.push(self.type_expr(field.ty));

            let doc = self.with_trailing(span, concat([concat(doc), text(",")]));

            items.push(Item {
                blank,
                doc: concat([self.comments_after(leading, span.offset()), doc]),
            });
            previous_end = Some(self.span_end_line(span));
        }

        for method in methods.iter() {
            items.push(self.member_item(method, previous_end));
            previous_end = Some(self.span_end_line(method.source.span));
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

    fn member_item(&mut self, declaration: &Declaration<'a>, previous_end: Option<usize>) -> Item {
        let leading = self.comments.take_before(declaration.source.span.offset());
        let line = leading.first().map_or_else(
            || self.comments.line_of(declaration.source.span.offset()),
            |comment| comment.line,
        );

        let doc = self.declaration(declaration);
        let doc = self.with_trailing(declaration.source.span, doc);

        Item {
            blank: self.blank_lines(previous_end, line),
            doc: concat([
                self.comments_after(leading, declaration.source.span.offset()),
                doc,
            ]),
        }
    }

    fn members(&mut self, aliases: &[&Declaration<'a>], methods: &[&Declaration<'a>]) -> Vec<Item> {
        let mut items = Vec::new();
        let mut previous_end: Option<usize> = None;

        for alias in aliases.iter() {
            items.push(self.member_item(alias, previous_end));
            previous_end = Some(self.span_end_line(alias.source.span));
        }

        for method in methods.iter() {
            items.push(self.member_item(method, previous_end));
            previous_end = Some(self.span_end_line(method.source.span));
        }

        items
    }

    fn alias(&mut self, alias: &AliasDecl<'a>) -> Doc {
        concat([
            self.visibility(alias.is_pub),
            text("alias "),
            text(self.name(alias.name.0)),
            self.generics(alias.generics),
            text(" = "),
            self.type_expr(alias.ty),
            text(";"),
        ])
    }

    fn payload_fields(&mut self, fields: &[StructField<'a>]) -> Doc {
        if fields.is_empty() {
            return text("{}");
        }

        let mut items = Vec::new();

        for field in fields {
            let mut doc = vec![text(self.name(field.name)), text(": ")];
            doc.push(self.type_expr(field.ty));
            items.push(concat([concat(doc), text(",")]));
        }

        concat([
            text("{"),
            nest(concat([hardline(), join(items, hardline())])),
            hardline(),
            text("}"),
        ])
    }

    fn body(&mut self, members: Vec<Item>) -> Doc {
        if members.is_empty() {
            return text("{}");
        }

        concat([
            text("{"),
            nest(concat([hardline(), self.stack(members)])),
            hardline(),
            text("}"),
        ])
    }

    fn member_body(&mut self, members: Vec<Item>) -> Doc {
        concat([text(" "), self.body(members)])
    }

    fn conditional_block(&mut self, block: &ConditionalBlock<'a>) -> Doc {
        let items = self.declaration_items(block.body);

        let mut docs = vec![
            self.directive(block.directive, block.values),
            text(" "),
            self.body(items),
        ];

        if let Some(else_block) = block.else_block {
            docs.push(text(" else "));

            match &else_block.kind {
                DeclarationKind::ConditionalBlock(inner) if inner.bare_else => {
                    let items = self.declaration_items(inner.body);
                    docs.push(self.body(items));
                }

                DeclarationKind::ConditionalBlock(inner) => {
                    docs.push(self.conditional_block(inner));
                }

                _ => docs.push(self.declaration(else_block)),
            }
        }

        concat(docs)
    }

    fn directive(
        &mut self,
        directive: PreprocessorDirective,
        values: &[zeen_ast::DirectiveValue<'a>],
    ) -> Doc {
        let name = match directive {
            PreprocessorDirective::Os => "os",
            PreprocessorDirective::Arch => "arch",
            PreprocessorDirective::Env => "env",
            PreprocessorDirective::Target => "target",
            PreprocessorDirective::Family => "family",
            PreprocessorDirective::Debug => "debug",
            PreprocessorDirective::Release => "release",
        };

        if values.is_empty() {
            return text(format!("@{name}"));
        }

        concat([
            text(format!("@{name}[")),
            text(
                values
                    .iter()
                    .map(|value| value.value)
                    .collect::<Vec<_>>()
                    .join(" | "),
            ),
            text("]"),
        ])
    }

    fn visibility(&self, is_pub: bool) -> Doc {
        if is_pub { text("pub ") } else { Doc::Nil }
    }

    fn name(&self, spur: Spur) -> String {
        self.interner.resolve(&spur).to_string()
    }

    fn generics(&mut self, generics: Option<&[GenericType<'a>]>) -> Doc {
        let generics = match generics {
            Some(generics) if !generics.is_empty() => generics,
            _ => return Doc::Nil,
        };

        let items = generics
            .iter()
            .map(|generic| self.generic(generic))
            .collect::<Vec<_>>();

        concat([text("["), join(items, text(", ")), text("]")])
    }

    fn generic(&mut self, generic: &GenericType<'a>) -> Doc {
        let mut doc = vec![text(self.name(generic.name.0))];

        if let Some(const_type) = generic.const_type {
            doc.push(text(": "));
            doc.push(text(const_type_name(const_type)));
            return concat(doc);
        }

        let mut bounds = generic
            .interfaces
            .map(|interfaces| {
                interfaces
                    .iter()
                    .map(|(name, _)| text(self.name(*name)))
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();

        if let Some(callable_bounds) = generic.callable_bounds {
            for bound in callable_bounds {
                bounds.push(self.callable_bound(bound));
            }
        }

        if !bounds.is_empty() {
            doc.push(text(": "));
            doc.push(join(bounds, text(" + ")));
        }

        concat(doc)
    }

    fn callable_bound(&mut self, bound: &CallableBound<'a>) -> Doc {
        let params = bound
            .params
            .iter()
            .map(|param| (param.span, self.type_expr(param)))
            .collect::<Vec<_>>();

        concat([
            text(if bound.once {
                "CallableOnce"
            } else {
                "Callable"
            }),
            self.delimited("(", ")", Pad::None, params, false),
            text(" "),
            self.type_expr(bound.ret),
        ])
    }

    fn params(&mut self, params: &[FnParam<'a>], force: bool) -> Doc {
        let items = params
            .iter()
            .map(|param| (param.span, self.param(param)))
            .collect::<Vec<_>>();

        self.delimited("(", ")", Pad::None, items, force)
    }

    fn param(&mut self, param: &FnParam<'a>) -> Doc {
        match param.name {
            Some(name) => concat([text(self.name(name)), text(": "), self.type_expr(param.ty)]),
            None => self.type_expr(param.ty),
        }
    }

    fn return_type(&mut self, return_type: Option<&TypeExpr<'a>>) -> Doc {
        match return_type {
            Some(ty) => concat([text(" "), self.type_expr(ty)]),
            None => Doc::Nil,
        }
    }

    fn where_clauses(&mut self, clauses: Option<&[WhereClause<'a>]>) -> Doc {
        let clauses = match clauses {
            Some(clauses) if !clauses.is_empty() => clauses,
            _ => return Doc::Nil,
        };

        if clauses.len() == 1 {
            return nest(concat([
                hardline(),
                text("where "),
                self.where_clause(&clauses[0]),
            ]));
        }

        let items = clauses
            .iter()
            .map(|clause| self.where_clause(clause))
            .collect::<Vec<_>>();

        concat([
            nest(concat([hardline(), text("where")])),
            nest_n(
                2,
                concat([hardline(), join(items, concat([text(","), hardline()]))]),
            ),
        ])
    }

    fn where_clause(&mut self, clause: &WhereClause<'a>) -> Doc {
        let ty = self.type_expr(clause.ty);

        match &clause.kind {
            WhereClauseKind::Equality { ty: other } => {
                concat([ty, text(" = "), self.type_expr(other)])
            }

            WhereClauseKind::Bound {
                bounds,
                callable_bounds,
            } => {
                let mut items = bounds
                    .iter()
                    .map(|(name, _)| text(self.name(*name)))
                    .collect::<Vec<_>>();

                if let Some(callable_bounds) = callable_bounds {
                    for bound in *callable_bounds {
                        items.push(self.callable_bound(bound));
                    }
                }

                concat([ty, text(": "), join(items, text(" + "))])
            }
        }
    }

    fn comptime_block(&mut self, block: &ComptimeBlock<'a>) -> Doc {
        let stmts = block.stmts;
        let body = self.statement_body(stmts, None, block_span(stmts));

        concat([text(" "), body])
    }

    fn block_statement(&mut self, statement: &Statement<'a>) -> Doc {
        match &statement.kind {
            StatementKind::Expr(Expression {
                kind: ExpressionKind::Block { stmts, trailing },
                span,
            })
            | StatementKind::TrailingExpr(Expression {
                kind: ExpressionKind::Block { stmts, trailing },
                span,
            }) => self.statement_body(stmts, *trailing, *span),

            _ => text("{}"),
        }
    }

    fn statement_body(
        &mut self,
        stmts: &[&Statement<'a>],
        trailing: Option<&Expression<'a>>,
        span: SourceSpan,
    ) -> Doc {
        let body = self.block_body(stmts, trailing, span);

        match body {
            Some(body) => concat([
                text("{"),
                nest(concat([hardline(), body])),
                hardline(),
                text("}"),
            ]),
            None => text("{}"),
        }
    }

    fn block_body(
        &mut self,
        stmts: &[&Statement<'a>],
        trailing: Option<&Expression<'a>>,
        span: SourceSpan,
    ) -> Option<Doc> {
        let mut items = Vec::new();
        let mut previous_end: Option<usize> = None;

        for (index, statement) in stmts.iter().enumerate() {
            let leading = self.comments.take_before(statement.span.offset());
            let line = leading.first().map_or_else(
                || self.comments.line_of(statement.span.offset()),
                |comment| comment.line,
            );
            let blank = self.blank_lines(previous_end, line);

            let mut doc = self.statement(statement);
            let next = stmts
                .get(index + 1)
                .map(|next| statement_start_span(next))
                .or_else(|| trailing.map(|expression| expression.span));

            if self.needs_separator(statement, next) {
                doc = concat([doc, text(";")]);
            }

            let doc = self.with_trailing(statement.span, doc);
            let doc = concat([self.comments_after(leading, statement.span.offset()), doc]);

            items.push(Item { blank, doc });
            previous_end = Some(self.statement_end_line(statement));
        }

        if let Some(expression) = trailing {
            let leading = self.comments.take_before(expression.span.offset());
            let line = leading.first().map_or_else(
                || self.comments.line_of(expression.span.offset()),
                |comment| comment.line,
            );
            let blank = self.blank_lines(previous_end, line);

            let mut doc = self.expression(expression, PREC_LOWEST);
            if self.trailing_if_needs_semicolon(expression) {
                doc = concat([doc, text(";")]);
            }
            let doc = self.with_trailing(expression.span, doc);
            let doc = concat([self.comments_after(leading, expression.span.offset()), doc]);

            items.push(Item { blank, doc });
            previous_end = Some(self.span_end_line(expression.span));
        }

        let leftover = self.comments.take_before(span.offset() + span.len());

        if !leftover.is_empty() {
            let line = leftover[0].line;
            let blank = self.blank_lines(previous_end, line);
            items.push(Item {
                blank,
                doc: self.comments_joined(leftover),
            });
        }

        if items.is_empty() {
            return None;
        }

        Some(self.stack(items))
    }

    fn stack(&self, items: Vec<Item>) -> Doc {
        let mut docs = Vec::new();

        for (index, item) in items.into_iter().enumerate() {
            if index > 0 {
                docs.push(hardline());

                for _ in 0..item.blank {
                    docs.push(hardline());
                }
            }

            docs.push(item.doc);
        }

        concat(docs)
    }

    fn blank_lines(&self, previous_end: Option<usize>, line: usize) -> usize {
        previous_end.map_or(0, |end| line.saturating_sub(end + 1))
    }

    fn last_brace_line(&self, span: SourceSpan) -> usize {
        let end = span.offset() + span.len();

        self.source
            .get(..end)
            .and_then(|source| source.rfind('}'))
            .map_or_else(
                || self.span_end_line(span),
                |offset| self.comments.line_of(offset),
            )
    }

    fn statement_end_line(&self, statement: &Statement<'a>) -> usize {
        match &statement.kind {
            StatementKind::ConditionalBlock(block) => match block.else_block {
                Some(else_block) => self.statement_end_line(else_block),
                None if !block.stmts.is_empty() => {
                    self.statement_end_line(block.stmts[block.stmts.len() - 1]) + 1
                }
                None => self.last_brace_line(statement.span),
            },

            _ => self.span_end_line(statement.span),
        }
    }

    fn declaration_end_line(&self, declaration: &Declaration<'a>) -> usize {
        match &declaration.kind {
            DeclarationKind::ConditionalBlock(block) => match block.else_block {
                Some(else_block) => self.declaration_end_line(else_block),
                None if !block.body.is_empty() => {
                    self.declaration_end_line(block.body[block.body.len() - 1]) + 1
                }
                None => self.last_brace_line(declaration.source.span),
            },

            _ => self.span_end_line(declaration.source.span),
        }
    }

    fn statement(&mut self, statement: &Statement<'a>) -> Doc {
        match &statement.kind {
            StatementKind::Let {
                name,
                explicit_type,
                value,
                is_const,
            } => {
                let mut docs = vec![
                    text(if *is_const { "const " } else { "let " }),
                    text(self.name(*name)),
                ];

                if let Some(ty) = explicit_type {
                    docs.push(text(": "));
                    docs.push(self.type_expr(ty));
                }

                if let Some(value) = value {
                    docs.push(text(" = "));
                    docs.push(self.expression(value, PREC_LOWEST));
                }

                docs.push(text(";"));
                concat(docs)
            }

            StatementKind::Assign { object, value } => concat([
                self.expression(object, PREC_LOWEST),
                text(" = "),
                self.expression(value, PREC_LOWEST),
                text(";"),
            ]),

            StatementKind::CompoundAssign { object, value, op } => concat([
                self.expression(object, PREC_LOWEST),
                text(format!(" {op}= ")),
                self.expression(value, PREC_LOWEST),
                text(";"),
            ]),

            StatementKind::Return { value } => match value {
                Some(value) => concat([
                    text("return "),
                    self.expression(value, PREC_LOWEST),
                    text(";"),
                ]),
                None => text("return;"),
            },

            StatementKind::Break { label } => self.loop_control("break", *label),

            StatementKind::Continue { label } => self.loop_control("continue", *label),

            StatementKind::While {
                label,
                condition,
                update,
                block,
                else_block,
            } => {
                let mut docs = vec![
                    self.label(*label),
                    text("while "),
                    self.condition(condition),
                ];

                if let Some(update) = update {
                    docs.push(text(" : ("));
                    docs.push(self.statement_inline(update));
                    docs.push(text(")"));
                }

                let block = self.block_statement(block);
                docs.push(text(" "));
                docs.push(block);
                docs.push(self.else_suffix(*else_block));

                concat(docs)
            }

            StatementKind::For {
                label,
                varname,
                iterator,
                block,
                else_block,
            } => {
                let block = self.block_statement(block);

                concat([
                    self.label(*label),
                    text("for ("),
                    text(self.name(varname.0)),
                    text(" : "),
                    self.expression(iterator, PREC_LOWEST),
                    text(") "),
                    block,
                    self.else_suffix(*else_block),
                ])
            }

            StatementKind::Expr(expression) => self.expression_statement(expression),

            StatementKind::TrailingExpr(expression) => self.expression(expression, PREC_LOWEST),

            StatementKind::FnDecl(declaration) => self.declaration(declaration),

            StatementKind::ConditionalBlock(block) => self.statement_conditional_block(block),
        }
    }

    fn trailing_if_needs_semicolon(&self, expression: &Expression<'a>) -> bool {
        let ExpressionKind::If {
            then_block,
            else_block,
            ..
        } = &expression.kind
        else {
            return false;
        };

        let last = else_block.unwrap_or(then_block);
        if is_block(then_block) || statement_expression(last).is_none() {
            return false;
        }

        let end = expression.span.offset() + expression.span.len();
        let rest = self.source.get(end..).unwrap_or_default();
        if !rest
            .trim_start_matches([' ', '\t', '\r', '\n'])
            .starts_with(';')
        {
            return false;
        }

        let line_start = self.source[..expression.span.offset()]
            .rfind('\n')
            .map_or(0, |index| index + 1);
        self.source[line_start..expression.span.offset()]
            .trim()
            .is_empty()
    }

    fn statement_inline(&mut self, statement: &Statement<'a>) -> Doc {
        match &statement.kind {
            StatementKind::Assign { object, value } => concat([
                self.expression(object, PREC_LOWEST),
                text(" = "),
                self.expression(value, PREC_LOWEST),
            ]),

            StatementKind::CompoundAssign { object, value, op } => concat([
                self.expression(object, PREC_LOWEST),
                text(format!(" {op}= ")),
                self.expression(value, PREC_LOWEST),
            ]),

            _ => self.statement(statement),
        }
    }

    fn needs_separator(&self, statement: &Statement<'a>, next: Option<SourceSpan>) -> bool {
        if !is_block_expr_statement(statement) {
            return false;
        }

        next.is_some_and(|span| {
            matches!(
                self.source.as_bytes().get(span.offset()),
                Some(b'(' | b'[' | b'.' | b'?' | b'*' | b'&' | b'-')
            )
        })
    }

    fn loop_control(&self, keyword: &str, label: Option<Spur>) -> Doc {
        match label {
            Some(label) => concat([
                text(format!("{keyword}: ")),
                text(self.name(label)),
                text(";"),
            ]),
            None => text(format!("{keyword};")),
        }
    }

    fn label(&self, label: Option<Spur>) -> Doc {
        match label {
            Some(label) => concat([text(self.name(label)), text(": ")]),
            None => Doc::Nil,
        }
    }

    fn else_suffix(&mut self, else_block: Option<&Statement<'a>>) -> Doc {
        let else_block = match else_block {
            Some(else_block) => else_block,
            None => return Doc::Nil,
        };

        if let Some(Expression {
            kind: ExpressionKind::Block { .. },
            ..
        }) = statement_expression(else_block)
        {
            return concat([text(" else "), self.block_statement(else_block)]);
        }

        concat([
            hardline(),
            text("else"),
            nest(concat([hardline(), self.statement(else_block)])),
        ])
    }

    fn expression_statement(&mut self, expression: &Expression<'a>) -> Doc {
        match &expression.kind {
            ExpressionKind::If {
                condition,
                then_block,
                else_block,
            } => self.if_statement(condition, then_block, *else_block),

            ExpressionKind::Switch { .. }
            | ExpressionKind::Block { .. }
            | ExpressionKind::ComptimeBlock { .. }
            | ExpressionKind::ConditionalBlock(_) => self.expression(expression, PREC_LOWEST),

            _ => concat([self.expression(expression, PREC_LOWEST), text(";")]),
        }
    }

    fn statement_conditional_block(&mut self, block: &StmtConditionalBlock<'a>) -> Doc {
        let mut items = Vec::new();
        let mut previous_end: Option<usize> = None;

        for statement in block.stmts.iter() {
            let leading = self.comments.take_before(statement.span.offset());
            let line = leading.first().map_or_else(
                || self.comments.line_of(statement.span.offset()),
                |comment| comment.line,
            );
            let blank = self.blank_lines(previous_end, line);
            let doc = self.statement(statement);
            let doc = self.with_trailing(statement.span, doc);

            items.push(Item {
                blank,
                doc: concat([self.comments_after(leading, statement.span.offset()), doc]),
            });
            previous_end = Some(self.statement_end_line(statement));
        }

        let mut docs = vec![
            self.directive(block.directive, block.values),
            text(" "),
            self.body(items),
        ];

        if let Some(else_block) = block.else_block {
            docs.push(text(" else "));

            if let StatementKind::ConditionalBlock(inner) = &else_block.kind {
                if inner.bare_else {
                    let items = self.statement_items(inner.stmts);
                    docs.push(self.body(items));
                } else {
                    docs.push(self.statement_conditional_block(inner));
                }
            } else {
                docs.push(self.statement(else_block));
            }
        }

        concat(docs)
    }

    fn statement_items(&mut self, stmts: &[&'a Statement<'a>]) -> Vec<Item> {
        let mut items = Vec::new();
        let mut previous_end: Option<usize> = None;

        for (index, child) in stmts.iter().enumerate() {
            let leading = self.comments.take_before(child.span.offset());
            let line = leading.first().map_or_else(
                || self.comments.line_of(child.span.offset()),
                |comment| comment.line,
            );
            let blank = self.blank_lines(previous_end, line);
            let mut doc = self.statement(child);

            if self.needs_separator(
                child,
                stmts.get(index + 1).map(|next| statement_start_span(next)),
            ) {
                doc = concat([doc, text(";")]);
            }

            let doc = self.with_trailing(child.span, doc);

            items.push(Item {
                blank,
                doc: concat([self.comments_after(leading, child.span.offset()), doc]),
            });
            previous_end = Some(self.statement_end_line(child));
        }

        items
    }

    fn if_statement(
        &mut self,
        condition: &'a Expression<'a>,
        then_block: &'a Statement<'a>,
        else_block: Option<&'a Statement<'a>>,
    ) -> Doc {
        let then_is_block = is_block(then_block);
        let mut docs = vec![text("if "), self.condition(condition)];

        if then_is_block {
            docs.push(text(" "));
            docs.push(self.block_statement(then_block));
        } else {
            let then_doc = if else_block.is_some() {
                self.statement_as_expression(then_block)
            } else {
                self.statement(then_block)
            };
            docs.push(nest(concat([hardline(), then_doc])));
        }

        if let Some(else_block) = else_block {
            if let Some(else_if) = statement_if(else_block) {
                if then_is_block {
                    docs.push(text(" else "));
                    docs.push(self.if_statement(else_if.0, else_if.1, else_if.2));
                } else {
                    docs.push(hardline());
                    docs.push(text("else "));
                    docs.push(self.if_statement(else_if.0, else_if.1, else_if.2));
                }
            } else if is_block(else_block) {
                if then_is_block {
                    docs.push(text(" else "));
                    docs.push(self.block_statement(else_block));
                } else {
                    docs.push(hardline());
                    docs.push(text("else "));
                    docs.push(self.block_statement(else_block));
                }
            } else {
                docs.push(hardline());
                docs.push(text("else"));
                docs.push(nest(concat([hardline(), self.statement(else_block)])));
            }
        }

        concat(docs)
    }

    fn condition(&mut self, expression: &Expression<'a>) -> Doc {
        group(concat([
            text("("),
            nest(concat([softline(), self.binary_expression(expression, 0)])),
            softline(),
            text(")"),
        ]))
    }

    fn if_expression_is_multiline(
        &self,
        condition: &Expression<'a>,
        then_block: &Statement<'a>,
        else_block: Option<&Statement<'a>>,
    ) -> bool {
        let start = self.comments.line_of(condition.span.offset());
        let last = else_block.unwrap_or(then_block);
        let end = last.span.offset() + last.span.len();
        self.comments.line_of(end.saturating_sub(1)) > start
    }

    fn if_expression(
        &mut self,
        condition: &'a Expression<'a>,
        then_block: &'a Statement<'a>,
        else_block: Option<&'a Statement<'a>>,
    ) -> Doc {
        let then_is_block = is_block(then_block);
        let else_is_block = else_block.is_some_and(is_block)
            || else_block.is_some_and(|block| statement_if(block).is_some());

        if !then_is_block && !else_is_block {
            let multiline = self.if_expression_is_multiline(condition, then_block, else_block);
            let separator = || if multiline { hardline() } else { line() };
            let mut docs = vec![
                text("if "),
                self.condition(condition),
                nest(concat([
                    separator(),
                    self.statement_as_expression(then_block),
                ])),
            ];

            if let Some(else_block) = else_block {
                docs.push(separator());
                docs.push(text("else"));
                docs.push(nest(concat([
                    separator(),
                    self.statement_as_expression(else_block),
                ])));
            }

            return group(concat(docs));
        }

        let mut docs = vec![text("if "), self.condition(condition)];

        if then_is_block {
            docs.push(text(" "));
            docs.push(self.block_statement(then_block));
        } else {
            docs.push(nest(concat([
                hardline(),
                self.statement_as_expression(then_block),
            ])));
        }

        if let Some(else_block) = else_block {
            if let Some(else_if) = statement_if(else_block) {
                if then_is_block {
                    docs.push(text(" else "));
                    docs.push(self.if_expression(else_if.0, else_if.1, else_if.2));
                } else {
                    docs.push(hardline());
                    docs.push(text("else "));
                    docs.push(self.if_expression(else_if.0, else_if.1, else_if.2));
                }
            } else if is_block(else_block) {
                if then_is_block {
                    docs.push(text(" else "));
                    docs.push(self.block_statement(else_block));
                } else {
                    docs.push(hardline());
                    docs.push(text("else "));
                    docs.push(self.block_statement(else_block));
                }
            } else {
                docs.push(hardline());
                docs.push(text("else"));
                docs.push(nest(concat([
                    hardline(),
                    self.statement_as_expression(else_block),
                ])));
            }
        }

        concat(docs)
    }

    fn statement_as_expression(&mut self, statement: &'a Statement<'a>) -> Doc {
        match statement_expression(statement) {
            Some(expression) => self.expression(expression, PREC_LOWEST),
            None => self.statement(statement),
        }
    }

    fn expression(&mut self, expression: &Expression<'a>, min_prec: u8) -> Doc {
        let precedence = expression_precedence(expression);
        let doc = self.expression_inner(expression);

        if precedence < min_prec {
            concat([text("("), doc, text(")")])
        } else {
            doc
        }
    }

    fn expression_inner(&mut self, expression: &Expression<'a>) -> Doc {
        match &expression.kind {
            ExpressionKind::Literal(literal) => self.literal(literal, expression.span),

            ExpressionKind::Ident { name, generic_args } => {
                let mut docs = vec![text(self.name(*name))];

                if let Some(args) = generic_args
                    && !args.is_empty()
                {
                    docs.push(concat([text("#"), self.type_args(args)]));
                }

                concat(docs)
            }

            ExpressionKind::AnonymousEnumVariant { name } => {
                concat([text("."), text(self.name(*name))])
            }

            ExpressionKind::Binary { .. } => self.binary_expression(expression, 1),

            ExpressionKind::Unary { expr, op } => {
                concat([text(unary_op(*op)), self.expression(expr, PREC_UNARY)])
            }

            ExpressionKind::Call { .. }
            | ExpressionKind::FieldAccess { .. }
            | ExpressionKind::SliceAccess { .. }
            | ExpressionKind::Try { .. } => self.postfix(expression),

            ExpressionKind::MacroCall { name, args } => {
                let mut docs = vec![text(format!("@{}", self.name(name.0)))];
                let had_parens = expression.span.offset() + expression.span.len()
                    > name.1.offset() + name.1.len();

                if had_parens || !args.is_empty() {
                    let items = args
                        .iter()
                        .map(|arg| (arg.span, self.expression(arg, PREC_LOWEST)))
                        .collect::<Vec<_>>();
                    let force = items.last().is_some_and(|(span, _)| {
                        self.trailing_comma_after(span.offset() + span.len())
                    });
                    docs.push(self.delimited("(", ")", Pad::None, items, force));
                }

                concat(docs)
            }

            ExpressionKind::If {
                condition,
                then_block,
                else_block,
            } => self.if_expression(condition, then_block, *else_block),

            ExpressionKind::Switch { object, arms } => {
                let mut items = Vec::new();
                let mut previous_end: Option<usize> = None;

                for arm in arms.iter() {
                    let offset = arm.body.span.offset();
                    let leading = self.comments.take_before(offset);
                    let line = leading
                        .first()
                        .map_or_else(|| self.comments.line_of(offset), |comment| comment.line);
                    let blank = self.blank_lines(previous_end, line);
                    let doc = self.arm(arm);
                    let doc = self.with_trailing(arm.body.span, doc);

                    items.push(Item {
                        blank,
                        doc: concat([self.comments_after(leading, offset), doc]),
                    });
                    previous_end = Some(self.span_end_line(arm.body.span));
                }

                let leftover = self
                    .comments
                    .take_before(expression.span.offset() + expression.span.len());

                if !leftover.is_empty() {
                    let line = leftover[0].line;
                    let blank = self.blank_lines(previous_end, line);
                    items.push(Item {
                        blank,
                        doc: self.comments_joined(leftover),
                    });
                }

                concat([
                    text("switch "),
                    self.condition(object),
                    text(" "),
                    self.body(items),
                ])
            }

            ExpressionKind::StructInit { ty, fields } => {
                let fields = match fields {
                    Some(fields) => {
                        let items = fields
                            .iter()
                            .map(|field| (field.span, self.field_init(field)))
                            .collect::<Vec<_>>();
                        let force = items.last().is_some_and(|(span, _)| {
                            self.trailing_comma_after(span.offset() + span.len())
                        });
                        self.delimited("{", "}", Pad::Space, items, force)
                    }

                    None => text("{}"),
                };

                concat([self.expression(ty, PREC_POSTFIX), text(" "), fields])
            }

            ExpressionKind::AnonymousStructInit { fields } => {
                let items = fields
                    .iter()
                    .map(|field| (field.span, self.field_init(field)))
                    .collect::<Vec<_>>();
                let force = items
                    .last()
                    .is_some_and(|(span, _)| self.trailing_comma_after(span.offset() + span.len()));

                concat([
                    text("."),
                    self.delimited("{", "}", Pad::Space, items, force),
                ])
            }

            ExpressionKind::ArrayInit { elements } => {
                let items = elements
                    .iter()
                    .map(|element| (element.span, self.expression(element, PREC_LOWEST)))
                    .collect::<Vec<_>>();
                let force = items
                    .last()
                    .is_some_and(|(span, _)| self.trailing_comma_after(span.offset() + span.len()));

                self.delimited("{", "}", Pad::None, items, force)
            }

            ExpressionKind::ArrayRepeatInit { element, len } => group(concat([
                text("{"),
                nest(concat([
                    softline(),
                    self.expression(element, PREC_LOWEST),
                    text("; "),
                    self.expression(len, PREC_LOWEST),
                ])),
                softline(),
                text("}"),
            ])),

            ExpressionKind::Block { stmts, trailing } => {
                self.statement_body(stmts, *trailing, expression.span)
            }

            ExpressionKind::Closure {
                params,
                return_type,
                body,
            } => {
                let items = params
                    .iter()
                    .map(|param| (param.span, self.closure_param(param)))
                    .collect::<Vec<_>>();

                let mut docs = vec![self.delimited("|", "|", Pad::None, items, false)];

                if let Some(return_type) = return_type {
                    docs.push(text(" -> "));
                    docs.push(self.type_expr(return_type));
                }

                let body_is_block = is_block(body);

                if body_is_block {
                    docs.push(text(" "));
                    docs.push(self.block_statement(body));
                } else if let Some(expression) = statement_expression(body)
                    && stmts_empty(expression)
                {
                    docs.push(text(" "));
                    docs.push(self.expression(expression, PREC_LOWEST));
                } else {
                    docs.push(text(" "));
                    docs.push(self.statement(body));
                }

                concat(docs)
            }

            ExpressionKind::Type(ty) => self.type_expr(ty),

            ExpressionKind::Decl(declaration) => self.declaration(declaration),

            ExpressionKind::TargetVar(kind) => {
                let name = match kind {
                    TargetVarKind::Os => "os",
                    TargetVarKind::Arch => "arch",
                    TargetVarKind::Env => "env",
                    TargetVarKind::Target => "target",
                    TargetVarKind::Family => "family",
                    TargetVarKind::Debug => "debug",
                    TargetVarKind::Release => "release",
                };

                text(format!("@var[{name}]"))
            }

            ExpressionKind::ConditionalBlock(block) => self.expression_conditional_block(block),

            ExpressionKind::Range {
                start,
                end,
                inclusive,
            } => {
                let operator = if *inclusive { "..=" } else { ".." };
                let mut docs = Vec::new();

                if let Some(start) = start {
                    docs.push(self.expression(start, PREC_RANGE));
                }

                docs.push(text(operator));

                if let Some(end) = end {
                    docs.push(self.expression(end, PREC_RANGE + 1));
                }

                concat(docs)
            }

            ExpressionKind::Splice { expr } => {
                concat([text("$("), self.expression(expr, PREC_LOWEST), text(")")])
            }

            ExpressionKind::ComptimeBlock { stmts, trailing } => concat([
                text("comptime "),
                self.statement_body(stmts, *trailing, expression.span),
            ]),
        }
    }

    fn expression_conditional_block(&mut self, block: &ExprConditionalBlock<'a>) -> Doc {
        let mut docs = vec![
            self.directive(block.directive, block.values),
            text(" "),
            self.expression(block.body, PREC_LOWEST),
        ];

        if let Some(else_block) = block.else_block {
            docs.push(text(" else "));

            if let ExpressionKind::ConditionalBlock(inner) = &else_block.kind {
                if inner.bare_else {
                    docs.push(self.expression(inner.body, PREC_LOWEST));
                } else {
                    docs.push(self.expression_conditional_block(inner));
                }
            } else {
                docs.push(self.expression(else_block, PREC_LOWEST));
            }
        }

        concat(docs)
    }

    fn arm(&mut self, arm: &Arm<'a>) -> Doc {
        let mut docs = vec![self.pattern(&arm.pattern)];

        if let Some(guard) = arm.guard {
            docs.push(text(" if "));
            docs.push(self.condition(guard));
        }

        docs.push(text(" => "));

        match &arm.body.kind {
            ExpressionKind::Block { stmts, trailing } => {
                docs.push(self.statement_body(stmts, *trailing, arm.body.span));
            }

            _ => docs.push(self.expression(arm.body, PREC_LOWEST)),
        }

        docs.push(text(","));
        concat(docs)
    }

    fn pattern(&mut self, pattern: &Pattern<'a>) -> Doc {
        match pattern {
            Pattern::Literal(literal) => text(self.literal_text(literal)),
            Pattern::Named { name, .. } => text(self.name(*name)),
            Pattern::EnumVariant {
                variant,
                binding,
                is_ref,
                ..
            } => {
                let mut docs = vec![text("."), text(self.name(*variant))];

                if let Some((binding, _)) = binding {
                    docs.push(text("("));

                    if *is_ref {
                        docs.push(text("&"));
                    }

                    docs.push(text(self.name(*binding)));
                    docs.push(text(")"));
                }

                concat(docs)
            }
            Pattern::Range {
                start,
                end,
                inclusive,
            } => {
                let operator = if *inclusive { "..=" } else { ".." };
                let mut docs = Vec::new();

                if let Some(start) = start {
                    docs.push(text(self.literal_text(start)));
                }

                docs.push(text(operator));

                if let Some(end) = end {
                    docs.push(text(self.literal_text(end)));
                }

                concat(docs)
            }
            Pattern::Or(patterns) => join(
                patterns
                    .iter()
                    .map(|pattern| self.pattern(pattern))
                    .collect(),
                text(" | "),
            ),
            Pattern::Wildcard => text("_"),
        }
    }

    fn binary_expression(&mut self, expression: &Expression<'a>, indent: usize) -> Doc {
        let level = expression_precedence(expression);
        let mut operands = Vec::new();
        let mut operators: Vec<BinaryOp> = Vec::new();

        self.collect_binary(expression, level, &mut operands, &mut operators);

        let mut tail = Vec::new();
        let first = operands.first().cloned().unwrap_or(Doc::Nil);
        let rest = operands.split_off(1);

        for (operator, operand) in operators.into_iter().zip(rest) {
            tail.push(line());
            tail.push(text(format!("{operator} ")));
            tail.push(operand);
        }

        let tail = concat(tail);

        group(concat([first, if indent == 0 { tail } else { nest(tail) }]))
    }

    fn collect_binary(
        &mut self,
        expression: &Expression<'a>,
        level: u8,
        operands: &mut Vec<Doc>,
        operators: &mut Vec<BinaryOp>,
    ) {
        if let ExpressionKind::Binary { lhs, rhs, op } = &expression.kind
            && expression_precedence(expression) == level
        {
            self.collect_binary(lhs, level, operands, operators);
            operators.push(*op);
            operands.push(self.expression(rhs, level + 1));
            return;
        }

        operands.push(self.expression(expression, level));
    }

    fn postfix(&mut self, expression: &Expression<'a>) -> Doc {
        let mut ops: Vec<PostfixOp<'a>> = Vec::new();
        let mut base = expression;

        loop {
            match &base.kind {
                ExpressionKind::Call { callee, args } => {
                    ops.push(PostfixOp::Call(args));
                    base = callee;
                }

                ExpressionKind::FieldAccess { object, field } => {
                    ops.push(PostfixOp::Field(field));
                    base = object;
                }

                ExpressionKind::SliceAccess { object, index } => {
                    ops.push(PostfixOp::Index(index));
                    base = object;
                }

                ExpressionKind::Try { expr } => {
                    ops.push(PostfixOp::Try);
                    base = expr;
                }

                _ => break,
            }
        }

        ops.reverse();

        let base = self.expression(base, PREC_POSTFIX);
        let chain = ops
            .iter()
            .filter(|op| !matches!(op, PostfixOp::Field(_)))
            .count()
            > 1;
        let mut docs = Vec::new();

        for op in ops {
            docs.push(self.postfix_op(op));
        }

        if !chain {
            return concat(std::iter::once(base).chain(docs));
        }

        let mut tail = Vec::new();

        for op in docs {
            tail.push(softline());
            tail.push(op);
        }

        group(concat([base, nest(concat(tail))]))
    }

    fn postfix_op(&mut self, op: PostfixOp<'a>) -> Doc {
        match op {
            PostfixOp::Call(args) => {
                let items = args
                    .iter()
                    .map(|arg| (arg.span, self.expression(arg, PREC_LOWEST)))
                    .collect::<Vec<_>>();
                let force = items
                    .last()
                    .is_some_and(|(span, _)| self.trailing_comma_after(span.offset() + span.len()));

                self.delimited("(", ")", Pad::None, items, force)
            }

            PostfixOp::Field(field) => match &field.kind {
                ExpressionKind::Ident { name, generic_args } => {
                    let mut docs = vec![text("."), text(self.name(*name))];

                    if let Some(args) = generic_args
                        && !args.is_empty()
                    {
                        docs.push(concat([text("#"), self.type_args(args)]));
                    }

                    concat(docs)
                }

                _ => concat([text("."), self.expression(field, PREC_POSTFIX)]),
            },

            PostfixOp::Index(index) => {
                concat([text("["), self.expression(index, PREC_LOWEST), text("]")])
            }

            PostfixOp::Try => text("?"),
        }
    }

    fn closure_param(&mut self, param: &zeen_ast::declarations::ClosureParam<'a>) -> Doc {
        let mut docs = vec![match param.name {
            Some(name) => text(self.name(name)),
            None => text("_"),
        }];

        if let Some(ty) = param.ty {
            docs.push(text(": "));
            docs.push(self.type_expr(ty));
        }

        concat(docs)
    }

    fn field_init(&mut self, field: &FieldInit<'a>) -> Doc {
        concat([
            text(format!(".{} = ", self.name(field.name))),
            self.expression(field.value, PREC_LOWEST),
        ])
    }

    fn literal(&mut self, literal: &Literal, span: SourceSpan) -> Doc {
        match literal {
            Literal::Bool(value) => text(if *value { "true" } else { "false" }),
            Literal::Null => text("nullptr"),
            Literal::String(_) => exempt(self.slice(span).to_string()),
            _ => text(self.slice(span).to_string()),
        }
    }

    fn type_expr(&mut self, ty: &TypeExpr<'a>) -> Doc {
        match &ty.kind {
            TypeKind::Builtin(builtin) => text(builtin.to_string()),
            TypeKind::SelfType => text("self"),
            TypeKind::SelfAlias => text("Self"),
            TypeKind::VaArgs => text("..."),

            TypeKind::Named { name, generic_args } => {
                let mut docs = vec![text(self.name(*name))];

                if let Some(args) = generic_args {
                    docs.push(self.type_args(args));
                }

                concat(docs)
            }

            TypeKind::Associated { base, name } => {
                concat([self.type_expr(base), text("."), text(self.name(name.0))])
            }

            TypeKind::Const(inner) => concat([text("const "), self.type_expr(inner)]),

            TypeKind::TypeOf(expression) => {
                concat([text("typeof "), self.expression(expression, PREC_LOWEST)])
            }

            TypeKind::Splice(expression) => concat([
                text("$("),
                self.expression(expression, PREC_LOWEST),
                text(")"),
            ]),

            TypeKind::ComptimeCall(expression) => self.expression(expression, PREC_POSTFIX),

            TypeKind::SinglePointer(inner) => concat([text("*"), self.type_expr(inner)]),

            TypeKind::ManyPointer(inner) => concat([text("[*]"), self.type_expr(inner)]),

            TypeKind::Array { element, len } => {
                let mut docs = vec![text("[")];

                if let Some(len) = len {
                    docs.push(self.expression(len, PREC_LOWEST));
                }

                docs.push(text("]"));
                docs.push(self.type_expr(element));

                concat(docs)
            }

            TypeKind::ConstValue(expression) => self.expression(expression, PREC_LOWEST),

            TypeKind::Fn {
                params,
                generic_args,
                ret,
            } => {
                let generics = match generic_args {
                    Some(generics) if !generics.is_empty() => self.generics(Some(generics)),
                    _ => Doc::Nil,
                };

                let items = params
                    .iter()
                    .map(|param| (param.span, self.type_expr(param)))
                    .collect::<Vec<_>>();

                concat([
                    text("fn"),
                    generics,
                    self.delimited("(", ")", Pad::None, items, false),
                    text(" "),
                    self.type_expr(ret),
                ])
            }

            TypeKind::FatFn { params, ret, once } => {
                let items = params
                    .iter()
                    .map(|param| (param.span, self.type_expr(param)))
                    .collect::<Vec<_>>();

                concat([
                    text(if *once { "FnOnce" } else { "Fn" }),
                    self.delimited("(", ")", Pad::None, items, false),
                    text(" "),
                    self.type_expr(ret),
                ])
            }
        }
    }

    fn type_args(&mut self, args: &[&TypeExpr<'a>]) -> Doc {
        if args.is_empty() {
            return Doc::Nil;
        }

        let items = args
            .iter()
            .map(|arg| (arg.span, self.type_expr(arg)))
            .collect::<Vec<_>>();
        let force = items
            .last()
            .is_some_and(|(span, _)| self.trailing_comma_after(span.offset() + span.len()));

        self.delimited("[", "]", Pad::None, items, force)
    }

    fn delimited(
        &mut self,
        open: &str,
        close: &str,
        pad: Pad,
        items: Vec<(SourceSpan, Doc)>,
        force: bool,
    ) -> Doc {
        if items.is_empty() {
            return text(format!("{open}{close}"));
        }

        let mut force = force;
        let mut docs = Vec::new();

        for (span, doc) in items {
            let leading = self.comments.take_before(span.offset());

            if !leading.is_empty() {
                force = true;
            }

            let mut item = self.with_trailing(span, doc);

            if let Some(trailing) = self.comments.take_trailing(self.span_end_line(span)) {
                item = concat([item, text(format!("  {trailing}"))]);
                force = true;
            }

            docs.push(concat([self.comments_after(leading, span.offset()), item]));
        }

        let content = join(docs, concat([text(","), line()]));
        let content = concat([
            content,
            if_break(text(","), Doc::Nil),
            if force { break_parent() } else { Doc::Nil },
        ]);
        let (opening, closing) = match pad {
            Pad::Space => (line(), line()),
            Pad::None => (softline(), softline()),
        };

        group(concat([
            text(open),
            nest(concat([opening, content])),
            closing,
            text(close),
        ]))
    }

    fn comments_after(&self, comments: Vec<Comment>, item_offset: usize) -> Doc {
        let mut docs = Vec::new();
        let mut previous: Option<usize> = None;
        let mut doc_comment = false;

        for comment in comments {
            if let Some(line) = previous {
                for _ in 0..line_gap(line, comment.line) {
                    docs.push(hardline());
                }
            }

            doc_comment = comment.text.starts_with("///");
            docs.push(text(comment.text));
            docs.push(hardline());
            previous = Some(comment.line);
        }

        if let Some(line) = previous
            && !doc_comment
        {
            for _ in 0..line_gap(line, self.comments.line_of(item_offset)) {
                docs.push(hardline());
            }
        }

        concat(docs)
    }

    fn comments_joined(&self, comments: Vec<Comment>) -> Doc {
        let mut docs = Vec::new();
        let mut previous: Option<usize> = None;

        for comment in comments {
            if let Some(line) = previous {
                docs.push(hardline());

                for _ in 0..line_gap(line, comment.line) {
                    docs.push(hardline());
                }
            }

            docs.push(text(comment.text));
            previous = Some(comment.line);
        }

        concat(docs)
    }

    fn with_trailing(&mut self, span: SourceSpan, doc: Doc) -> Doc {
        match self.comments.take_trailing(self.span_end_line(span)) {
            Some(comment) => concat([doc, text(format!("  {comment}")), break_parent()]),
            None => doc,
        }
    }

    fn span_end_line(&self, span: SourceSpan) -> usize {
        let end = (span.offset() + span.len()).max(span.offset() + 1);
        self.comments.line_of(end - 1)
    }

    fn trailing_comma_after(&self, offset: usize) -> bool {
        let mut rest = self.source.get(offset..).unwrap_or_default();
        rest = rest.trim_start();

        if let Some(stripped) = rest.strip_prefix("//") {
            rest = stripped.split_once('\n').map_or("", |(_, tail)| tail);
            rest = rest.trim_start();
        } else if let Some(stripped) = rest.strip_prefix("/*")
            && let Some((_, tail)) = stripped.split_once("*/")
        {
            rest = tail.trim_start();
        }

        rest.starts_with(',')
    }

    fn slice(&self, span: SourceSpan) -> &str {
        self.source
            .get(span.offset()..span.offset() + span.len())
            .unwrap_or_default()
    }

    fn literal_text(&self, literal: &Literal) -> String {
        match literal {
            Literal::Int(value) => value.to_string(),
            Literal::Float(value) => {
                let mut text = value.to_string();

                if !text.contains('.') && !text.contains('e') && !text.contains('E') {
                    text.push_str(".0");
                }

                text
            }
            Literal::Char(value) => char_literal(*value, false),
            Literal::ByteChar(value) => char_literal(*value, true),
            Literal::Bool(value) => (if *value { "true" } else { "false" }).to_string(),
            Literal::String(value) => format!("{:?}", self.name(*value)),
            Literal::Null => "nullptr".to_string(),
        }
    }

    fn type_span(&self, variant: &zeen_ast::declarations::EnumVariant<'a>) -> SourceSpan {
        match &variant.payload {
            Some(EnumVariantPayload::Single(ty)) => merge_span(variant.span, ty.span),
            Some(EnumVariantPayload::Anonymous(fields)) => {
                fields.last().map_or(variant.span, |field| {
                    merge_span(variant.span, field.ty.span)
                })
            }
            None => variant.span,
        }
    }
}

fn char_literal(value: char, byte: bool) -> String {
    let code = value as u32;

    let body = match value {
        '\0' => "\\0".to_string(),
        '\x07' => "\\a".to_string(),
        '\x08' => "\\b".to_string(),
        '\x1b' => "\\e".to_string(),
        '\x0c' => "\\f".to_string(),
        '\n' => "\\n".to_string(),
        '\r' => "\\r".to_string(),
        '\t' => "\\t".to_string(),
        '\x0b' => "\\v".to_string(),
        '\\' => "\\\\".to_string(),
        '\'' => "\\'".to_string(),
        _ if byte && code > 0x7e => format!("\\x{code:02x}"),
        _ if value.is_control() => format!("\\u{{{code:x}}}"),
        _ => value.to_string(),
    };

    let prefix = if byte { "b" } else { "" };

    format!("{prefix}'{body}'")
}

fn line_gap(previous: usize, line: usize) -> usize {
    line.saturating_sub(previous + 1)
}

fn merge_span(left: SourceSpan, right: SourceSpan) -> SourceSpan {
    let start = left.offset().min(right.offset());
    let end = (left.offset() + left.len()).max(right.offset() + right.len());
    SourceSpan::new(start.into(), end - start)
}

enum PostfixOp<'a> {
    Call(&'a [&'a Expression<'a>]),
    Field(&'a Expression<'a>),
    Index(&'a Expression<'a>),
    Try,
}

fn params_force(body: &Option<&Statement>, return_type: Option<&TypeExpr>) -> bool {
    let _ = (body, return_type);
    false
}

fn block_span(stmts: &[&Statement]) -> SourceSpan {
    stmts
        .first()
        .map_or_else(|| SourceSpan::new(0.into(), 0), |stmt| stmt.span)
}

fn statement_expression<'a>(statement: &'a Statement<'a>) -> Option<&'a Expression<'a>> {
    match &statement.kind {
        StatementKind::Expr(expression) | StatementKind::TrailingExpr(expression) => {
            Some(expression)
        }
        _ => None,
    }
}

fn statement_if<'a>(
    statement: &'a Statement<'a>,
) -> Option<(
    &'a Expression<'a>,
    &'a Statement<'a>,
    Option<&'a Statement<'a>>,
)> {
    match &statement.kind {
        StatementKind::Expr(Expression {
            kind:
                ExpressionKind::If {
                    condition,
                    then_block,
                    else_block,
                },
            ..
        })
        | StatementKind::TrailingExpr(Expression {
            kind:
                ExpressionKind::If {
                    condition,
                    then_block,
                    else_block,
                },
            ..
        }) => Some((condition, then_block, *else_block)),
        _ => None,
    }
}

fn statement_start_span(statement: &Statement) -> SourceSpan {
    match &statement.kind {
        StatementKind::Assign { object, .. } | StatementKind::CompoundAssign { object, .. } => {
            object.span
        }

        _ => statement.span,
    }
}

fn is_block(statement: &Statement) -> bool {
    matches!(
        statement_expression(statement).map(|expression| &expression.kind),
        Some(ExpressionKind::Block { .. })
    )
}

fn is_block_expr_statement(statement: &Statement) -> bool {
    matches!(
        statement_expression(statement).map(|expression| &expression.kind),
        Some(
            ExpressionKind::If { .. }
                | ExpressionKind::Switch { .. }
                | ExpressionKind::Block { .. }
                | ExpressionKind::ComptimeBlock { .. }
        )
    )
}

fn stmts_empty(expression: &Expression) -> bool {
    matches!(&expression.kind, ExpressionKind::Block { stmts, .. } if stmts.is_empty())
}

fn expression_precedence(expression: &Expression) -> u8 {
    match &expression.kind {
        ExpressionKind::Binary { op, .. } => binary_level(*op),
        ExpressionKind::Unary { .. } => PREC_UNARY,
        ExpressionKind::Call { .. }
        | ExpressionKind::FieldAccess { .. }
        | ExpressionKind::SliceAccess { .. }
        | ExpressionKind::Try { .. }
        | ExpressionKind::StructInit { .. }
        | ExpressionKind::AnonymousStructInit { .. }
        | ExpressionKind::ArrayInit { .. }
        | ExpressionKind::ArrayRepeatInit { .. } => PREC_POSTFIX,
        ExpressionKind::Range { .. } => PREC_RANGE,
        ExpressionKind::Literal(_)
        | ExpressionKind::Ident { .. }
        | ExpressionKind::AnonymousEnumVariant { .. }
        | ExpressionKind::MacroCall { .. }
        | ExpressionKind::Type(_)
        | ExpressionKind::TargetVar(_)
        | ExpressionKind::Splice { .. } => 14,
        _ => PREC_LOWEST,
    }
}

fn binary_level(op: BinaryOp) -> u8 {
    match op {
        BinaryOp::LogicalOr => 2,
        BinaryOp::LogicalAnd => 3,
        BinaryOp::BitOr => 4,
        BinaryOp::BitXor => 5,
        BinaryOp::BitAnd => 6,
        BinaryOp::Eq | BinaryOp::Ne => 7,
        BinaryOp::Lt | BinaryOp::Gt | BinaryOp::Le | BinaryOp::Ge => 8,
        BinaryOp::Shl | BinaryOp::Shr => 9,
        BinaryOp::Add | BinaryOp::Sub => 10,
        BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => 11,
    }
}

fn unary_op(op: UnaryOp) -> &'static str {
    match op {
        UnaryOp::Neg => "-",
        UnaryOp::Not => "!",
        UnaryOp::BitNot => "~",
        UnaryOp::Deref => "*",
        UnaryOp::AddrOf => "&",
        UnaryOp::AddrOfConst => "&const ",
    }
}

fn const_type_name(const_type: ConstParamType) -> &'static str {
    match const_type {
        ConstParamType::UInt => "comptime_uint",
        ConstParamType::Int => "comptime_int",
        ConstParamType::Bool => "comptime_bool",
        ConstParamType::Char => "comptime_char",
    }
}

fn compare_paths(left: &str, right: &str) -> std::cmp::Ordering {
    let mut left = left.chars().peekable();
    let mut right = right.chars().peekable();

    loop {
        match (left.peek().copied(), right.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(a), Some(b)) => {
                if a.is_ascii_digit() && b.is_ascii_digit() {
                    let a_number = take_number(&mut left);
                    let b_number = take_number(&mut right);

                    match a_number.cmp(&b_number) {
                        std::cmp::Ordering::Equal => continue,
                        ordering => return ordering,
                    }
                }

                left.next();
                right.next();

                match a.cmp(&b) {
                    std::cmp::Ordering::Equal => continue,
                    ordering => return ordering,
                }
            }
        }
    }
}

fn take_number(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> u64 {
    let mut value = 0u64;

    while let Some(digit) = chars.peek().copied() {
        if !digit.is_ascii_digit() {
            break;
        }

        value = value
            .saturating_mul(10)
            .saturating_add(digit as u64 - '0' as u64);
        chars.next();
    }

    value
}
