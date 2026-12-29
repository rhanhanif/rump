use std::collections::HashSet;

use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};

pub struct CCodegen {
    output: String,
    indent: usize,
    functions: HashSet<String>,
    tmp_counter: usize,
}

impl CCodegen {
    pub fn new(program: &Program) -> Self {
        let mut functions = HashSet::new();
        for item in &program.items {
            if let Item::Function(f) = item {
                functions.insert(f.name.clone());
            }
        }
        Self {
            output: String::new(),
            indent: 0,
            functions,
            tmp_counter: 0,
        }
    }

    pub fn generate(mut self, program: &Program) -> Result<String, Diagnostic> {
        self.emit_line("#include <stdio.h>");
        self.emit_line("#include <stdint.h>");
        self.emit_line("#include <inttypes.h>");
        self.emit_line("#include <stdbool.h>");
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
            // If RUMP main returns i32, use it. Otherwise call and return 0.
            let main_ret_is_i32 = program.items.iter().any(|item| match item {
                Item::Function(f) if f.name == "main" => matches!(&f.return_type, Some(TypeRef::Named(n)) if n == "i32" || n == "i64"),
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

    fn emit_function(&mut self, f: &FnDecl) -> Result<(), Diagnostic> {
        let sig = self.function_signature(f)?;
        self.emit_line(&format!("{} {{", sig));
        self.indent += 1;
        for stmt in &f.body.stmts {
            self.emit_stmt(stmt)?;
        }
        if f.return_type.is_none() {
            // ensure void functions end cleanly
        }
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
            Stmt::Break(_) => self.emit_line("break;"),
            Stmt::Continue(_) => self.emit_line("continue;"),
            Stmt::Expr(s) => {
                let expr = self.emit_expr(&s.expr)?;
                self.emit_line(&format!("{};", expr));
            }
        }
        Ok(())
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
                let name = match &callee.kind {
                    ExprKind::Ident(n) => n.clone(),
                    ExprKind::Path(parts) => parts.join("."),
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
            ExprKind::Field { .. } => Err(Diagnostic::error(
                "E4002",
                "field access is not supported by the C backend v0",
                expr.span,
            )),
            ExprKind::StructLit { .. } => Err(Diagnostic::error(
                "E4003",
                "struct literals are not supported by the C backend v0",
                expr.span,
            )),
        }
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
            ("double", true) => "rump_println_f64",
            ("double", false) => "rump_print_f64",
            ("bool", true) => "rump_println_bool",
            ("bool", false) => "rump_print_bool",
            ("const char*", true) => "rump_println_string",
            ("const char*", false) => "rump_print_string",
            _ if newline => "rump_println_i64",
            _ => "rump_print_i64",
        };
        Ok(format!("{}({})", func, value))
    }

    fn infer_c_type(&self, expr: &Expr) -> String {
        match &expr.kind {
            ExprKind::Int(_) => "int64_t".to_string(),
            ExprKind::Float(_) => "double".to_string(),
            ExprKind::Bool(_) => "bool".to_string(),
            ExprKind::String(_) => "const char*".to_string(),
            ExprKind::Char(_) => "char".to_string(),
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
            _ => "int64_t".to_string(),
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
            _ => "int64_t".to_string(),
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
    // avoid C keywords in a minimal way
    match name {
        "int" | "char" | "float" | "double" | "return" | "if" | "else" | "while" | "for" | "void" => format!("r_{}", name),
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
