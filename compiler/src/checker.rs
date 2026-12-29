use std::collections::HashMap;

use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    I32,
    I64,
    F64,
    Bool,
    String,
    Char,
    Unit,
    Unknown,
    Named(String),
}

impl Type {
    pub fn display(&self) -> String {
        match self {
            Type::I32 => "i32".to_string(),
            Type::I64 => "i64".to_string(),
            Type::F64 => "f64".to_string(),
            Type::Bool => "bool".to_string(),
            Type::String => "string".to_string(),
            Type::Char => "char".to_string(),
            Type::Unit => "unit".to_string(),
            Type::Unknown => "unknown".to_string(),
            Type::Named(n) => n.clone(),
        }
    }
}

fn type_from_ref(t: &TypeRef) -> Type {
    match t {
        TypeRef::Named(name) => match name.as_str() {
            "i32" => Type::I32,
            "i64" => Type::I64,
            "f64" => Type::F64,
            "bool" => Type::Bool,
            "string" => Type::String,
            "char" => Type::Char,
            _ => Type::Named(name.clone()),
        },
        TypeRef::Unit => Type::Unit,
        _ => Type::Unknown,
    }
}

#[derive(Debug, Clone)]
struct FnSig {
    params: Vec<Type>,
    ret: Type,
    span: Span,
}

pub struct Checker {
    functions: HashMap<String, FnSig>,
    scopes: Vec<HashMap<String, Type>>,
    current_return: Type,
    errors: Vec<Diagnostic>,
}

impl Checker {
    pub fn new() -> Self {
        Self {
            functions: HashMap::new(),
            scopes: vec![HashMap::new()],
            current_return: Type::Unit,
            errors: Vec::new(),
        }
    }

    pub fn check(mut self, program: &Program) -> Result<(), Vec<Diagnostic>> {
        // builtins
        self.functions.insert(
            "println".to_string(),
            FnSig {
                params: vec![Type::Unknown], // variadic-like in MVP
                ret: Type::Unit,
                span: Span::point(0, 0),
            },
        );
        self.functions.insert(
            "print".to_string(),
            FnSig {
                params: vec![Type::Unknown],
                ret: Type::Unit,
                span: Span::point(0, 0),
            },
        );

        // collect signatures
        for item in &program.items {
            if let Item::Function(f) = item {
                if self.functions.contains_key(&f.name) {
                    self.errors.push(Diagnostic::error(
                        "E2001",
                        format!("duplicate function '{}'", f.name),
                        f.span,
                    ));
                    continue;
                }
                let params = f.params.iter().map(|p| type_from_ref(&p.ty)).collect();
                let ret = f
                    .return_type
                    .as_ref()
                    .map(type_from_ref)
                    .unwrap_or(Type::Unit);
                self.functions.insert(
                    f.name.clone(),
                    FnSig {
                        params,
                        ret,
                        span: f.span,
                    },
                );
            }
        }

        // check bodies
        for item in &program.items {
            match item {
                Item::Function(f) => self.check_function(f),
                Item::Const(c) => {
                    let ty = type_from_ref(&c.ty);
                    let value_ty = self.check_expr(&c.value);
                    self.expect_type(&ty, &value_ty, c.value.span, "constant value");
                }
                Item::Type(_) => {}
            }
        }

        if self.errors.is_empty() {
            Ok(())
        } else {
            Err(self.errors)
        }
    }

    fn check_function(&mut self, f: &FnDecl) {
        let ret = f
            .return_type
            .as_ref()
            .map(type_from_ref)
            .unwrap_or(Type::Unit);
        self.current_return = ret;
        self.push_scope();
        for p in &f.params {
            self.define(p.name.clone(), type_from_ref(&p.ty));
        }
        self.check_block(&f.body);
        self.pop_scope();
    }

    fn check_block(&mut self, block: &Block) {
        self.push_scope();
        for stmt in &block.stmts {
            self.check_stmt(stmt);
        }
        self.pop_scope();
    }

