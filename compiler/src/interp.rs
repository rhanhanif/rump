use std::collections::HashMap;

use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    I64(i64),
    F64(f64),
    Bool(bool),
    String(String),
    Char(char),
    Struct {
        type_name: String,
        fields: HashMap<String, Value>,
    },
    Enum {
        enum_name: String,
        variant: String,
        values: Vec<Value>,
    },
    Unit,
}

impl Value {
    fn type_name(&self) -> String {
        match self {
            Value::I64(_) => "i32/i64".to_string(),
            Value::F64(_) => "f64".to_string(),
            Value::Bool(_) => "bool".to_string(),
            Value::String(_) => "string".to_string(),
            Value::Char(_) => "char".to_string(),
            Value::Struct { type_name, .. } => type_name.clone(),
            Value::Enum { enum_name, .. } => enum_name.clone(),
            Value::Unit => "unit".to_string(),
        }
    }

    fn display(&self) -> String {
        match self {
            Value::I64(v) => v.to_string(),
            Value::F64(v) => {
                if v.fract() == 0.0 {
                    format!("{:.1}", v)
                } else {
                    v.to_string()
                }
            }
            Value::Bool(v) => v.to_string(),
            Value::String(v) => v.clone(),
            Value::Char(v) => v.to_string(),
            Value::Struct { type_name, fields } => {
                let mut parts: Vec<(String, String)> = fields
                    .iter()
                    .map(|(k, v)| (k.clone(), v.display()))
                    .collect();
                parts.sort_by(|a, b| a.0.cmp(&b.0));
                let inner = parts
                    .into_iter()
                    .map(|(k, v)| format!("{}: {}", k, v))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("{} {{ {} }}", type_name, inner)
            }
            Value::Enum { enum_name, variant, values } => {
                if values.is_empty() {
                    format!("{}.{}", enum_name, variant)
                } else {
                    let inner = values.iter().map(|v| v.display()).collect::<Vec<_>>().join(", ");
                    format!("{}.{}({})", enum_name, variant, inner)
                }
            }
            Value::Unit => "()".to_string(),
        }
    }
}

#[derive(Debug)]
enum Control {
    None,
    Return(Value),
    Break,
    Continue,
}

#[derive(Clone)]
struct Function {
    params: Vec<String>,
    body: Block,
}

#[derive(Clone)]
struct EnumInfo {
    variants: HashMap<String, usize>, // variant name -> arity
}

pub struct Interpreter {
    functions: HashMap<String, Function>,
    enums: HashMap<String, EnumInfo>,
    variant_index: HashMap<String, String>, // variant -> enum name
    scopes: Vec<HashMap<String, Value>>,
    _output: Vec<String>,
}

impl Interpreter {
    pub fn new(program: &Program) -> Result<Self, Diagnostic> {
        let mut functions = HashMap::new();
        let mut enums = HashMap::new();
        let mut variant_index = HashMap::new();

        for item in &program.items {
            if let Item::Enum(e) = item {
                let mut variants = HashMap::new();
                for v in &e.variants {
                    variants.insert(v.name.clone(), v.fields.len());
                    variant_index.insert(v.name.clone(), e.name.clone());
                }
                enums.insert(e.name.clone(), EnumInfo { variants });
            }
        }

        for item in &program.items {
            if let Item::Function(f) = item {
                if functions.contains_key(&f.name) {
                    return Err(Diagnostic::error(
                        "E3001",
                        format!("duplicate function '{}'", f.name),
                        f.span,
                    ));
                }
                functions.insert(
                    f.name.clone(),
                    Function {
                        params: f.params.iter().map(|p| p.name.clone()).collect(),
                        body: f.body.clone(),
                    },
                );
            }
        }
        Ok(Self {
            functions,
            enums,
            variant_index,
            scopes: vec![HashMap::new()],
            _output: Vec::new(),
        })
    }

    pub fn run_main(&mut self) -> Result<i32, Diagnostic> {
        if !self.functions.contains_key("main") {
            return Err(Diagnostic::error(
                "E3002",
                "no 'main' function found",
                Span::point(1, 1),
            ));
        }
        let value = self.call_function("main", Vec::new(), Span::point(1, 1))?;
        match value {
            Value::Unit => Ok(0),
            Value::I64(v) => Ok(v as i32),
            _ => Err(Diagnostic::error(
                "E3003",
                format!("'main' must return 'i32' or nothing, found '{}'", value.type_name()),
                Span::point(1, 1),
            )),
        }
    }

