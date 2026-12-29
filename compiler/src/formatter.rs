use crate::ast::*;

pub fn format_program(program: &Program) -> String {
    let mut out = String::new();

    if let Some(module) = &program.module {
        out.push_str("mod ");
        out.push_str(&module.path.join("."));
        out.push('\n');
    }

    if !program.uses.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        for u in &program.uses {
            out.push_str("use ");
            out.push_str(&u.path.join("."));
            out.push('\n');
        }
    }

    for item in &program.items {
        if !out.is_empty() {
            out.push('\n');
        }
        format_item(&mut out, item, 0);
    }

    // Ensure trailing newline
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

fn indent(out: &mut String, level: usize) {
    for _ in 0..level {
        out.push_str("    ");
    }
}

fn format_item(out: &mut String, item: &Item, level: usize) {
    match item {
        Item::Function(f) => format_function(out, f, level),
        Item::Type(t) => format_type_decl(out, t, level),
        Item::Enum(e) => format_enum_decl(out, e, level),
        Item::Const(c) => format_const_decl(out, c, level),
    }
}

fn format_function(out: &mut String, f: &FnDecl, level: usize) {
    indent(out, level);
    if f.is_pub {
        out.push_str("pub ");
    }
    if f.is_unsafe {
        out.push_str("unsafe ");
    }
    out.push_str("fn ");
    out.push_str(&f.name);
    out.push('(');
    for (i, p) in f.params.iter().enumerate() {
        if i > 0 {
            out.push_str(", ");
        }
        out.push_str(&p.name);
        out.push_str(": ");
        out.push_str(&format_type(&p.ty));
    }
    out.push(')');
    if let Some(ret) = &f.return_type {
        out.push_str(" -> ");
        out.push_str(&format_type(ret));
    }
    out.push(' ');
    format_block(out, &f.body, level);
    out.push('\n');
}

fn format_type_decl(out: &mut String, t: &TypeDecl, level: usize) {
    indent(out, level);
    if t.is_pub {
        out.push_str("pub ");
    }
    out.push_str("type ");
    out.push_str(&t.name);
    out.push_str(" {\n");
    for field in &t.fields {
        indent(out, level + 1);
        if field.is_pub {
            out.push_str("pub ");
        }
        out.push_str(&field.name);
        out.push_str(": ");
        out.push_str(&format_type(&field.ty));
        out.push('\n');
    }
    indent(out, level);
    out.push_str("}\n");
}

fn format_enum_decl(out: &mut String, e: &EnumDecl, level: usize) {
    indent(out, level);
    if e.is_pub {
        out.push_str("pub ");
    }
    out.push_str("enum ");
    out.push_str(&e.name);
    out.push_str(" {\n");
    for v in &e.variants {
        indent(out, level + 1);
        out.push_str(&v.name);
        if !v.fields.is_empty() {
            out.push('(');
            for (i, f) in v.fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format_type(f));
            }
            out.push(')');
        }
        out.push('\n');
    }
    indent(out, level);
    out.push_str("}\n");
}

fn format_const_decl(out: &mut String, c: &ConstDecl, level: usize) {
    indent(out, level);
    if c.is_pub {
        out.push_str("pub ");
    }
    out.push_str("const ");
    out.push_str(&c.name);
    out.push_str(": ");
    out.push_str(&format_type(&c.ty));
    out.push_str(" = ");
    out.push_str(&format_expr(&c.value));
    out.push('\n');
}

fn format_block(out: &mut String, block: &Block, level: usize) {
    out.push_str("{\n");
    for stmt in &block.stmts {
        format_stmt(out, stmt, level + 1);
    }
    indent(out, level);
    out.push('}');
}

fn format_stmt(out: &mut String, stmt: &Stmt, level: usize) {
    match stmt {
        Stmt::Let(s) => {
            indent(out, level);
            out.push_str("let ");
            if s.mutable {
                out.push_str("mut ");
            }
            out.push_str(&s.name);
            if let Some(ty) = &s.ty {
                out.push_str(": ");
                out.push_str(&format_type(ty));
            }
            out.push_str(" = ");
            out.push_str(&format_expr(&s.value));
            out.push('\n');
        }
        Stmt::Assign(s) => {
            indent(out, level);
            out.push_str(&s.name);
            out.push_str(" = ");
            out.push_str(&format_expr(&s.value));
            out.push('\n');
        }
        Stmt::Return(s) => {
            indent(out, level);
            out.push_str("return");
            if let Some(v) = &s.value {
                out.push(' ');
                out.push_str(&format_expr(v));
            }
            out.push('\n');
        }
        Stmt::If(s) => {
            indent(out, level);
            format_if(out, s, level);
            out.push('\n');
        }
        Stmt::While(s) => {
            indent(out, level);
            out.push_str("while ");
            out.push_str(&format_expr(&s.condition));
            out.push(' ');
            format_block(out, &s.body, level);
            out.push('\n');
        }
        Stmt::Match(s) => {
            indent(out, level);
            out.push_str("match ");
            out.push_str(&format_expr(&s.expr));
            out.push_str(" {\n");
            for arm in &s.arms {
                indent(out, level + 1);
                out.push_str(&format_pattern(&arm.pattern));
                out.push_str(" => ");
                format_block(out, &arm.body, level + 1);
                out.push('\n');
            }
            indent(out, level);
            out.push_str("}\n");
        }
        Stmt::Break(_) => {
            indent(out, level);
            out.push_str("break\n");
        }
        Stmt::Continue(_) => {
            indent(out, level);
            out.push_str("continue\n");
        }
        Stmt::Expr(s) => {
            indent(out, level);
            out.push_str(&format_expr(&s.expr));
            out.push('\n');
        }
    }
}