    fn check_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Let(s) => {
                let value_ty = self.check_expr(&s.value);
                let ty = if let Some(t) = &s.ty {
                    let declared = type_from_ref(t);
                    self.expect_type(&declared, &value_ty, s.value.span, "let binding");
                    declared
                } else {
                    value_ty
                };
                self.define(s.name.clone(), ty);
            }
            Stmt::Assign(s) => {
                if let Some(var_ty) = self.lookup(&s.name) {
                    let value_ty = self.check_expr(&s.value);
                    self.expect_type(&var_ty, &value_ty, s.value.span, "assignment");
                } else {
                    self.errors.push(Diagnostic::error(
                        "E2002",
                        format!("unknown variable '{}'", s.name),
                        s.span,
                    ));
                    self.check_expr(&s.value);
                }
            }
            Stmt::Return(s) => {
                if let Some(value) = &s.value {
                    let value_ty = self.check_expr(value);
                    let expected = self.current_return.clone();
                    self.expect_type(&expected, &value_ty, value.span, "return value");
                } else if self.current_return != Type::Unit {
                    self.errors.push(Diagnostic::error(
                        "E2003",
                        format!(
                            "function expects return type '{}', but return has no value",
                            self.current_return.display()
                        ),
                        s.span,
                    ));
                }
            }
            Stmt::If(s) => {
                let cond_ty = self.check_expr(&s.condition);
                if cond_ty != Type::Bool && cond_ty != Type::Unknown {
                    self.errors.push(Diagnostic::error(
                        "E2004",
                        format!("if condition must be 'bool', found '{}'", cond_ty.display()),
                        s.condition.span,
                    ));
                }
                self.check_block(&s.then_block);
                if let Some(else_block) = &s.else_block {
                    self.check_block(else_block);
                }
            }
            Stmt::While(s) => {
                let cond_ty = self.check_expr(&s.condition);
                if cond_ty != Type::Bool && cond_ty != Type::Unknown {
                    self.errors.push(Diagnostic::error(
                        "E2005",
                        format!("while condition must be 'bool', found '{}'", cond_ty.display()),
                        s.condition.span,
                    ));
                }
                self.check_block(&s.body);
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
            Stmt::Expr(s) => {
                self.check_expr(&s.expr);
            }
        }
    }

    fn check_expr(&mut self, expr: &Expr) -> Type {
        match &expr.kind {
            ExprKind::Int(_) => Type::I32,
            ExprKind::Float(_) => Type::F64,
            ExprKind::Bool(_) => Type::Bool,
            ExprKind::String(_) => Type::String,
            ExprKind::Char(_) => Type::Char,
            ExprKind::Ident(name) => {
                if let Some(ty) = self.lookup(name) {
                    ty
                } else {
                    self.errors.push(Diagnostic::error(
                        "E2002",
                        format!("unknown variable '{}'", name),
                        expr.span,
                    ));
                    Type::Unknown
                }
            }
            ExprKind::Path(parts) => {
                // allow builtin paths like io.println
                let full = parts.join(".");
                if full == "io.println" || full == "io.print" {
                    Type::Unknown
                } else {
                    self.errors.push(Diagnostic::error(
                        "E2006",
                        format!("unknown path '{}'", full),
                        expr.span,
                    ));
                    Type::Unknown
                }
            }
            ExprKind::Call { callee, args } => {
                for arg in args {
                    self.check_expr(arg);
                }
                let name = match &callee.kind {
                    ExprKind::Ident(n) => Some(n.clone()),
                    ExprKind::Path(parts) => Some(parts.join(".")),
                    _ => None,
                };

                if let Some(name) = name {
                    if let Some(sig) = self.functions.get(&name).cloned() {
                        if sig.params.len() != args.len() && name != "println" && name != "print" && name != "io.println" && name != "io.print" {
                            self.errors.push(Diagnostic::error(
                                "E2007",
                                format!(
                                    "function '{}' expects {} argument(s), found {}",
                                    name,
                                    sig.params.len(),
                                    args.len()
                                ),
                                expr.span,
                            ));
                        }
                        sig.ret
                    } else if name == "io.println" || name == "io.print" {
                        Type::Unit
                    } else {
                        self.errors.push(Diagnostic::error(
                            "E2008",
                            format!("unknown function '{}'", name),
                            callee.span,
                        ));
                        Type::Unknown
                    }
                } else {
                    Type::Unknown
                }
            }
            ExprKind::Binary { op, left, right } => {
                let left_ty = self.check_expr(left);
                let right_ty = self.check_expr(right);
                match op {
                    BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div | BinaryOp::Mod => {
                        self.expect_type(&left_ty, &right_ty, expr.span, "binary operation");
                        left_ty
                    }
                    BinaryOp::Eq | BinaryOp::NotEq | BinaryOp::Lt | BinaryOp::LtEq | BinaryOp::Gt | BinaryOp::GtEq => {
                        self.expect_type(&left_ty, &right_ty, expr.span, "comparison");
                        Type::Bool
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        if left_ty != Type::Bool && left_ty != Type::Unknown {
                            self.errors.push(Diagnostic::error(
                                "E2009",
                                "logical operator requires 'bool' operands",
                                left.span,
                            ));
                        }
                        if right_ty != Type::Bool && right_ty != Type::Unknown {
                            self.errors.push(Diagnostic::error(
                                "E2009",
                                "logical operator requires 'bool' operands",
                                right.span,
                            ));
                        }
                        Type::Bool
                    }
                }
            }
            ExprKind::Unary { op, expr: inner } => {
                let ty = self.check_expr(inner);
                match op {
                    UnaryOp::Neg => ty,
                    UnaryOp::Not => {
                        if ty != Type::Bool && ty != Type::Unknown {
                            self.errors.push(Diagnostic::error(
                                "E2010",
                                "logical '!' requires a bool value",
                                inner.span,
                            ));
                        }
                        Type::Bool
                    }
                }
            }
            ExprKind::Field { object, .. } => {
                self.check_expr(object);
                Type::Unknown
            }
            ExprKind::StructLit { path, fields } => {
                for (_, value) in fields {
                    self.check_expr(value);
                }
                Type::Named(path.join("."))
            }
            ExprKind::Group(inner) => self.check_expr(inner),
        }
    }

    fn expect_type(&mut self, expected: &Type, found: &Type, span: Span, context: &str) {
        if *expected == Type::Unknown || *found == Type::Unknown {
            return;
        }
        if expected != found {
            self.errors.push(Diagnostic::error(
                "E2011",
                format!(
                    "type mismatch in {}: expected '{}', found '{}'",
                    context,
                    expected.display(),
                    found.display()
                ),
                span,
            ));
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define(&mut self, name: String, ty: Type) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, ty);
        }
    }

    fn lookup(&self, name: &str) -> Option<Type> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }
}