    fn call_function(&mut self, name: &str, args: Vec<Value>, span: Span) -> Result<Value, Diagnostic> {
        let func = self
            .functions
            .get(name)
            .cloned()
            .ok_or_else(|| Diagnostic::error("E3004", format!("unknown function '{}'", name), span))?;

        if func.params.len() != args.len() {
            return Err(Diagnostic::error(
                "E3005",
                format!(
                    "function '{}' expects {} argument(s), found {}",
                    name,
                    func.params.len(),
                    args.len()
                ),
                span,
            ));
        }

        self.push_scope();
        for (param, arg) in func.params.iter().zip(args.into_iter()) {
            self.define(param.clone(), arg);
        }

        let control = self.exec_block(&func.body)?;
        self.pop_scope();

        match control {
            Control::Return(v) => Ok(v),
            Control::None => Ok(Value::Unit),
            Control::Break => Err(Diagnostic::error("E3028", "'break' used outside of a loop", span)),
            Control::Continue => Err(Diagnostic::error("E3029", "'continue' used outside of a loop", span)),
        }
    }

    fn exec_block(&mut self, block: &Block) -> Result<Control, Diagnostic> {
        self.push_scope();
        for stmt in &block.stmts {
            let control = self.exec_stmt(stmt)?;
            match control {
                Control::Return(_) | Control::Break | Control::Continue => {
                    self.pop_scope();
                    return Ok(control);
                }
                Control::None => {}
            }
        }
        self.pop_scope();
        Ok(Control::None)
    }

    fn exec_stmt(&mut self, stmt: &Stmt) -> Result<Control, Diagnostic> {
        match stmt {
            Stmt::Let(s) => {
                let value = self.eval_expr(&s.value)?;
                self.define(s.name.clone(), value);
                Ok(Control::None)
            }
            Stmt::Assign(s) => {
                let value = self.eval_expr(&s.value)?;
                if !self.assign(&s.name, value) {
                    return Err(Diagnostic::error(
                        "E3006",
                        format!("unknown variable '{}'", s.name),
                        s.span,
                    ));
                }
                Ok(Control::None)
            }
            Stmt::Return(s) => {
                let value = if let Some(expr) = &s.value {
                    self.eval_expr(expr)?
                } else {
                    Value::Unit
                };
                Ok(Control::Return(value))
            }
            Stmt::If(s) => {
                let cond = self.eval_expr(&s.condition)?;
                match cond {
                    Value::Bool(true) => self.exec_block(&s.then_block),
                    Value::Bool(false) => {
                        if let Some(else_block) = &s.else_block {
                            self.exec_block(else_block)
                        } else {
                            Ok(Control::None)
                        }
                    }
                    _ => Err(Diagnostic::error(
                        "E3007",
                        "if condition must be a bool",
                        s.condition.span,
                    )),
                }
            }
            Stmt::While(s) => {
                loop {
                    let cond = self.eval_expr(&s.condition)?;
                    match cond {
                        Value::Bool(true) => {
                            let control = self.exec_block(&s.body)?;
                            match control {
                                Control::Return(_) => return Ok(control),
                                Control::Break => break,
                                Control::Continue => continue,
                                Control::None => {}
                            }
                        }
                        Value::Bool(false) => break,
                        _ => {
                            return Err(Diagnostic::error(
                                "E3008",
                                "while condition must be a bool",
                                s.condition.span,
                            ))
                        }
                    }
                }
                Ok(Control::None)
            }
            Stmt::Match(s) => {
                let value = self.eval_expr(&s.expr)?;
                for arm in &s.arms {
                    if let Some(bindings) = self.match_pattern(&arm.pattern, &value) {
                        self.push_scope();
                        for (name, val) in bindings {
                            self.define(name, val);
                        }
                        let control = self.exec_block(&arm.body)?;
                        self.pop_scope();
                        return Ok(control);
                    }
                }
                Err(Diagnostic::error(
                    "E3015",
                    "non-exhaustive match: no arm matched the value",
                    s.span,
                ))
            }
            Stmt::Break(_) => Ok(Control::Break),
            Stmt::Continue(_) => Ok(Control::Continue),
            Stmt::Expr(s) => {
                self.eval_expr(&s.expr)?;
                Ok(Control::None)
            }
        }
    }

