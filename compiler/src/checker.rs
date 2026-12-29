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
    _span: Span,
}

#[derive(Debug, Clone)]
struct TypeDef {
    fields: HashMap<String, Type>,
    _span: Span,
}

#[derive(Debug, Clone)]
struct EnumDef {
    variants: HashMap<String, Vec<Type>>,
    _span: Span,
}

pub struct Checker {
    functions: HashMap<String, FnSig>,
    types: HashMap<String, TypeDef>,
    enums: HashMap<String, EnumDef>,
    // variant name -> (enum name, field types) for unqualified resolution
    variant_index: HashMap<String, (String, Vec<Type>)>,
    scopes: Vec<HashMap<String, Type>>,
    current_return: Type,
    errors: Vec<Diagnostic>,
}

impl Checker {
    pub fn new() -> Self {
        Self {
            functions: HashMap::new(),
            types: HashMap::new(),
            enums: HashMap::new(),
            variant_index: HashMap::new(),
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
                params: vec![Type::Unknown],
                ret: Type::Unit,
                _span: Span::point(0, 0),
            },
        );
        self.functions.insert(
            "print".to_string(),
            FnSig {
                params: vec![Type::Unknown],
                ret: Type::Unit,
                _span: Span::point(0, 0),
            },
        );

        // collect type defs
        for item in &program.items {
            if let Item::Type(t) = item {
                if self.types.contains_key(&t.name) || self.enums.contains_key(&t.name) {
                    self.errors.push(Diagnostic::error(
                        "E2001",
                        format!("duplicate type '{}'", t.name),
                        t.span,
                    ));
                    continue;
                }
                let mut fields = HashMap::new();
                for f in &t.fields {
                    fields.insert(f.name.clone(), type_from_ref(&f.ty));
                }
                self.types.insert(
                    t.name.clone(),
                    TypeDef {
                        fields,
                        _span: t.span,
                    },
                );
            }
        }

        // collect enum defs
        for item in &program.items {
            if let Item::Enum(e) = item {
                if self.enums.contains_key(&e.name) || self.types.contains_key(&e.name) {
                    self.errors.push(Diagnostic::error(
                        "E2001",
                        format!("duplicate type '{}'", e.name),
                        e.span,
                    ));
                    continue;
                }
                let mut variants = HashMap::new();
                for v in &e.variants {
                    let fields = v.fields.iter().map(type_from_ref).collect::<Vec<_>>();
                    // index unqualified name (last one wins only if not conflicting; keep simple)
                    self.variant_index
                        .insert(v.name.clone(), (e.name.clone(), fields.clone()));
                    variants.insert(v.name.clone(), fields);
                }
                self.enums.insert(
                    e.name.clone(),
                    EnumDef {
                        variants,
                        _span: e.span,
                    },
                );
            }
        }

