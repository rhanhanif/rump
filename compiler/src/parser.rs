use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};
use crate::lexer::{Token, TokenKind};

pub struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    pub fn parse_program(mut self) -> Result<Program, Vec<Diagnostic>> {
        let mut errors = Vec::new();
        let mut module = None;
        let mut uses = Vec::new();
        let mut items = Vec::new();

        self.skip_newlines();

        if self.check(&TokenKind::Mod) {
            match self.parse_module_decl() {
                Ok(m) => module = Some(m),
                Err(e) => {
                    errors.push(e);
                    self.synchronize();
                }
            }
            self.consume_terminators();
        }

        while self.check(&TokenKind::Use) {
            match self.parse_use_decl() {
                Ok(u) => uses.push(u),
                Err(e) => {
                    errors.push(e);
                    self.synchronize();
                }
            }
            self.consume_terminators();
        }

        while !self.is_eof() {
            self.skip_newlines();
            if self.is_eof() {
                break;
            }
            match self.parse_item() {
                Ok(item) => items.push(item),
                Err(e) => {
                    errors.push(e);
                    self.synchronize();
                }
            }
            self.consume_terminators();
        }

        if errors.is_empty() {
            Ok(Program { module, uses, items })
        } else {
            Err(errors)
        }
    }

    fn parse_module_decl(&mut self) -> Result<ModuleDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Mod, "E1001", "expected 'mod'")?;
        let path = self.parse_path("E1002", "expected module path")?;
        let span = self.span_from(start.span, self.prev_span());
        Ok(ModuleDecl { path, span })
    }

    fn parse_use_decl(&mut self) -> Result<UseDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Use, "E1003", "expected 'use'")?;
        let path = self.parse_path("E1004", "expected use path")?;
        let span = self.span_from(start.span, self.prev_span());
        Ok(UseDecl { path, span })
    }

    fn parse_item(&mut self) -> Result<Item, Diagnostic> {
        let is_pub = self.eat(&TokenKind::Pub);
        let is_unsafe = self.eat(&TokenKind::Unsafe);

        match self.peek_kind() {
            TokenKind::Fn => {
                let func = self.parse_fn_decl(is_pub, is_unsafe)?;
                Ok(Item::Function(func))
            }
            TokenKind::Type if !is_unsafe => {
                let decl = self.parse_type_decl(is_pub)?;
                Ok(Item::Type(decl))
            }
            TokenKind::Enum if !is_unsafe => {
                let decl = self.parse_enum_decl(is_pub)?;
                Ok(Item::Enum(decl))
            }
            TokenKind::Const if !is_unsafe => {
                let decl = self.parse_const_decl(is_pub)?;
                Ok(Item::Const(decl))
            }
            _ => {
                let tok = self.peek().clone();
                let msg = if is_pub || is_unsafe {
                    "expected item declaration after modifier"
                } else {
                    "expected a top-level declaration (fn, type, enum, const)"
                };
                Err(Diagnostic::error("E1005", msg, tok.span))
            }
        }
    }

    fn parse_fn_decl(&mut self, is_pub: bool, is_unsafe: bool) -> Result<FnDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Fn, "E1006", "expected 'fn'")?;
        let name = self.expect_ident("E1007", "expected function name")?;

        self.expect(&TokenKind::LParen, "E1008", "expected '(' after function name")?;
        let mut params = Vec::new();
        self.skip_newlines();
        if !self.check(&TokenKind::RParen) {
            loop {
                self.skip_newlines();
                let param_name = self.expect_ident("E1009", "expected parameter name")?;
                self.expect(&TokenKind::Colon, "E1010", "expected ':' after parameter name")?;
                let ty = self.parse_type_ref()?;
                let pspan = param_name.1;
                let plen = param_name.2;
                params.push(Param {
                    name: param_name.0,
                    ty,
                    span: Span::new(pspan.line, pspan.col, plen.max(1)),
                });
                self.skip_newlines();
                if self.eat(&TokenKind::Comma) {
                    self.skip_newlines();
                    if self.check(&TokenKind::RParen) {
                        break;
                    }
                    continue;
                }
                break;
            }
        }
        self.expect(&TokenKind::RParen, "E1011", "expected ')' after parameters")?;

        let return_type = if self.eat(&TokenKind::Arrow) {
            Some(self.parse_type_ref()?)
        } else {
            None
        };

        let body = self.parse_block()?;
        let span = self.span_from(start.span, body.span);

        Ok(FnDecl {
            is_pub,
            is_unsafe,
            name: name.0,
            params,
            return_type,
            body,
            span,
        })
    }

    fn parse_type_decl(&mut self, is_pub: bool) -> Result<TypeDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Type, "E1012", "expected 'type'")?;
        let name = self.expect_ident("E1013", "expected type name")?;
        self.expect(&TokenKind::LBrace, "E1014", "expected '{' for type declaration")?;
        self.skip_newlines();

        let mut fields = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            let field_pub = self.eat(&TokenKind::Pub);
            let field_name = self.expect_ident("E1015", "expected field name")?;
            self.expect(&TokenKind::Colon, "E1016", "expected ':' after field name")?;
            let ty = self.parse_type_ref()?;
            let fspan = field_name.1;
            let flen = field_name.2;
            fields.push(FieldDecl {
                is_pub: field_pub,
                name: field_name.0,
                ty,
                span: Span::new(fspan.line, fspan.col, flen.max(1)),
            });
            self.consume_terminators();
            self.skip_newlines();
        }

        let end = self.expect(&TokenKind::RBrace, "E1017", "expected '}' to close type declaration")?;
        Ok(TypeDecl {
            is_pub,
            name: name.0,
            fields,
            span: self.span_from(start.span, end.span),
        })
    }

    fn parse_enum_decl(&mut self, is_pub: bool) -> Result<EnumDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Enum, "E1018", "expected 'enum'")?;
        let name = self.expect_ident("E1019", "expected enum name")?;
        self.expect(&TokenKind::LBrace, "E1020", "expected '{' for enum declaration")?;
        self.skip_newlines();

        let mut variants = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            let vname = self.expect_ident("E1021", "expected enum variant name")?;
            let mut fields = Vec::new();
            if self.eat(&TokenKind::LParen) {
                self.skip_newlines();
                if !self.check(&TokenKind::RParen) {
                    loop {
                        self.skip_newlines();
                        fields.push(self.parse_type_ref()?);
                        self.skip_newlines();
                        if self.eat(&TokenKind::Comma) {
                            self.skip_newlines();
                            if self.check(&TokenKind::RParen) {
                                break;
                            }
                            continue;
                        }
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, "E1022", "expected ')' after enum variant fields")?;
            }
            variants.push(EnumVariant {
                name: vname.0,
                fields,
                span: vname.1,
            });
            self.skip_newlines();
            if self.eat(&TokenKind::Comma) {
                self.skip_newlines();
            } else {
                // allow newline-separated variants without comma
                self.consume_terminators();
            }
        }

        let end = self.expect(&TokenKind::RBrace, "E1023", "expected '}' to close enum declaration")?;
        Ok(EnumDecl {
            is_pub,
            name: name.0,
            variants,
            span: self.span_from(start.span, end.span),
        })
    }

    fn parse_const_decl(&mut self, is_pub: bool) -> Result<ConstDecl, Diagnostic> {
        let start = self.expect(&TokenKind::Const, "E1018", "expected 'const'")?;
        let name = self.expect_ident("E1019", "expected constant name")?;
        self.expect(&TokenKind::Colon, "E1020", "expected ':' after constant name")?;
        let ty = self.parse_type_ref()?;
        self.expect(&TokenKind::Eq, "E1021", "expected '=' in constant declaration")?;
        let value = self.parse_expr()?;
        let span = self.span_from(start.span, value.span);
        Ok(ConstDecl {
            is_pub,
            name: name.0,
            ty,
            value,
            span,
        })
    }

    fn parse_type_ref(&mut self) -> Result<TypeRef, Diagnostic> {
        if self.eat(&TokenKind::Star) {
            let mutable = self.eat(&TokenKind::Mut);
            let inner = self.parse_type_ref()?;
            return Ok(TypeRef::Ptr {
                mutable,
                inner: Box::new(inner),
            });
        }
        if self.eat(&TokenKind::Ref) {
            let mutable = self.eat(&TokenKind::Mut);
            let inner = self.parse_type_ref()?;
            return Ok(TypeRef::Ref {
                mutable,
                inner: Box::new(inner),
            });
        }

        let name = self.expect_ident("E1022", "expected type name")?;
        if self.eat(&TokenKind::LBracket) {
            // Generic form: Name[T] or Name[T, U]
            let first = self.parse_type_ref()?;
            let mut args = vec![first];
            while self.eat(&TokenKind::Comma) {
                if self.check(&TokenKind::RBracket) {
                    break;
                }
                args.push(self.parse_type_ref()?);
            }
            self.expect(&TokenKind::RBracket, "E1023", "expected ']' after type arguments")?;
            if name.0 == "Slice" && args.len() == 1 {
                return Ok(TypeRef::Slice(Box::new(args.remove(0))));
            }
            return Ok(TypeRef::Generic(name.0, args));
        }
        Ok(TypeRef::Named(name.0))
    }

    fn parse_block(&mut self) -> Result<Block, Diagnostic> {
        let start = self.expect(&TokenKind::LBrace, "E1024", "expected '{'")?;
        self.consume_terminators();
        let mut stmts = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            let stmt = self.parse_stmt()?;
            stmts.push(stmt);
            self.consume_terminators();
        }
        let end = self.expect(&TokenKind::RBrace, "E1025", "expected '}'")?;
        Ok(Block {
            stmts,
            span: self.span_from(start.span, end.span),
        })
    }

    fn parse_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        self.skip_newlines();
        match self.peek_kind() {
            TokenKind::Let => self.parse_let_stmt(),
            TokenKind::Return => self.parse_return_stmt(),
            TokenKind::If => self.parse_if_stmt().map(Stmt::If),
            TokenKind::While => self.parse_while_stmt(),
            TokenKind::Match => self.parse_match_stmt(),
            TokenKind::Break => {
                let tok = self.advance().clone();
                Ok(Stmt::Break(tok.span))
            }
            TokenKind::Continue => {
                let tok = self.advance().clone();
                Ok(Stmt::Continue(tok.span))
            }
            _ => self.parse_expr_or_assign_stmt(),
        }
    }

    fn parse_let_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Let, "E1026", "expected 'let'")?;
        let mutable = self.eat(&TokenKind::Mut);
        let name = self.expect_ident("E1027", "expected variable name")?;
        let ty = if self.eat(&TokenKind::Colon) {
            Some(self.parse_type_ref()?)
        } else {
            None
        };
        self.expect(&TokenKind::Eq, "E1028", "expected '=' in let binding")?;
        let value = self.parse_expr()?;
        let span = self.span_from(start.span, value.span);
        Ok(Stmt::Let(LetStmt {
            mutable,
            name: name.0,
            ty,
            value,
            span,
        }))
    }

    fn parse_return_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Return, "E1029", "expected 'return'")?;
        if self.is_stmt_end() {
            return Ok(Stmt::Return(ReturnStmt {
                value: None,
                span: start.span,
            }));
        }
        let value = self.parse_expr()?;
        let span = self.span_from(start.span, value.span);
        Ok(Stmt::Return(ReturnStmt {
            value: Some(value),
            span,
        }))
    }

    fn parse_if_stmt(&mut self) -> Result<IfStmt, Diagnostic> {
        let start = self.expect(&TokenKind::If, "E1030", "expected 'if'")?;
        let condition = self.parse_expr()?;
        let then_block = self.parse_block()?;
        let mut end_span = then_block.span;

        self.skip_newlines();
        let else_block = if self.eat(&TokenKind::Else) {
            if self.check(&TokenKind::If) {
                let nested = self.parse_if_stmt()?;
                end_span = nested.span;
                Some(Block {
                    span: nested.span,
                    stmts: vec![Stmt::If(nested)],
                })
            } else {
                let block = self.parse_block()?;
                end_span = block.span;
                Some(block)
            }
        } else {
            None
        };

        Ok(IfStmt {
            condition,
            then_block,
            else_block,
            span: self.span_from(start.span, end_span),
        })
    }

    fn parse_while_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::While, "E1031", "expected 'while'")?;
        let condition = self.parse_expr()?;
        let body = self.parse_block()?;
        let span = self.span_from(start.span, body.span);
        Ok(Stmt::While(WhileStmt { condition, body, span }))
    }

    fn parse_match_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.expect(&TokenKind::Match, "E1032", "expected 'match'")?;
        let expr = self.parse_expr()?;
        self.expect(&TokenKind::LBrace, "E1033", "expected '{' after match expression")?;
        self.consume_terminators();

        let mut arms = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            let pattern = self.parse_pattern()?;
            self.expect(&TokenKind::FatArrow, "E1034", "expected '=>' in match arm")?;
            let body = self.parse_block()?;
            let span = self.span_from(pattern_span(&pattern), body.span);
            arms.push(MatchArm { pattern, body, span });
            self.consume_terminators();
        }

        let end = self.expect(&TokenKind::RBrace, "E1035", "expected '}' to close match")?;
        Ok(Stmt::Match(MatchStmt {
            expr,
            arms,
            span: self.span_from(start.span, end.span),
        }))
    }

    fn parse_pattern(&mut self) -> Result<Pattern, Diagnostic> {
        let tok = self.peek().clone();
        match &tok.kind {
            TokenKind::Ident(name) if name == "_" => {
                self.advance();
                Ok(Pattern::Wildcard(tok.span))
            }
            TokenKind::Int(v) => {
                let v = *v;
                self.advance();
                Ok(Pattern::Int(v, tok.span))
            }
            TokenKind::True => {
                self.advance();
                Ok(Pattern::Bool(true, tok.span))
            }
            TokenKind::False => {
                self.advance();
                Ok(Pattern::Bool(false, tok.span))
            }
            TokenKind::String(s) => {
                let s = s.clone();
                self.advance();
                Ok(Pattern::String(s, tok.span))
            }
            TokenKind::Ident(_) => {
                let first = self.expect_ident("E1036", "expected pattern")?;
                let mut path = vec![first.0.clone()];
                let mut span = first.1;
                while self.eat(&TokenKind::Dot) {
                    let next = self.expect_ident("E1037", "expected name in pattern path")?;
                    path.push(next.0);
                    span = self.span_from(span, next.1);
                }

                if self.eat(&TokenKind::LParen) {
                    let mut fields = Vec::new();
                    self.skip_newlines();
                    if !self.check(&TokenKind::RParen) {
                        loop {
                            self.skip_newlines();
                            fields.push(self.parse_pattern()?);
                            self.skip_newlines();
                            if self.eat(&TokenKind::Comma) {
                                self.skip_newlines();
                                if self.check(&TokenKind::RParen) {
                                    break;
                                }
                                continue;
                            }
                            break;
                        }
                    }
                    let end = self.expect(&TokenKind::RParen, "E1038", "expected ')' in pattern")?;
                    return Ok(Pattern::Variant {
                        path,
                        fields,
                        span: self.span_from(span, end.span),
                    });
                }

                if path.len() == 1 {
                    let name = path.remove(0);
                    if name.chars().next().is_some_and(|c| c.is_uppercase()) {
                        // Uppercase bare name is treated as a unit variant/path.
                        Ok(Pattern::Path(vec![name], span))
                    } else {
                        Ok(Pattern::Binding(name, span))
                    }
                } else {
                    Ok(Pattern::Path(path, span))
                }
            }
            _ => Err(Diagnostic::error(
                "E1039",
                format!("expected pattern, found {}", token_name(&tok.kind)),
                tok.span,
            )),
        }
    }

    fn parse_expr_or_assign_stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let expr = self.parse_expr()?;

        if self.check(&TokenKind::Eq) {
            let name = match &expr.kind {
                ExprKind::Ident(name) => name.clone(),
                _ => {
                    return Err(Diagnostic::error(
                        "E1032",
                        "assignment target must be a variable name in v0",
                        expr.span,
                    ))
                }
            };
            let _eq = self.advance();
            let value = self.parse_expr()?;
            let span = self.span_from(expr.span, value.span);
            return Ok(Stmt::Assign(AssignStmt { name, value, span }));
        }

        let span = expr.span;
        Ok(Stmt::Expr(ExprStmt { expr, span }))
    }

    fn parse_expr(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_or()
    }

    fn parse_or(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_and()?;
        while self.eat(&TokenKind::OrOr) {
            let right = self.parse_and()?;
            let span = self.span_from(left.span, right.span);
            left = Expr::new(
                ExprKind::Binary {
                    op: BinaryOp::Or,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    fn parse_and(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_equality()?;
        while self.eat(&TokenKind::AndAnd) {
            let right = self.parse_equality()?;
            let span = self.span_from(left.span, right.span);
            left = Expr::new(
                ExprKind::Binary {
                    op: BinaryOp::And,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    fn parse_equality(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_compare()?;
        loop {
            let op = if self.eat(&TokenKind::EqEq) {
                BinaryOp::Eq
            } else if self.eat(&TokenKind::BangEq) {
                BinaryOp::NotEq
            } else {
                break;
            };
            let right = self.parse_compare()?;
            let span = self.span_from(left.span, right.span);
            left = Expr::new(
                ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    fn parse_compare(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_term()?;
        loop {
            let op = if self.eat(&TokenKind::Lt) {
                BinaryOp::Lt
            } else if self.eat(&TokenKind::LtEq) {
                BinaryOp::LtEq
            } else if self.eat(&TokenKind::Gt) {
                BinaryOp::Gt
            } else if self.eat(&TokenKind::GtEq) {
                BinaryOp::GtEq
            } else {
                break;
            };
            let right = self.parse_term()?;
            let span = self.span_from(left.span, right.span);
            left = Expr::new(
                ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_factor()?;
        loop {
            let op = if self.eat(&TokenKind::Plus) {
                BinaryOp::Add
            } else if self.eat(&TokenKind::Minus) {
                BinaryOp::Sub
            } else {
                break;
            };
            let right = self.parse_factor()?;
            let span = self.span_from(left.span, right.span);
            left = Expr::new(
                ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_unary()?;
        loop {
            let op = if self.eat(&TokenKind::Star) {
                BinaryOp::Mul
            } else if self.eat(&TokenKind::Slash) {
                BinaryOp::Div
            } else if self.eat(&TokenKind::Percent) {
                BinaryOp::Mod
            } else {
                break;
            };
            let right = self.parse_unary()?;
            let span = self.span_from(left.span, right.span);
            left = Expr::new(
                ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            );
        }
        Ok(left)
    }

    fn parse_unary(&mut self) -> Result<Expr, Diagnostic> {
        if self.eat(&TokenKind::Minus) {
            let expr = self.parse_unary()?;
            let span = self.span_from(self.prev_span(), expr.span);
            return Ok(Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::Neg,
                    expr: Box::new(expr),
                },
                span,
            ));
        }
        if self.eat(&TokenKind::Bang) {
            let expr = self.parse_unary()?;
            let span = self.span_from(self.prev_span(), expr.span);
            return Ok(Expr::new(
                ExprKind::Unary {
                    op: UnaryOp::Not,
                    expr: Box::new(expr),
                },
                span,
            ));
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> Result<Expr, Diagnostic> {
        let mut expr = self.parse_primary()?;
        loop {
            if self.eat(&TokenKind::LParen) {
                let mut args = Vec::new();
                self.skip_newlines();
                if !self.check(&TokenKind::RParen) {
                    loop {
                        self.skip_newlines();
                        args.push(self.parse_expr()?);
                        self.skip_newlines();
                        if self.eat(&TokenKind::Comma) {
                            self.skip_newlines();
                            if self.check(&TokenKind::RParen) {
                                break;
                            }
                            continue;
                        }
                        break;
                    }
                }
                let end = self.expect(&TokenKind::RParen, "E1033", "expected ')' after arguments")?;
                let span = self.span_from(expr.span, end.span);
                expr = Expr::new(
                    ExprKind::Call {
                        callee: Box::new(expr),
                        args,
                    },
                    span,
                );
                continue;
            }

            if self.eat(&TokenKind::Dot) {
                let name = self.expect_ident("E1034", "expected field or method name after '.'")?;
                let span = self.span_from(expr.span, name.1);
                expr = Expr::new(
                    ExprKind::Field {
                        object: Box::new(expr),
                        name: name.0,
                    },
                    span,
                );
                continue;
            }

            break;
        }
        Ok(expr)
    }

    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Int(v) => {
                self.advance();
                Ok(Expr::new(ExprKind::Int(v), tok.span))
            }
            TokenKind::Float(v) => {
                self.advance();
                Ok(Expr::new(ExprKind::Float(v), tok.span))
            }
            TokenKind::String(ref s) => {
                let value = s.clone();
                self.advance();
                Ok(Expr::new(ExprKind::String(value), tok.span))
            }
            TokenKind::Char(c) => {
                self.advance();
                Ok(Expr::new(ExprKind::Char(c), tok.span))
            }
            TokenKind::True => {
                self.advance();
                Ok(Expr::new(ExprKind::Bool(true), tok.span))
            }
            TokenKind::False => {
                self.advance();
                Ok(Expr::new(ExprKind::Bool(false), tok.span))
            }
            TokenKind::Ident(_) => self.parse_ident_or_path_or_struct(),
            TokenKind::LParen => {
                self.advance();
                self.skip_newlines();
                let expr = self.parse_expr()?;
                self.skip_newlines();
                let end = self.expect(&TokenKind::RParen, "E1035", "expected ')'")?;
                Ok(Expr::new(ExprKind::Group(Box::new(expr)), self.span_from(tok.span, end.span)))
            }
            _ => Err(Diagnostic::error(
                "E1036",
                format!("expected expression, found {}", token_name(&tok.kind)),
                tok.span,
            )),
        }
    }

    fn parse_ident_or_path_or_struct(&mut self) -> Result<Expr, Diagnostic> {
        let first = self.expect_ident("E1037", "expected identifier")?;

        // Struct literal: Name { field: expr, ... }
        if self.check(&TokenKind::LBrace) && self.looks_like_struct_lit() {
            return self.parse_struct_lit(vec![first.0.clone()], first.1);
        }

        Ok(Expr::new(ExprKind::Ident(first.0), first.1))
    }

    fn looks_like_struct_lit(&self) -> bool {
        // Heuristic: `{ ident : ... }` or `{ }`
        if !self.check(&TokenKind::LBrace) {
            return false;
        }
        let mut i = self.pos + 1;
        while i < self.tokens.len() {
            match &self.tokens[i].kind {
                TokenKind::Newline => {
                    i += 1;
                    continue;
                }
                TokenKind::RBrace => return true,
                TokenKind::Ident(_) => {
                    // check next non-newline token is ':'
                    let mut j = i + 1;
                    while j < self.tokens.len() {
                        match self.tokens[j].kind {
                            TokenKind::Newline => {
                                j += 1;
                                continue;
                            }
                            TokenKind::Colon => return true,
                            _ => return false,
                        }
                    }
                    return false;
                }
                _ => return false,
            }
        }
        false
    }

    fn parse_struct_lit(&mut self, path: Vec<String>, start_span: Span) -> Result<Expr, Diagnostic> {
        self.expect(&TokenKind::LBrace, "E1039", "expected '{' for struct literal")?;
        self.skip_newlines();
        let mut fields = Vec::new();
        while !self.check(&TokenKind::RBrace) && !self.is_eof() {
            let name = self.expect_ident("E1040", "expected field name")?;
            self.expect(&TokenKind::Colon, "E1041", "expected ':' after field name")?;
            let value = self.parse_expr()?;
            fields.push((name.0, value));
            self.skip_newlines();
            if self.eat(&TokenKind::Comma) {
                self.skip_newlines();
                continue;
            }
            break;
        }
        let end = self.expect(&TokenKind::RBrace, "E1042", "expected '}' to close struct literal")?;
        Ok(Expr::new(
            ExprKind::StructLit { path, fields },
            self.span_from(start_span, end.span),
        ))
    }

    fn parse_path(&mut self, code: &str, message: &str) -> Result<Vec<String>, Diagnostic> {
        let first = self.expect_ident(code, message)?;
        let mut parts = vec![first.0];
        while self.eat(&TokenKind::Dot) {
            let next = self.expect_ident(code, message)?;
            parts.push(next.0);
        }
        Ok(parts)
    }

    // ---- helpers ----

    fn peek(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn peek_kind(&self) -> TokenKind {
        self.peek().kind.clone()
    }

    fn is_eof(&self) -> bool {
        matches!(self.peek().kind, TokenKind::Eof)
    }

    fn check(&self, kind: &TokenKind) -> bool {
        std::mem::discriminant(&self.peek().kind) == std::mem::discriminant(kind)
    }

    fn advance(&mut self) -> &Token {
        if !self.is_eof() {
            self.pos += 1;
        }
        self.previous()
    }

    fn previous(&self) -> &Token {
        &self.tokens[self.pos - 1]
    }

    fn prev_span(&self) -> Span {
        self.previous().span
    }

    fn eat(&mut self, kind: &TokenKind) -> bool {
        if self.check(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: &TokenKind, code: &str, message: &str) -> Result<Token, Diagnostic> {
        if self.check(kind) {
            Ok(self.advance().clone())
        } else {
            let tok = self.peek().clone();
            Err(Diagnostic::error(
                code,
                format!("{}, found {}", message, token_name(&tok.kind)),
                tok.span,
            ))
        }
    }

    fn expect_ident(&mut self, code: &str, message: &str) -> Result<(String, Span, usize), Diagnostic> {
        let tok = self.peek().clone();
        match tok.kind {
            TokenKind::Ident(name) => {
                self.advance();
                let len = name.len();
                Ok((name, tok.span, len))
            }
            _ => Err(Diagnostic::error(
                code,
                format!("{}, found {}", message, token_name(&tok.kind)),
                tok.span,
            )),
        }
    }

    fn skip_newlines(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn consume_terminators(&mut self) {
        while matches!(self.peek().kind, TokenKind::Newline) {
            self.advance();
        }
    }

    fn is_stmt_end(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Newline | TokenKind::RBrace | TokenKind::Eof
        )
    }

    fn synchronize(&mut self) {
        while !self.is_eof() {
            if matches!(self.peek().kind, TokenKind::Newline) {
                self.advance();
                return;
            }
            if matches!(
                self.peek().kind,
                TokenKind::Fn
                    | TokenKind::Type
                    | TokenKind::Const
                    | TokenKind::Mod
                    | TokenKind::Use
                    | TokenKind::Let
                    | TokenKind::Return
                    | TokenKind::If
                    | TokenKind::While
                    | TokenKind::RBrace
            ) {
                return;
            }
            self.advance();
        }
    }

    fn span_from(&self, start: Span, end: Span) -> Span {
        Span::new(start.line, start.col, end.col.saturating_sub(start.col) + end.len.max(1))
    }
}

fn pattern_span(p: &Pattern) -> Span {
    match p {
        Pattern::Wildcard(s) => *s,
        Pattern::Int(_, s) => *s,
        Pattern::Bool(_, s) => *s,
        Pattern::String(_, s) => *s,
        Pattern::Binding(_, s) => *s,
        Pattern::Path(_, s) => *s,
        Pattern::Variant { span, .. } => *span,
    }
}

fn token_name(kind: &TokenKind) -> String {
    match kind {
        TokenKind::Ident(s) => format!("identifier '{}'", s),
        TokenKind::Int(v) => format!("integer '{}'", v),
        TokenKind::Float(v) => format!("float '{}'", v),
        TokenKind::String(_) => "string literal".to_string(),
        TokenKind::Char(_) => "char literal".to_string(),
        TokenKind::Fn => "'fn'".to_string(),
        TokenKind::Let => "'let'".to_string(),
        TokenKind::Mut => "'mut'".to_string(),
        TokenKind::Type => "'type'".to_string(),
        TokenKind::Enum => "'enum'".to_string(),
        TokenKind::Trait => "'trait'".to_string(),
        TokenKind::Impl => "'impl'".to_string(),
        TokenKind::Mod => "'mod'".to_string(),
        TokenKind::Use => "'use'".to_string(),
        TokenKind::Pub => "'pub'".to_string(),
        TokenKind::Return => "'return'".to_string(),
        TokenKind::If => "'if'".to_string(),
        TokenKind::Else => "'else'".to_string(),
        TokenKind::Match => "'match'".to_string(),
        TokenKind::For => "'for'".to_string(),
        TokenKind::While => "'while'".to_string(),
        TokenKind::Break => "'break'".to_string(),
        TokenKind::Continue => "'continue'".to_string(),
        TokenKind::True => "'true'".to_string(),
        TokenKind::False => "'false'".to_string(),
        TokenKind::Unsafe => "'unsafe'".to_string(),
        TokenKind::Asm => "'asm'".to_string(),
        TokenKind::Comptime => "'comptime'".to_string(),
        TokenKind::As => "'as'".to_string(),
        TokenKind::Own => "'own'".to_string(),
        TokenKind::Ref => "'ref'".to_string(),
        TokenKind::Extern => "'extern'".to_string(),
        TokenKind::Const => "'const'".to_string(),
        TokenKind::Plus => "'+'".to_string(),
        TokenKind::Minus => "'-'".to_string(),
        TokenKind::Star => "'*'".to_string(),
        TokenKind::Slash => "'/'".to_string(),
        TokenKind::Percent => "'%'".to_string(),
        TokenKind::Eq => "'='".to_string(),
        TokenKind::EqEq => "'=='".to_string(),
        TokenKind::Bang => "'!'".to_string(),
        TokenKind::BangEq => "'!='".to_string(),
        TokenKind::Lt => "'<'".to_string(),
        TokenKind::LtEq => "'<='".to_string(),
        TokenKind::Gt => "'>'".to_string(),
        TokenKind::GtEq => "'>='".to_string(),
        TokenKind::AndAnd => "'&&'".to_string(),
        TokenKind::OrOr => "'||'".to_string(),
        TokenKind::PlusEq => "'+='".to_string(),
        TokenKind::MinusEq => "'-='".to_string(),
        TokenKind::StarEq => "'*='".to_string(),
        TokenKind::SlashEq => "'/='".to_string(),
        TokenKind::PercentEq => "'%='".to_string(),
        TokenKind::Arrow => "'->'".to_string(),
        TokenKind::FatArrow => "'=>'".to_string(),
        TokenKind::Dot => "'.'".to_string(),
        TokenKind::Comma => "','".to_string(),
        TokenKind::Colon => "':'".to_string(),
        TokenKind::ColonColon => "'::'".to_string(),
        TokenKind::Question => "'?'".to_string(),
        TokenKind::LParen => "'('".to_string(),
        TokenKind::RParen => "')'".to_string(),
        TokenKind::LBrace => "'{'".to_string(),
        TokenKind::RBrace => "'}'".to_string(),
        TokenKind::LBracket => "'['".to_string(),
        TokenKind::RBracket => "']'".to_string(),
        TokenKind::Newline => "newline".to_string(),
        TokenKind::Eof => "end of file".to_string(),
    }
}