    fn match_pattern(&self, pattern: &Pattern, value: &Value) -> Option<Vec<(String, Value)>> {
        match pattern {
            Pattern::Wildcard(_) => Some(Vec::new()),
            Pattern::Int(n, _) => match value {
                Value::I64(v) if v == n => Some(Vec::new()),
                _ => None,
            },
            Pattern::Bool(b, _) => match value {
                Value::Bool(v) if v == b => Some(Vec::new()),
                _ => None,
            },
            Pattern::String(s, _) => match value {
                Value::String(v) if v == s => Some(Vec::new()),
                _ => None,
            },
            Pattern::Binding(name, _) => Some(vec![(name.clone(), value.clone())]),
            Pattern::Path(path, _) => {
                let (enum_name, variant_name) = self.resolve_variant_pattern_name(path)?;
                match value {
                    Value::Enum {
                        enum_name: ve,
                        variant,
                        values,
                    } if ve == &enum_name && variant == &variant_name && values.is_empty() => Some(Vec::new()),
                    _ => None,
                }
            }
            Pattern::Variant { path, fields, .. } => {
                let (enum_name, variant_name) = self.resolve_variant_pattern_name(path)?;
                match value {
                    Value::Enum {
                        enum_name: ve,
                        variant,
                        values,
                    } if ve == &enum_name && variant == &variant_name && values.len() == fields.len() => {
                        let mut bindings = Vec::new();
                        for (pat, val) in fields.iter().zip(values.iter()) {
                            let mut sub = self.match_pattern(pat, val)?;
                            bindings.append(&mut sub);
                        }
                        Some(bindings)
                    }
                    _ => None,
                }
            }
        }
    }