fn format_if(out: &mut String, s: &IfStmt, level: usize) {
    out.push_str("if ");
    out.push_str(&format_expr(&s.condition));
    out.push(' ');
    format_block(out, &s.then_block, level);
    if let Some(else_block) = &s.else_block {
        if else_block.stmts.len() == 1 {
            if let Stmt::If(nested) = &else_block.stmts[0] {
                out.push_str(" else ");
                format_if(out, nested, level);
                return;
            }
        }
        out.push_str(" else ");
        format_block(out, else_block, level);
    }
}

fn format_pattern(p: &Pattern) -> String {
    match p {
        Pattern::Wildcard(_) => "_".to_string(),
        Pattern::Int(v, _) => v.to_string(),
        Pattern::Bool(v, _) => v.to_string(),
        Pattern::String(v, _) => format!("\"{}\"", escape_string(v)),
        Pattern::Binding(name, _) => name.clone(),
        Pattern::Path(parts, _) => parts.join("."),
        Pattern::Variant { path, fields, .. } => {
            let mut out = path.join(".");
            out.push('(');
            for (i, f) in fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format_pattern(f));
            }
            out.push(')');
            out
        }
    }
}

fn format_expr(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Int(v) => v.to_string(),
        ExprKind::Float(v) => {
            if v.fract() == 0.0 {
                format!("{:.1}", v)
            } else {
                v.to_string()
            }
        }
        ExprKind::Bool(v) => v.to_string(),
        ExprKind::String(v) => format!("\"{}\"", escape_string(v)),
        ExprKind::Char(v) => format!("'{}'", escape_char(*v)),
        ExprKind::Ident(name) => name.clone(),
        ExprKind::Path(parts) => parts.join("."),
        ExprKind::Call { callee, args } => {
            let mut out = format_expr(callee);
            out.push('(');
            for (i, a) in args.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(&format_expr(a));
            }
            out.push(')');
            out
        }
        ExprKind::Binary { op, left, right } => {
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
            format!("{} {} {}", format_expr(left), op_str, format_expr(right))
        }
        ExprKind::Unary { op, expr } => {
            let op_str = match op {
                UnaryOp::Neg => "-",
                UnaryOp::Not => "!",
            };
            format!("{}{}", op_str, format_expr(expr))
        }
        ExprKind::Field { object, name } => {
            format!("{}.{}", format_expr(object), name)
        }
        ExprKind::StructLit { path, fields } => {
            let mut out = path.join(".");
            out.push_str(" { ");
            for (i, (name, value)) in fields.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                out.push_str(name);
                out.push_str(": ");
                out.push_str(&format_expr(value));
            }
            out.push_str(" }");
            out
        }
        ExprKind::Group(inner) => format!("({})", format_expr(inner)),
    }
}

fn format_type(t: &TypeRef) -> String {
    match t {
        TypeRef::Named(name) => name.clone(),
        TypeRef::Generic(name, args) => {
            let inner = args.iter().map(format_type).collect::<Vec<_>>().join(", ");
            format!("{}[{}]", name, inner)
        }
        TypeRef::Array(inner, n) => format!("[{}; {}]", format_type(inner), n),
        TypeRef::Slice(inner) => format!("Slice[{}]", format_type(inner)),
        TypeRef::Tuple(items) => {
            let inner = items.iter().map(format_type).collect::<Vec<_>>().join(", ");
            format!("({})", inner)
        }
        TypeRef::Ref { mutable, inner } => {
            if *mutable {
                format!("ref mut {}", format_type(inner))
            } else {
                format!("ref {}", format_type(inner))
            }
        }
        TypeRef::Ptr { mutable, inner } => {
            if *mutable {
                format!("*mut {}", format_type(inner))
            } else {
                format!("*{}", format_type(inner))
            }
        }
        TypeRef::Unit => "unit".to_string(),
    }
}

fn escape_string(s: &str) -> String {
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

fn escape_char(c: char) -> String {
    match c {
        '\\' => "\\\\".to_string(),
        '\'' => "\\'".to_string(),
        '\n' => "\\n".to_string(),
        '\r' => "\\r".to_string(),
        '\t' => "\\t".to_string(),
        _ => c.to_string(),
    }
}
