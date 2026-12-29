use std::collections::{HashMap, HashSet};

use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};

#[derive(Clone)]
struct EnumInfo {
    variants: Vec<(String, Vec<String>)>, // (variant_name, [c_field_types])
}

pub struct CCodegen {
    output: String,
    indent: usize,
    functions: HashSet<String>,
    function_returns: HashMap<String, String>,
    struct_types: HashMap<String, Vec<(String, String)>>, // name -> [(field, c_type)]
    enums: HashMap<String, EnumInfo>,
    variant_index: HashMap<String, String>, // variant -> enum name
    scopes: Vec<HashMap<String, String>>, // var name -> C type
    tmp_counter: usize,
}

impl CCodegen {
    pub fn new(program: &Program) -> Self {
        let mut functions = HashSet::new();
        let mut function_returns = HashMap::new();
        let mut enums = HashMap::new();
        let mut variant_index = HashMap::new();

        for item in &program.items {
            if let Item::Function(f) = item {
                functions.insert(f.name.clone());
                let ret = match &f.return_type {
                    Some(t) => c_type(t).unwrap_or_else(|_| "int64_t".to_string()),
                    None => "void".to_string(),
                };
                function_returns.insert(f.name.clone(), ret);
            }
            if let Item::Enum(e) = item {
                let mut variants = Vec::new();
                for v in &e.variants {
                    let fields = v
                        .fields
                        .iter()
                        .map(|t| c_type(t).unwrap_or_else(|_| "int64_t".to_string()))
                        .collect::<Vec<_>>();
                    variant_index.insert(v.name.clone(), e.name.clone());
                    variants.push((v.name.clone(), fields));
                }
                enums.insert(e.name.clone(), EnumInfo { variants });
            }
        }

        Self {
            output: String::new(),
            indent: 0,
            functions,
            function_returns,
            struct_types: HashMap::new(),
            enums,
            variant_index,
            scopes: vec![HashMap::new()],
            tmp_counter: 0,
        }
    }

    pub fn generate(mut self, program: &Program) -> Result<String, Diagnostic> {
        self.emit_line("#include <stdio.h>");
        self.emit_line("#include <stdint.h>");
        self.emit_line("#include <inttypes.h>");
        self.emit_line("#include <stdbool.h>");
        self.emit_line("#include <string.h>");
        self.emit_line("");
        self.emit_line("static void rump_print_i64(int64_t v) { printf(\"%lld\", (long long)v); }");
        self.emit_line("static void rump_print_f64(double v) { printf(\"%g\", v); }");
        self.emit_line("static void rump_print_bool(bool v) { printf(\"%s\", v ? \"true\" : \"false\"); }");
        self.emit_line("static void rump_print_string(const char* v) { printf(\"%s\", v); }");
        self.emit_line("static void rump_println_i64(int64_t v) { printf(\"%lld\\n\", (long long)v); }");
        self.emit_line("static void rump_println_f64(double v) { printf(\"%g\\n\", v); }");
        self.emit_line("static void rump_println_bool(bool v) { printf(\"%s\\n\", v ? \"true\" : \"false\"); }");
        self.emit_line("static void rump_println_string(const char* v) { printf(\"%s\\n\", v); }");
        self.emit_line("");

        // type declarations
        for item in &program.items {
            if let Item::Type(t) = item {
                let mut fields = Vec::new();
                self.emit_line(&format!("typedef struct {} {{", c_ident(&t.name)));
                self.indent += 1;
                for f in &t.fields {
                    let cty = c_type(&f.ty)?;
                    self.emit_line(&format!("{} {};", cty, c_ident(&f.name)));
                    fields.push((f.name.clone(), cty));
                }
                self.indent -= 1;
                self.emit_line(&format!("}} {};", c_ident(&t.name)));
                self.emit_line("");
                self.struct_types.insert(t.name.clone(), fields);
            }
        }

        // enum declarations
        for item in &program.items {
            if let Item::Enum(e) = item {
                self.emit_enum_decl(e)?;
                self.emit_line("");
            }
        }

        // forward declarations
        for item in &program.items {
            if let Item::Function(f) = item {
                if f.name == "main" {
                    continue;
                }
                let sig = self.function_signature(f)?;
                self.emit_line(&format!("{};", sig));
            }
        }
        if !program.items.is_empty() {
            self.emit_line("");
        }

        // function definitions
        for item in &program.items {
            if let Item::Function(f) = item {
                self.emit_function(f)?;
                self.emit_line("");
            }
        }

        // C entry point wrapper
        if self.functions.contains("main") {
            self.emit_line("int main(void) {");
            self.indent += 1;
            let main_ret_is_i32 = program.items.iter().any(|item| match item {
                Item::Function(f) if f.name == "main" => {
                    matches!(&f.return_type, Some(TypeRef::Named(n)) if n == "i32" || n == "i64")
                }
                _ => false,
            });
            let main_returns_unit = program.items.iter().any(|item| match item {
                Item::Function(f) if f.name == "main" => f.return_type.is_none(),
                _ => false,
            });
            if main_returns_unit {
                self.emit_line("rump_main();");
                self.emit_line("return 0;");
            } else if main_ret_is_i32 {
                self.emit_line("return (int)rump_main();");
            } else {
                self.emit_line("rump_main();");
                self.emit_line("return 0;");
            }
            self.indent -= 1;
            self.emit_line("}");
        }

        Ok(self.output)
    }