    fn resolve_variant_pattern_name(&self, path: &[String]) -> Option<(String, String)> {
        if path.len() == 2 {
            let enum_name = &path[0];
            let variant_name = &path[1];
            if let Some(info) = self.enums.get(enum_name) {
                if info.variants.contains_key(variant_name) {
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

    fn eval_expr(&mut self, expr: &Expr) -> Result<Value, Diagnostic> {
        match &expr.kind {
            ExprKind::Int(v) => Ok(Value::I64(*v)),
            ExprKind::Float(v) => Ok(Value::F64(*v)),
            ExprKind::Bool(v) => Ok(Value::Bool(*v)),
            ExprKind::String(v) => Ok(Value::String(v.clone())),
            ExprKind::Char(v) => Ok(Value::Char(*v)),
            ExprKind::Ident(name) => self
                .lookup(name)
                .ok_or_else(|| Diagnostic::error("E3009", format!("unknown variable '{}'", name), expr.span)),
            ExprKind::Path(parts) => {
                Ok(Value::String(parts.join(".")))
            }
            ExprKind::Call { callee, args } => {
                // enum variant constructor: Enum.Variant(args)
                if let Some((enum_name, variant_name, arity)) = self.resolve_enum_constructor(callee) {
                    if arity != args.len() {
                        return Err(Diagnostic::error(
                            "E3016",
                            format!(
                                "variant '{}.{}' expects {} argument(s), found {}",
                                enum_name,
                                variant_name,
                                arity,
                                args.len()
                            ),
                            expr.span,
                        ));
                    }
                    let mut values = Vec::new();
                    for arg in args {
                        values.push(self.eval_expr(arg)?);
                    }
                    return Ok(Value::Enum {
                        enum_name,
                        variant: variant_name,
                        values,
                    });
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
                                "E3010",
                                "callee must be a function name in v0",
                                callee.span,
                            ));
                        }
                    }
                    _ => {
                        return Err(Diagnostic::error(
                            "E3010",
                            "callee must be a function name in v0",
                            callee.span,
                        ))
                    }
                };

                let mut values = Vec::new();
                for arg in args {
                    values.push(self.eval_expr(arg)?);
                }

                match name.as_str() {
                    "println" | "io.println" => {
                        let line = values
                            .iter()
                            .map(|v| v.display())
                            .collect::<Vec<_>>()
                            .join(" ");
                        println!("{}", line);
                        self._output.push(line);
                        Ok(Value::Unit)
                    }
                    "print" | "io.print" => {
                        let text = values
                            .iter()
                            .map(|v| v.display())
                            .collect::<Vec<_>>()
                            .join(" ");
                        print!("{}", text);
                        self._output.push(text);
                        Ok(Value::Unit)
                    }
                    _ => self.call_function(&name, values, expr.span),
                }
            }
            ExprKind::Binary { op, left, right } => {
                let l = self.eval_expr(left)?;
                let r = self.eval_expr(right)?;
                self.eval_binary(*op, l, r, expr.span)
            }
            ExprKind::Unary { op, expr: inner } => {
                let v = self.eval_expr(inner)?;
                match op {
                    UnaryOp::Neg => match v {
                        Value::I64(n) => Ok(Value::I64(-n)),
                        Value::F64(n) => Ok(Value::F64(-n)),
                        _ => Err(Diagnostic::error("E3011", "unary '-' expects a number", inner.span)),
                    },
                    UnaryOp::Not => match v {
                        Value::Bool(b) => Ok(Value::Bool(!b)),
                        _ => Err(Diagnostic::error("E3012", "logical '!' expects a bool", inner.span)),
                    },
                }
            }
            ExprKind::Field { object, name } => {
                // Enum unit variant: Enum.Variant
                if let ExprKind::Ident(enum_name) = &object.kind {
                    if let Some(info) = self.enums.get(enum_name) {
                        if let Some(arity) = info.variants.get(name) {
                            if *arity != 0 {
                                return Err(Diagnostic::error(
                                    "E3017",
                                    format!("variant '{}.{}' expects payload fields", enum_name, name),
                                    expr.span,
                                ));
                            }
                            return Ok(Value::Enum {
                                enum_name: enum_name.clone(),
                                variant: name.clone(),
                                values: Vec::new(),
                            });
                        }
                    }
                }

                let value = self.eval_expr(object)?;
                match value {
                    Value::Struct { fields, type_name } => fields.get(name).cloned().ok_or_else(|| {
                        Diagnostic::error(
                            "E3013",
                            format!("type '{}' has no field '{}'", type_name, name),
                            expr.span,
                        )
                    }),
                    _ => Err(Diagnostic::error(
                        "E3014",
                        format!("cannot access field '{}' on '{}'", name, value.type_name()),
                        expr.span,
                    )),
                }
            }
            ExprKind::StructLit { path, fields } => {
                let type_name = path.join(".");
                let mut values = HashMap::new();
                for (name, value_expr) in fields {
                    let value = self.eval_expr(value_expr)?;
                    values.insert(name.clone(), value);
                }
                Ok(Value::Struct { type_name, fields: values })
            }
            ExprKind::Group(inner) => self.eval_expr(inner),
        }
    }

    fn resolve_enum_constructor(&self, callee: &Expr) -> Option<(String, String, usize)> {
        match &callee.kind {
            ExprKind::Field { object, name } => {
                if let ExprKind::Ident(enum_name) = &object.kind {
                    if let Some(info) = self.enums.get(enum_name) {
                        if let Some(arity) = info.variants.get(name) {
                            return Some((enum_name.clone(), name.clone(), *arity));
                        }
                    }
                }
                None
            }
            ExprKind::Ident(name) => {
                let enum_name = self.variant_index.get(name)?;
                let info = self.enums.get(enum_name)?;
                let arity = info.variants.get(name)?;
                Some((enum_name.clone(), name.clone(), *arity))
            }
            _ => None,
        }
    }

