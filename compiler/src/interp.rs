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
            Value::Unit => "()".to_string(),
        }
    }
}

#[derive(Debug)]
enum Control {
    None,
    Return(Value),
}

#[derive(Clone)]
struct Function {
    params: Vec<String>,
    body: Block,
}

pub struct Interpreter {
    functions: HashMap<String, Function>,
    scopes: Vec<HashMap<String, Value>>,
    _output: Vec<String>,
}

impl Interpreter {
    pub fn new(program: &Program) -> Result<Self, Diagnostic> {
        let mut functions = HashMap::new();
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
        }
    }

    fn exec_block(&mut self, block: &Block) -> Result<Control, Diagnostic> {
        self.push_scope();
        for stmt in &block.stmts {
            let control = self.exec_stmt(stmt)?;
            if matches!(control, Control::Return(_)) {
                self.pop_scope();
                return Ok(control);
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
                            if matches!(control, Control::Return(_)) {
                                return Ok(control);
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
            Stmt::Break(_) => Ok(Control::None), // MVP: not fully implemented
            Stmt::Continue(_) => Ok(Control::None), // MVP: not fully implemented
            Stmt::Expr(s) => {
                self.eval_expr(&s.expr)?;
                Ok(Control::None)
            }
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

    fn eval_binary(&self, op: BinaryOp, left: Value, right: Value, span: Span) -> Result<Value, Diagnostic> {
        match op {
            BinaryOp::Add => match (left, right) {
                (Value::I64(a), Value::I64(b)) => Ok(Value::I64(a + b)),
                (Value::F64(a), Value::F64(b)) => Ok(Value::F64(a + b)),
                (Value::String(a), Value::String(b)) => Ok(Value::String(a + &b)),
                (Value::String(a), b) => Ok(Value::String(a + &b.display())),
                (a, Value::String(b)) => Ok(Value::String(a.display() + &b)),
                (a, b) => Err(Diagnostic::error(
                    "E3015",
                    format!("'+' not supported for '{}' and '{}'", a.type_name(), b.type_name()),
                    span,
                )),
            },
            BinaryOp::Sub => match (left, right) {
                (Value::I64(a), Value::I64(b)) => Ok(Value::I64(a - b)),
                (Value::F64(a), Value::F64(b)) => Ok(Value::F64(a - b)),
                _ => Err(Diagnostic::error("E3016", "'-' expects numeric operands", span)),
            },
            BinaryOp::Mul => match (left, right) {
                (Value::I64(a), Value::I64(b)) => Ok(Value::I64(a * b)),
                (Value::F64(a), Value::F64(b)) => Ok(Value::F64(a * b)),
                _ => Err(Diagnostic::error("E3017", "'*' expects numeric operands", span)),
            },
            BinaryOp::Div => match (left, right) {
                (Value::I64(_), Value::I64(0)) => Err(Diagnostic::error("E3018", "division by zero", span)),
                (Value::I64(a), Value::I64(b)) => Ok(Value::I64(a / b)),
                (Value::F64(a), Value::F64(b)) => Ok(Value::F64(a / b)),
                _ => Err(Diagnostic::error("E3019", "'/' expects numeric operands", span)),
            },
            BinaryOp::Mod => match (left, right) {
                (Value::I64(_), Value::I64(0)) => Err(Diagnostic::error("E3020", "modulo by zero", span)),
                (Value::I64(a), Value::I64(b)) => Ok(Value::I64(a % b)),
                _ => Err(Diagnostic::error("E3021", "'%' expects integer operands", span)),
            },
            BinaryOp::Eq => Ok(Value::Bool(self.eq_value(&left, &right))),
            BinaryOp::NotEq => Ok(Value::Bool(!self.eq_value(&left, &right))),
            BinaryOp::Lt => self.cmp_numeric(left, right, span, |a, b| a < b, |a, b| a < b),
            BinaryOp::LtEq => self.cmp_numeric(left, right, span, |a, b| a <= b, |a, b| a <= b),
            BinaryOp::Gt => self.cmp_numeric(left, right, span, |a, b| a > b, |a, b| a > b),
            BinaryOp::GtEq => self.cmp_numeric(left, right, span, |a, b| a >= b, |a, b| a >= b),
            BinaryOp::And => match (left, right) {
                (Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(a && b)),
                _ => Err(Diagnostic::error("E3022", "'&&' expects bool operands", span)),
            },
            BinaryOp::Or => match (left, right) {
                (Value::Bool(a), Value::Bool(b)) => Ok(Value::Bool(a || b)),
                _ => Err(Diagnostic::error("E3023", "'||' expects bool operands", span)),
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
            _ => Err(Diagnostic::error("E3024", "comparison expects numeric operands of the same type", span)),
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