    fn emit_enum_decl(&mut self, e: &EnumDecl) -> Result<(), Diagnostic> {
        let tag_name = format!("{}_Tag", c_ident(&e.name));
        self.emit_line(&format!("typedef enum {{"));
        self.indent += 1;
        for (i, v) in e.variants.iter().enumerate() {
            let comma = if i + 1 == e.variants.len() { "" } else { "," };
            self.emit_line(&format!("{}_{}{}", c_ident(&e.name), c_ident(&v.name), comma));
        }
        self.indent -= 1;
        self.emit_line(&format!("}} {};", tag_name));
        self.emit_line("");

        self.emit_line(&format!("typedef struct {} {{", c_ident(&e.name)));
        self.indent += 1;
        self.emit_line(&format!("{} tag;", tag_name));
        // union only if any variant has payload
        let has_payload = e.variants.iter().any(|v| !v.fields.is_empty());
        if has_payload {
            self.emit_line("union {");
            self.indent += 1;
            for v in &e.variants {
                if v.fields.is_empty() {
                    continue;
                }
                self.emit_line(&format!("struct {{"));
                self.indent += 1;
                for (idx, field_ty) in v.fields.iter().enumerate() {
                    let cty = c_type(field_ty)?;
                    self.emit_line(&format!("{} _{};", cty, idx));
                }
                self.indent -= 1;
                self.emit_line(&format!("}} {};", c_ident(&v.name)));
            }
            self.indent -= 1;
            self.emit_line("} data;");
        }
        self.indent -= 1;
        self.emit_line(&format!("}} {};", c_ident(&e.name)));
        Ok(())
    }

    fn emit_function(&mut self, f: &FnDecl) -> Result<(), Diagnostic> {
        let sig = self.function_signature(f)?;
        self.emit_line(&format!("{} {{", sig));
        self.indent += 1;
        self.push_scope();
        for p in &f.params {
            self.define_var(p.name.clone(), c_type(&p.ty)?);
        }
        for stmt in &f.body.stmts {
            self.emit_stmt(stmt)?;
        }
        self.pop_scope();
        self.indent -= 1;
        self.emit_line("}");
        Ok(())
    }

    fn function_signature(&self, f: &FnDecl) -> Result<String, Diagnostic> {
        let ret = match &f.return_type {
            Some(t) => c_type(t)?,
            None => "void".to_string(),
        };
        let name = c_fn_name(&f.name);
        let mut params = Vec::new();
        for p in &f.params {
            params.push(format!("{} {}", c_type(&p.ty)?, c_ident(&p.name)));
        }
        let params_str = if params.is_empty() {
            "void".to_string()
        } else {
            params.join(", ")
        };
        Ok(format!("{} {}({})", ret, name, params_str))
    }