    fn eval_binary(&self, op: BinaryOp, left: Value, right: Value, span: Span) -> Result<Value, Diagnostic> {
        match op {
            BinaryOp::Add => match (left, right) {
                (Value::I64(a), Value::I64(b)) => Ok(Value::I64(a + b)),
                (Value::F64(a), Value::F64(b)) => Ok(Value::F64(a + b)),
                (Value::String(a), Value::String(b)) => Ok(Value::String(a + &b)),
                (Value::String(a), b) => Ok(Value::String(a + &b.display())),
                (a, Value::String(b)) => Ok(Value::String(a.display() + &b)),
                (a, b) => Err(Diagnostic::error(
                    "E3018",
                    format!("'+' not supported for '{}' and '{}'", a.type_name(), b.type_name()),
                    span,
                )),
            },
            BinaryOp::Sub => match (left, right) {
                (Value::I64(a), Value::I64(b)) => Ok(Value::I64(a - b)),
                (Value::F64(a), Value::F64(b)) => Ok(Value::F64(a - b)),
                _ => Err(Diagnostic::error("E3019", "'-' expects numeric operands", span)),
            },
            BinaryOp::Mul => match (left, right) {
                (Value::I64(a), Value::I64(b)) => Ok(Value::I64(a * b)),
                (Value::F64(a), Value::F64(b)) => Ok(Value::F64(a * b)),
                _ => Err(Diagnostic::error("E3020", "'*' expects numeric operands", span)),
            },
            BinaryOp::Div => match (left, right) {
                (Value::I64(_), Value::I64(0)) => Err(Diagnostic::error("E3021", "division by zero", span)),
                (Value::I64(a), Value::I64(b)) => Ok(Value::I64(a / b)),
                (Value::F64(a), Value::F64(b)) => Ok(Value::F64(a / b)),
                _ => Err(Diagnostic::error("E3022", "'/' expects numeric operands", span)),
            },
            BinaryOp::Mod => match (left, right) {
                (Value::I64(_), Value::I64(0)) => Err(Diagnostic::error("E3023", "modulo by zero", span)),
                (Value::I64(a), Value::I64(b)) => Ok(Value::I64(a % b)),
                _ => Err(Diagnostic::error("E3024", "'%' expects integer operands", span)),
            },
            BinaryOp::Eq => Ok(Value::Bool(self.eq_value(&left, &right))),
            BinaryOp::NotEq => Ok(Value::Bool(!self.eq_value(&left, &right))),
            BinaryOp::Lt => self.cmp_numeric(left, right, span, |a, b| a < b, |a, b| a < b),
            BinaryOp::LtEq => self.cmp_numeric(left, right, span, |a, b| a <= b, |a, b| a <= b),
            BinaryOp::Gt => self.cmp_numeric(left, right, span, |a, b| a > b, |a, b| a > b),
            BinaryOp::GtEq => self.cmp_numeric(left, right, span, |a, b| a >= b, |a, b| a >= b),
            BinaryOp::And => match (left, right) {
                (Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(a && b)),
                _ => Err(Diagnostic::error("E3025", "'&&' expects bool operands", span)),
            },
            BinaryOp::Or => match (left, right) {
                (Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(a || b)),
                _ => Err(Diagnostic::error("E3026", "'||' expects bool operands", span)),
            },
        }
    }

    fn eq_value(&self, a: &Value, b: &Value) -> bool {
        match (a, b) {
            (Value::I64(x), Value::I64(y)) => x == y,
            (Value::F64(x), Value::F64(y)) => x == y,
            (Value::Bool(x), Value::Bool(y)) => x == y,
            (Value::String(x), Value::String(y)) => x == y,
            (Value::Char(x), Value::Char(y)) => x == y,
            (Value::Unit, Value::Unit) => true,
            _ => false,
        }
    }

    fn cmp_numeric(
        &self,
        left: Value,
        right: Value,
        span: Span,
        cmp_i: fn(i64, i64) -> bool,
        cmp_f: fn(f64, f64) -> bool,
    ) -> Result<Value, Diagnostic> {
        match (left, right) {
            (Value::I64(a), Value::I64(b)) => Ok(Value::Bool(cmp_i(a, b))),
            (Value::F64(a), Value::F64(b)) => Ok(Value::Bool(cmp_f(a, b))),
            _ => Err(Diagnostic::error("E3027", "comparison expects numeric operands of the same type", span)),
        }
    }

    fn push_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    fn pop_scope(&mut self) {
        self.scopes.pop();
    }

    fn define(&mut self, name: String, value: Value) {
        if let Some(scope) = self.scopes.last_mut() {
            scope.insert(name, value);
        }
    }

    fn assign(&mut self, name: &str, value: Value) -> bool {
        for scope in self.scopes.iter_mut().rev() {
            if scope.contains_key(name) {
                scope.insert(name.to_string(), value);
                return true;
            }
        }
        false
    }

    fn lookup(&self, name: &str) -> Option<Value> {
        for scope in self.scopes.iter().rev() {
            if let Some(value) = scope.get(name) {
                return Some(value.clone());
            }
        }
        None
    }
}
