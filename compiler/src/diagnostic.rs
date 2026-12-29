use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub line: usize,
    pub col: usize,
    pub len: usize,
}

impl Span {
    pub fn new(line: usize, col: usize, len: usize) -> Self {
        Self { line, col, len }
    }

    pub fn point(line: usize, col: usize) -> Self {
        Self { line, col, len: 1 }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
}

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Level::Error => write!(f, "error"),
            Level::Warning => write!(f, "warning"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub level: Level,
    pub code: String,
    pub message: String,
    pub span: Span,
    pub note: Option<String>,
}

impl Diagnostic {
    pub fn error(code: impl Into<String>, message: impl Into<String>, span: Span) -> Self {
        Self {
            level: Level::Error,
            code: code.into(),
            message: message.into(),
            span,
            note: None,
        }
    }

    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }

    pub fn render(&self, source_name: &str, source: &str) -> String {
        let line_text = source
            .lines()
            .nth(self.span.line.saturating_sub(1))
            .unwrap_or("");
        let mut caret = String::new();
        for _ in 1..self.span.col {
            caret.push(' ');
        }
        let len = if self.span.len == 0 { 1 } else { self.span.len };
        for _ in 0..len {
            caret.push('^');
        }

        let mut out = format!(
            "{}[{}]: {}\n  --> {}:{}:{}\n   |\n{:>3} | {}\n   | {}",
            self.level,
            self.code,
            self.message,
            source_name,
            self.span.line,
            self.span.col,
            self.span.line,
            line_text,
            caret
        );
        if let Some(note) = &self.note {
            out.push_str(&format!("\n   = note: {}", note));
        }
        out
    }
}

pub fn render_diagnostics(items: &[Diagnostic], source_name: &str, source: &str) -> String {
    items
        .iter()
        .map(|d| d.render(source_name, source))
        .collect::<Vec<_>>()
        .join("\n\n")
}