    fn emit_stmt(&mut self, stmt: &Stmt) -> Result<(), Diagnostic> {
        match stmt {
            Stmt::Let(s) => {
                let value = self.emit_expr(&s.value)?;
                let ty = if let Some(t) = &s.ty {
                    c_type(t)?
                } else {
                    self.infer_c_type(&s.value)
                };
                self.define_var(s.name.clone(), ty.clone());
                self.emit_line(&format!("{} {} = {};", ty, c_ident(&s.name), value));
            }
            Stmt::Assign(s) => {
                let value = self.emit_expr(&s.value)?;
                self.emit_line(&format!("{} = {};", c_ident(&s.name), value));
            }
            Stmt::Return(s) => {
                if let Some(value) = &s.value {
                    let v = self.emit_expr(value)?;
                    self.emit_line(&format!("return {};", v));
                } else {
                    self.emit_line("return;");
                }
            }
            Stmt::If(s) => {
                let cond = self.emit_expr(&s.condition)?;
                self.emit_line(&format!("if ({}) {{", cond));
                self.indent += 1;
                for st in &s.then_block.stmts {
                    self.emit_stmt(st)?;
                }
                self.indent -= 1;
                if let Some(else_block) = &s.else_block {
                    if else_block.stmts.len() == 1 {
                        if let Stmt::If(nested) = &else_block.stmts[0] {
                            let nested_cond = self.emit_expr(&nested.condition)?;
                            self.emit_line(&format!("}} else if ({}) {{", nested_cond));
                            self.indent += 1;
                            for st in &nested.then_block.stmts {
                                self.emit_stmt(st)?;
                            }
                            self.indent -= 1;
                            if let Some(nested_else) = &nested.else_block {
                                self.emit_line("} else {");
                                self.indent += 1;
                                for st in &nested_else.stmts {
                                    self.emit_stmt(st)?;
                                }
                                self.indent -= 1;
                                self.emit_line("}");
                                return Ok(());
                            }
                            self.emit_line("}");
                            return Ok(());
                        }
                    }
                    self.emit_line("} else {");
                    self.indent += 1;
                    for st in &else_block.stmts {
                        self.emit_stmt(st)?;
                    }
                    self.indent -= 1;
                    self.emit_line("}");
                } else {
                    self.emit_line("}");
                }
            }
            Stmt::While(s) => {
                let cond = self.emit_expr(&s.condition)?;
                self.emit_line(&format!("while ({}) {{", cond));
                self.indent += 1;
                for st in &s.body.stmts {
                    self.emit_stmt(st)?;
                }
                self.indent -= 1;
                self.emit_line("}");
            }
            Stmt::Match(s) => {
                self.emit_match(s)?;
            }
            Stmt::Break(_) => self.emit_line("break;"),
            Stmt::Continue(_) => self.emit_line("continue;"),
            Stmt::Expr(s) => {
                if let Some((name, args)) = self.as_print_call(&s.expr) {
                    self.emit_print_stmt(&name, args, s.expr.span)?;
                } else {
                    let expr = self.emit_expr(&s.expr)?;
                    self.emit_line(&format!("{};", expr));
                }
            }
        }
        Ok(())
    }