        // collect function signatures
        for item in &program.items {
            if let Item::Function(f) = item {
                if self.functions.contains_key(&f.name) {
                    self.errors.push(Diagnostic::error(
                        "E2002",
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
                        _span: f.span,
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
                Item::Type(_) | Item::Enum(_) => {}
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
                        "E2003",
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
                        "E2004",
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
                        "E2005",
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
                        "E2006",
                        format!("while condition must be 'bool', found '{}'", cond_ty.display()),
                        s.condition.span,
                    ));
                }
                self.check_block(&s.body);
            }
            Stmt::Match(s) => {
                let expr_ty = self.check_expr(&s.expr);
                for arm in &s.arms {
                    self.push_scope();
                    self.check_pattern(&arm.pattern, &expr_ty);
                    self.check_block(&arm.body);
                    self.pop_scope();
                }
            }
            Stmt::Break(_) | Stmt::Continue(_) => {}
            Stmt::Expr(s) => {
                self.check_expr(&s.expr);
            }
        }
    }

    fn check_pattern(&mut self, pattern: &Pattern, expected: &Type) {
        match pattern {
            Pattern::Wildcard(_) => {}
            Pattern::Int(_, span) => self.expect_type(&Type::I32, expected, *span, "match pattern"),
            Pattern::Bool(_, span) => self.expect_type(&Type::Bool, expected, *span, "match pattern"),
            Pattern::String(_, span) => self.expect_type(&Type::String, expected, *span, "match pattern"),
            Pattern::Binding(name, _) => {
                self.define(name.clone(), expected.clone());
            }
            Pattern::Path(path, span) => {
                if let Some((enum_name, variant_name, field_types)) = self.resolve_variant_path(path) {
                    if !field_types.is_empty() {
                        self.errors.push(Diagnostic::error(
                            "E2018",
                            format!("variant '{}.{}' expects payload fields", enum_name, variant_name),
                            *span,
                        ));
                    }
                    self.expect_type(&Type::Named(enum_name), expected, *span, "match pattern");
                } else {
                    self.errors.push(Diagnostic::error(
                        "E2019",
                        format!("unknown variant '{}'", path.join(".")),
                        *span,
                    ));
                }
            }
            Pattern::Variant { path, fields, span } => {
                if let Some((enum_name, variant_name, field_types)) = self.resolve_variant_path(path) {
                    if field_types.len() != fields.len() {
                        self.errors.push(Diagnostic::error(
                            "E2020",
                            format!(
                                "variant '{}.{}' expects {} field(s), found {}",
                                enum_name,
                                variant_name,
                                field_types.len(),
                                fields.len()
                            ),
                            *span,
                        ));
                    }
                    self.expect_type(&Type::Named(enum_name.clone()), expected, *span, "match pattern");
                    for (pat, ty) in fields.iter().zip(field_types.iter()) {
                        self.check_pattern(pat, ty);
                    }
                    // if more patterns than fields, still check them
                    if fields.len() > field_types.len() {
                        for pat in fields.iter().skip(field_types.len()) {
                            self.check_pattern(pat, &Type::Unknown);
                        }
                    }
                } else {
                    self.errors.push(Diagnostic::error(
                        "E2019",
                        format!("unknown variant '{}'", path.join(".")),
                        *span,
                    ));
                    for pat in fields {
                        self.check_pattern(pat, &Type::Unknown);
                    }
                }
            }
        }
    }

    fn resolve_variant_path(&self, path: &[String]) -> Option<(String, String, Vec<Type>)> {
        if path.len() == 2 {
            let enum_name = &path[0];
            let variant_name = &path[1];
            if let Some(enum_def) = self.enums.get(enum_name) {
                if let Some(fields) = enum_def.variants.get(variant_name) {
                    return Some((enum_name.clone(), variant_name.clone(), fields.clone()));
                }
            }
        } else if path.len() == 1 {
            let variant_name = &path[0];
            if let Some((enum_name, fields)) = self.variant_index.get(variant_name) {
                return Some((enum_name.clone(), variant_name.clone(), fields.clone()));
            }
        }
        None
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
                        "E2003",
                        format!("unknown variable '{}'", name),
                        expr.span,
                    ));
                    Type::Unknown
                }
            }
            ExprKind::Path(parts) => {
                let full = parts.join(".");
                if full == "io.println" || full == "io.print" {
                    Type::Unknown
                } else {
                    self.errors.push(Diagnostic::error(
                        "E2007",
                        format!("unknown path '{}'", full),
                        expr.span,
                    ));
                    Type::Unknown
                }
            }
            ExprKind::Call { callee, args } => {
                // enum variant constructor: Enum.Variant(...)
                if let Some((enum_name, variant_name, field_types)) = self.resolve_enum_constructor(callee) {
                    if field_types.len() != args.len() {
                        self.errors.push(Diagnostic::error(
                            "E2021",
                            format!(
                                "variant '{}.{}' expects {} argument(s), found {}",
                                enum_name,
                                variant_name,
                                field_types.len(),
                                args.len()
                            ),
                            expr.span,
                        ));
                    }
                    for (arg, expected) in args.iter().zip(field_types.iter()) {
                        let got = self.check_expr(arg);
                        self.expect_type(expected, &got, arg.span, "enum variant argument");
                    }
                    for arg in args.iter().skip(field_types.len()) {
                        self.check_expr(arg);
                    }
                    return Type::Named(enum_name);
                }

                for arg in args {
                    self.check_expr(arg);
                }
                let name = self.callable_name(callee);

                if let Some(name) = name {
                    if let Some(sig) = self.functions.get(&name).cloned() {
                        if sig.params.len() != args.len()
                            && name != "println"
                            && name != "print"
                            && name != "io.println"
                            && name != "io.print"
                        {
                            self.errors.push(Diagnostic::error(
                                "E2008",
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
                            "E2009",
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
                    BinaryOp::Eq
                    | BinaryOp::NotEq
                    | BinaryOp::Lt
                    | BinaryOp::LtEq
                    | BinaryOp::Gt
                    | BinaryOp::GtEq => {
                        self.expect_type(&left_ty, &right_ty, expr.span, "comparison");
                        Type::Bool
                    }
                    BinaryOp::And | BinaryOp::Or => {
                        if left_ty != Type::Bool && left_ty != Type::Unknown {
                            self.errors.push(Diagnostic::error(
                                "E2010",
                                "logical operator requires 'bool' operands",
                                left.span,
                            ));
                        }
                        if right_ty != Type::Bool && right_ty != Type::Unknown {
                            self.errors.push(Diagnostic::error(
                                "E2010",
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
                                "E2011",
                                "logical '!' requires a bool value",
                                inner.span,
                            ));
                        }
                        Type::Bool
                    }
                }
            }
            ExprKind::Field { object, name } => {
                // enum unit variant: Enum.Variant
                if let ExprKind::Ident(enum_name) = &object.kind {
                    if let Some(enum_def) = self.enums.get(enum_name) {
                        if let Some(fields) = enum_def.variants.get(name) {
                            if !fields.is_empty() {
                                self.errors.push(Diagnostic::error(
                                    "E2022",
                                    format!("variant '{}.{}' expects payload fields", enum_name, name),
                                    expr.span,
                                ));
                            }
                            return Type::Named(enum_name.clone());
                        }
                    }
                }

                let obj_ty = self.check_expr(object);
                if let Type::Named(type_name) = obj_ty {
                    if let Some(type_def) = self.types.get(&type_name).cloned() {
                        if let Some(field_ty) = type_def.fields.get(name) {
                            return field_ty.clone();
                        }
                        self.errors.push(Diagnostic::error(
                            "E2012",
                            format!("type '{}' has no field '{}'", type_name, name),
                            expr.span,
                        ));
                        return Type::Unknown;
                    }
                    self.errors.push(Diagnostic::error(
                        "E2013",
                        format!("unknown type '{}'", type_name),
                        expr.span,
                    ));
                    Type::Unknown
                } else if obj_ty == Type::Unknown {
                    Type::Unknown
                } else {
                    self.errors.push(Diagnostic::error(
                        "E2014",
                        format!("type '{}' has no fields", obj_ty.display()),
                        expr.span,
                    ));
                    Type::Unknown
                }
            }
            ExprKind::StructLit { path, fields } => {
                let type_name = path.join(".");
                if let Some(type_def) = self.types.get(&type_name).cloned() {
                    for (field_name, value) in fields {
                        let value_ty = self.check_expr(value);
                        if let Some(expected_ty) = type_def.fields.get(field_name) {
                            self.expect_type(expected_ty, &value_ty, value.span, "struct field");
                        } else {
                            self.errors.push(Diagnostic::error(
                                "E2015",
                                format!("type '{}' has no field '{}'", type_name, field_name),
                                value.span,
                            ));
                        }
                    }
                    for field_name in type_def.fields.keys() {
                        if !fields.iter().any(|(n, _)| n == field_name) {
                            self.errors.push(Diagnostic::error(
                                "E2016",
                                format!("missing field '{}' for type '{}'", field_name, type_name),
                                expr.span,
                            ));
                        }
                    }
                    Type::Named(type_name)
                } else {
                    self.errors.push(Diagnostic::error(
                        "E2013",
                        format!("unknown type '{}'", type_name),
                        expr.span,
                    ));
                    for (_, value) in fields {
                        self.check_expr(value);
                    }
                    Type::Unknown
                }
            }
            ExprKind::Group(inner) => self.check_expr(inner),
        }
    }

    fn resolve_enum_constructor(&self, callee: &Expr) -> Option<(String, String, Vec<Type>)> {
        match &callee.kind {
            ExprKind::Field { object, name } => {
                if let ExprKind::Ident(enum_name) = &object.kind {
                    if let Some(enum_def) = self.enums.get(enum_name) {
                        if let Some(fields) = enum_def.variants.get(name) {
                            return Some((enum_name.clone(), name.clone(), fields.clone()));
                        }
                    }
                }
                None
            }
            ExprKind::Ident(name) => {
                // unqualified variant constructor
                if let Some((enum_name, fields)) = self.variant_index.get(name) {
                    return Some((enum_name.clone(), name.clone(), fields.clone()));
                }
                None
            }
            _ => None,
        }
    }

    fn callable_name(&self, callee: &Expr) -> Option<String> {
        match &callee.kind {
            ExprKind::Ident(n) => Some(n.clone()),
            ExprKind::Path(parts) => Some(parts.join(".")),
            ExprKind::Field { object, name } => {
                if let ExprKind::Ident(base) = &object.kind {
                    Some(format!("{}.{}", base, name))
                } else if let ExprKind::Path(parts) = &object.kind {
                    let mut p = parts.clone();
                    p.push(name.clone());
                    Some(p.join("."))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    fn expect_type(&mut self, expected: &Type, found: &Type, span: Span, context: &str) {
        if *expected == Type::Unknown || *found == Type::Unknown {
            return;
        }
        if expected != found {
            self.errors.push(Diagnostic::error(
                "E2017",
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