    fn emit_match(&mut self, s: &MatchStmt) -> Result<(), Diagnostic> {
        let expr = self.emit_expr(&s.expr)?;
        let ty = self.infer_c_type(&s.expr);
        self.tmp_counter += 1;
        let tmp = format!("__rump_match_{}", self.tmp_counter);
        self.emit_line("{");
        self.indent += 1;
        self.emit_line(&format!("{} {} = {};", ty, tmp, expr));

        let mut first = true;
        let mut opened = false;
        for arm in &s.arms {
            let cond = self.pattern_condition(&arm.pattern, &tmp, &ty)?;
            if let Some(cond) = cond {
                if first {
                    self.emit_line(&format!("if ({}) {{", cond));
                    first = false;
                    opened = true;
                } else {
                    self.emit_line(&format!("}} else if ({}) {{", cond));
                    opened = true;
                }
            } else {
                if first {
                    self.emit_line("{");
                    first = false;
                    opened = true;
                } else {
                    self.emit_line("} else {");
                    opened = true;
                }
            }
            self.indent += 1;
            self.push_scope();
            self.emit_pattern_bindings(&arm.pattern, &tmp, &ty)?;
            for st in &arm.body.stmts {
                self.emit_stmt(st)?;
            }
            self.pop_scope();
            self.indent -= 1;
        }
        if opened {
            self.emit_line("}");
        }
        self.indent -= 1;
        self.emit_line("}");
        Ok(())
    }

    fn pattern_condition(&self, pattern: &Pattern, tmp: &str, ty: &str) -> Result<Option<String>, Diagnostic> {
        match pattern {
            Pattern::Wildcard(_) => Ok(None),
            Pattern::Binding(_, _) => Ok(None),
            Pattern::Int(v, _) => Ok(Some(format!("{} == INT64_C({})", tmp, v))),
            Pattern::Bool(v, _) => Ok(Some(format!("{} == {}", tmp, if *v { "true" } else { "false" }))),
            Pattern::String(v, _) => Ok(Some(format!("strcmp({}, \"{}\") == 0", tmp, escape_c_string(v)))),
            Pattern::Path(path, _) => {
                let (enum_name, variant_name) = self.resolve_variant_pattern_name(path).ok_or_else(|| {
                    Diagnostic::error("E4006", format!("unknown variant pattern '{}'", path.join(".")), pattern_span_owned(pattern))
                })?;
                Ok(Some(format!("{}.tag == {}_{}", tmp, c_ident(&enum_name), c_ident(&variant_name))))
            }
            Pattern::Variant { path, .. } => {
                let (_, variant_name) = self.resolve_variant_pattern_name(path).ok_or_else(|| {
                    Diagnostic::error("E4006", format!("unknown variant pattern '{}'", path.join(".")), pattern_span_owned(pattern))
                })?;
                let enum_name = self.enum_name_for_variant(&variant_name).unwrap_or_default();
                Ok(Some(format!("{}.tag == {}_{}", tmp, c_ident(&enum_name), c_ident(&variant_name))))
            }
        }
    }

    fn emit_pattern_bindings(&mut self, pattern: &Pattern, tmp: &str, _ty: &str) -> Result<(), Diagnostic> {
        match pattern {
            Pattern::Binding(name, _) => {
                let vty = self.lookup_var(tmp).unwrap_or_else(|| "int64_t".to_string());
                self.define_var(name.clone(), vty.clone());
                self.emit_line(&format!("{} {} = {};", vty, c_ident(name), tmp));
            }
            Pattern::Variant { path, fields, .. } => {
                let (enum_name, variant_name) = self.resolve_variant_pattern_name(path).ok_or_else(|| {
                    Diagnostic::error("E4007", format!("unknown variant pattern '{}'", path.join(".")), pattern_span_owned(pattern))
                })?;
                let enum_info = self.enums.get(&enum_name).cloned();
                if let Some(enum_info) = enum_info {
                    if let Some((_, field_types)) = enum_info.variants.iter().find(|(n, _)| n == &variant_name) {
                        for (i, (pat, fty)) in fields.iter().zip(field_types.iter()).enumerate() {
                            if let Pattern::Binding(name, _) = pat {
                                self.define_var(name.clone(), fty.clone());
                                self.emit_line(&format!(
                                    "{} {} = {}.data.{}._{};",
                                    fty,
                                    c_ident(name),
                                    tmp,
                                    c_ident(&variant_name),
                                    i
                                ));
                            } else if let Pattern::Wildcard(_) = pat {
                                // ignore
                            } else {
                                // nested patterns not supported in C backend v0
                                return Err(Diagnostic::error(
                                    "E4008",
                                    "nested match patterns are not supported by the C backend v0",
                                    pattern_span_owned(pat),
                                ));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn resolve_variant_pattern_name(&self, path: &[String]) -> Option<(String, String)> {
        if path.len() == 2 {
            let enum_name = &path[0];
            let variant_name = &path[1];
            if let Some(info) = self.enums.get(enum_name) {
                if info.variants.iter().any(|(n, _)| n == variant_name) {
                    return Some((enum_name.clone(), variant_name.clone()));
                }
            }
            None
        } else if path.len() == 1 {
            let variant_name = &path[0];
            let enum_name = self.variant_index.get(variant_name)?;
            return Some((enum_name.clone(), variant_name.clone()));
        } else {
            None
        }
    }

    fn enum_name_for_variant(&self, variant: &str) -> Option<String> {
        self.variant_index.get(variant).cloned()
    }

    fn resolve_enum_constructor(&self, callee: &Expr) -> Option<(String, String, Vec<String>)> {
        match &callee.kind {
            ExprKind::Field { object, name } => {
                if let ExprKind::Ident(enum_name) = &object.kind {
                    if let Some(info) = self.enums.get(enum_name) {
                        if let Some((_, fields)) = info.variants.iter().find(|(n, _)| n == name) {
                            return Some((enum_name.clone(), name.clone(), fields.clone()));
                        }
                    }
                }
                None
            }
            ExprKind::Ident(name) => {
                let enum_name = self.variant_index.get(name)?;
                let info = self.enums.get(enum_name)?;
                let (_, fields) = info.variants.iter().find(|(n, _)| n == name)?;
                Some((enum_name.clone(), name.clone(), fields.clone()))
            }
            _ => None,
        }
    }

    fn emit_expr(&mut self, expr: &Expr) -> Result<String, Diagnostic> {
        match &expr.kind {
            ExprKind::Int(v) => Ok(format!("INT64_C({})", v)),
            ExprKind::Float(v) => {
                if v.fract() == 0.0 {
                    Ok(format!("{:.1}", v))
                } else {
                    Ok(v.to_string())
                }
            }
            ExprKind::Bool(v) => Ok(if *v { "true".to_string() } else { "false".to_string() }),
            ExprKind::String(v) => Ok(format!("\"{}\"", escape_c_string(v))),
            ExprKind::Char(v) => Ok(format!("'{}'", escape_c_char(*v))),
            ExprKind::Ident(name) => Ok(c_ident(name)),
            ExprKind::Path(parts) => Ok(parts.join("_")),
            ExprKind::Call { callee, args } => {
                // enum variant constructor
                if let Some((enum_name, variant_name, field_types)) = self.resolve_enum_constructor(callee) {
                    let mut vals = Vec::new();
                    for arg in args {
                        vals.push(self.emit_expr(arg)?);
                    }
                    if field_types.is_empty() {
                        return Ok(format!("(({}){{ .tag = {}_{} }})", c_ident(&enum_name), c_ident(&enum_name), c_ident(&variant_name)));
                    }
                    let mut inner = Vec::new();
                    for (i, v) in vals.iter().enumerate() {
                        inner.push(format!("._{} = {}", i, v));
                    }
                    return Ok(format!(
                        "(({}){{ .tag = {}_{}, .data.{} = {{ {} }} }})",
                        c_ident(&enum_name),
                        c_ident(&enum_name),
                        c_ident(&variant_name),
                        c_ident(&variant_name),
                        inner.join(", ")
                    ));
                }

                let name = match &callee.kind {
                    ExprKind::Ident(n) => n.clone(),
                    ExprKind::Path(parts) => parts.join("."),
                    ExprKind::Field { object, name } => {
                        if let ExprKind::Ident(base) = &object.kind {
                            format!("{}.{}", base, name)
                        } else if let ExprKind::Path(parts) = &object.kind {
                            let mut p = parts.clone();
                            p.push(name.clone());
                            p.join(".")
                        } else {
                            return Err(Diagnostic::error(
                                "E4001",
                                "unsupported callee in C backend v0",
                                callee.span,
                            ));
                        }
                    }
                    _ => {
                        return Err(Diagnostic::error(
                            "E4001",
                            "unsupported callee in C backend v0",
                            callee.span,
                        ))
                    }
                };

                if name == "println" || name == "io.println" {
                    return self.emit_print_call(args, true, expr.span);
                }
                if name == "print" || name == "io.print" {
                    return self.emit_print_call(args, false, expr.span);
                }

                let mut out_args = Vec::new();
                for arg in args {
                    out_args.push(self.emit_expr(arg)?);
                }
                Ok(format!("{}({})", c_fn_name(&name), out_args.join(", ")))
            }
            ExprKind::Binary { op, left, right } => {
                let l = self.emit_expr(left)?;
                let r = self.emit_expr(right)?;
                let op_str = match op {
                    BinaryOp::Add => "+",
                    BinaryOp::Sub => "-",
                    BinaryOp::Mul => "*",
                    BinaryOp::Div => "/",
                    BinaryOp::Mod => "%",
                    BinaryOp::Eq => "==",
                    BinaryOp::NotEq => "!=",
                    BinaryOp::Lt => "<",
                    BinaryOp::LtEq => "<=",
                    BinaryOp::Gt => ">",
                    BinaryOp::GtEq => ">=",
                    BinaryOp::And => "&&",
                    BinaryOp::Or => "||",
                };
                Ok(format!("({} {} {})", l, op_str, r))
            }
            ExprKind::Unary { op, expr: inner } => {
                let v = self.emit_expr(inner)?;
                let op_str = match op {
                    UnaryOp::Neg => "-",
                    UnaryOp::Not => "!",
                };
                Ok(format!("({}{})", op_str, v))
            }
            ExprKind::Group(inner) => {
                let v = self.emit_expr(inner)?;
                Ok(format!("({})", v))
            }
            ExprKind::Field { object, name } => {
                // Enum unit variant: Enum.Variant
                if let ExprKind::Ident(enum_name) = &object.kind {
                    if let Some(info) = self.enums.get(enum_name) {
                        if info.variants.iter().any(|(n, _)| n == name) {
                            return Ok(format!("(({}){{ .tag = {}_{} }})", c_ident(enum_name), c_ident(enum_name), c_ident(name)));
                        }
                    }
                }
                let obj = self.emit_expr(object)?;
                Ok(format!("{}.{}", obj, c_ident(name)))
            }
            ExprKind::StructLit { path, fields } => {
                let type_name = path.join(".");
                let mut out_fields = Vec::new();
                for (name, value) in fields {
                    let v = self.emit_expr(value)?;
                    out_fields.push(format!(".{} = {}", c_ident(name), v));
                }
                Ok(format!("({}){{ {} }}", c_ident(&type_name), out_fields.join(", ")))
            }
        }
    }

    fn as_print_call<'a>(&self, expr: &'a Expr) -> Option<(String, &'a [Expr])> {
        if let ExprKind::Call { callee, args } = &expr.kind {
            let name = match &callee.kind {
                ExprKind::Ident(n) => n.clone(),
                ExprKind::Path(parts) => parts.join("."),
                ExprKind::Field { object, name } => {
                    if let ExprKind::Ident(base) = &object.kind {
                        format!("{}.{}", base, name)
                    } else if let ExprKind::Path(parts) = &object.kind {
                        let mut p = parts.clone();
                        p.push(name.clone());
                        p.join(".")
                    } else {
                        return None;
                    }
                }
                _ => return None,
            };
            if name == "println" || name == "print" || name == "io.println" || name == "io.print" {
                return Some((name, args.as_slice()));
            }
        }
        None
    }

    fn emit_print_stmt(&mut self, name: &str, args: &[Expr], span: Span) -> Result<(), Diagnostic> {
        let newline = name == "println" || name == "io.println";
        if args.is_empty() {
            if newline {
                self.emit_line("printf(\"\\n\");");
            }
            return Ok(());
        }

        for (i, arg) in args.iter().enumerate() {
            if i > 0 {
                self.emit_line("printf(\" \");");
            }
            let value = self.emit_expr(arg)?;
            let ty = self.infer_c_type(arg);
            let func = match ty.as_str() {
                "int64_t" => "rump_print_i64",
                "int32_t" => "rump_print_i64",
                "double" => "rump_print_f64",
                "bool" => "rump_print_bool",
                "const char*" => "rump_print_string",
                _ => {
                    return Err(Diagnostic::error(
                        "E4005",
                        format!("printing type '{}' is not supported by the C backend v0", ty),
                        span,
                    ));
                }
            };
            if func == "rump_print_i64" && ty == "int32_t" {
                self.emit_line(&format!("{}((int64_t){});", func, value));
            } else {
                self.emit_line(&format!("{}({});", func, value));
            }
        }

        if newline {
            self.emit_line("printf(\"\\n\");");
        }
        Ok(())
    }

    fn emit_print_call(&mut self, args: &[Expr], newline: bool, span: Span) -> Result<String, Diagnostic> {
        if args.len() != 1 {
            return Err(Diagnostic::error(
                "E4004",
                "print/println expects exactly 1 argument in C backend v0",
                span,
            ));
        }
        let arg = &args[0];
        let value = self.emit_expr(arg)?;
        let ty = self.infer_c_type(arg);
        let func = match (ty.as_str(), newline) {
            ("int64_t", true) => "rump_println_i64",
            ("int64_t", false) => "rump_print_i64",
            ("int32_t", true) => "rump_println_i64",
            ("int32_t", false) => "rump_print_i64",
            ("double", true) => "rump_println_f64",
            ("double", false) => "rump_print_f64",
            ("bool", true) => "rump_println_bool",
            ("bool", false) => "rump_print_bool",
            ("const char*", true) => "rump_println_string",
            ("const char*", false) => "rump_print_string",
            _ => {
                return Err(Diagnostic::error(
                    "E4005",
                    format!("printing type '{}' is not supported by the C backend v0", ty),
                    span,
                ));
            }
        };
        if (func == "rump_println_i64" || func == "rump_print_i64") && ty == "int32_t" {
            return Ok(format!("{}((int64_t){})", func, value));
        }
        Ok(format!("{}({})", func, value))
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define_var(&mut self, name: String, ty: String) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, ty);
        }
    }

    fn lookup_var(&self, name: &str) -> Option<String> {
        for scope in self.scopes.iter().rev() {
            if let Some(ty) = scope.get(name) {
                return Some(ty.clone());
            }
        }
        None
    }

    fn infer_c_type(&self, expr: &Expr) -> String {
        match &expr.kind {
            ExprKind::Int(_) => "int64_t".to_string(),
            ExprKind::Float(_) => "double".to_string(),
            ExprKind::Bool(_) => "bool".to_string(),
            ExprKind::String(_) => "const char*".to_string(),
            ExprKind::Char(_) => "char".to_string(),
            ExprKind::Ident(name) => self.lookup_var(name).unwrap_or_else(|| "int64_t".to_string()),
            ExprKind::Binary { op, left, .. } => match op {
                BinaryOp::Eq
                | BinaryOp::NotEq
                | BinaryOp::Lt
                | BinaryOp::LtEq
                | BinaryOp::Gt
                | BinaryOp::GtEq
                | BinaryOp::And
                | BinaryOp::Or => "bool".to_string(),
                _ => self.infer_c_type(left),
            },
            ExprKind::Unary { op, expr } => match op {
                UnaryOp::Not => "bool".to_string(),
                UnaryOp::Neg => self.infer_c_type(expr),
            },
            ExprKind::Group(inner) => self.infer_c_type(inner),
            ExprKind::StructLit { path, .. } => c_ident(&path.join(".")),
            ExprKind::Field { object, name } => {
                // enum unit variant
                if let ExprKind::Ident(enum_name) = &object.kind {
                    if let Some(info) = self.enums.get(enum_name) {
                        if info.variants.iter().any(|(n, _)| n == name) {
                            return c_ident(enum_name);
                        }
                    }
                }
                let obj_ty = self.infer_c_type(object);
                if let Some(fields) = self.struct_types.get(&obj_ty) {
                    for (fname, fty) in fields {
                        if fname == name {
                            return fty.clone();
                        }
                    }
                }
                "int64_t".to_string()
            }
            ExprKind::Call { callee, .. } => {
                // enum constructor
                if let Some((enum_name, _, _)) = self.resolve_enum_constructor(callee) {
                    return c_ident(&enum_name);
                }
                let name = match &callee.kind {
                    ExprKind::Ident(n) => n.clone(),
                    ExprKind::Path(parts) => parts.join("."),
                    ExprKind::Field { object, name } => {
                        if let ExprKind::Ident(base) = &object.kind {
                            format!("{}.{}", base, name)
                        } else if let ExprKind::Path(parts) = &object.kind {
                            let mut p = parts.clone();
                            p.push(name.clone());
                            p.join(".")
                        } else {
                            String::new()
                        }
                    }
                    _ => String::new(),
                };
                if name == "println" || name == "print" || name == "io.println" || name == "io.print" {
                    "void".to_string()
                } else {
                    self.function_returns.get(&name).cloned().unwrap_or_else(|| "int64_t".to_string())
                }
            }
            ExprKind::Path(_) => "int64_t".to_string(),
        }
    }

    fn emit_line(&mut self, line: &str) {
        for _ in 0..self.indent {
            self.output.push_str("    ");
        }
        self.output.push_str(line);
        self.output.push('\n');
    }
}

fn pattern_span_owned(p: &Pattern) -> Span {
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

fn c_type(t: &TypeRef) -> Result<String, Diagnostic> {
    match t {
        TypeRef::Named(name) => Ok(match name.as_str() {
            "i8" => "int8_t".to_string(),
            "i16" => "int16_t".to_string(),
            "i32" => "int32_t".to_string(),
            "i64" => "int64_t".to_string(),
            "u8" | "byte" => "uint8_t".to_string(),
            "u16" => "uint16_t".to_string(),
            "u32" => "uint32_t".to_string(),
            "u64" => "uint64_t".to_string(),
            "bool" => "bool".to_string(),
            "f32" => "float".to_string(),
            "f64" => "double".to_string(),
            "string" => "const char*".to_string(),
            "char" => "char".to_string(),
            "usize" => "size_t".to_string(),
            "isize" => "ptrdiff_t".to_string(),
            _ => c_ident(name),
        }),
        TypeRef::Unit => Ok("void".to_string()),
        TypeRef::Ptr { mutable, inner } => {
            let inner_ty = c_type(inner)?;
            if *mutable {
                Ok(format!("{}*", inner_ty))
            } else {
                Ok(format!("const {}*", inner_ty))
            }
        }
        TypeRef::Ref { mutable, inner } => {
            let inner_ty = c_type(inner)?;
            if *mutable {
                Ok(format!("{}*", inner_ty))
            } else {
                Ok(format!("const {}*", inner_ty))
            }
        }
        _ => Ok("int64_t".to_string()),
    }
}

fn c_fn_name(name: &str) -> String {
    if name == "main" {
        "rump_main".to_string()
    } else {
        c_ident(name)
    }
}

fn c_ident(name: &str) -> String {
    match name {
        "int" | "char" | "float" | "double" | "return" | "if" | "else" | "while" | "for" | "void"
        | "struct" | "typedef" | "const" | "static" | "break" | "continue" | "switch" | "case"
        | "default" | "signed" | "unsigned" | "long" | "short" | "union" | "enum" => format!("r_{}", name),
        _ => name.to_string(),
    }
}

fn escape_c_string(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_c_char(c: char) -> String {
    match c {
        '\\' => "\\\\".to_string(),
        '\'' => "\\'".to_string(),
        '\n' => "\\n".to_string(),
        '\r' => "\\r".to_string(),
        '\t' => "\\t".to_string(),
        _ => c.to_string(),
    }
}
