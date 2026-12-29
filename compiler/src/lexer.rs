use crate::diagnostic::{Diagnostic, Span};

#[derive(Debug, Clone, PartialEq)]
pub enum TokenKind {
    // literals / identifiers
    Ident(String),
    Int(i64),
    Float(f64),
    String(String),
    Char(char),

    // keywords
    Fn,
    Let,
    Mut,
    Type,
    Enum,
    Trait,
    Impl,
    Mod,
    Use,
    Pub,
    Return,
    If,
    Else,
    Match,
    For,
    While,
    Break,
    Continue,
    True,
    False,
    Unsafe,
    Asm,
    Comptime,
    As,
    Own,
    Ref,
    Extern,
    Const,

    // operators / punctuation
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Eq,
    EqEq,
    Bang,
    BangEq,
    Lt,
    LtEq,
    Gt,
    GtEq,
    AndAnd,
    OrOr,
    PlusEq,
    MinusEq,
    StarEq,
    SlashEq,
    PercentEq,
    Arrow,
    FatArrow,
    Dot,
    Comma,
    Colon,
    ColonColon,
    Question,
    LParen,
    RParen,
    LBrace,
    RBrace,
    LBracket,
    RBracket,

    Newline,
    Eof,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

impl Token {
    pub fn new(kind: TokenKind, span: Span) -> Self {
        Self { kind, span }
    }
}

pub struct Lexer<'a> {
    src: &'a [u8],
    pos: usize,
    line: usize,
    col: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(source: &'a str) -> Self {
        let bytes = source.as_bytes();
        let pos = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { 3 } else { 0 };
        Self {
            src: bytes,
            pos,
            line: 1,
            col: 1,
        }
    }

    pub fn tokenize(mut self) -> Result<Vec<Token>, Vec<Diagnostic>> {
        let mut tokens = Vec::new();
        let mut errors = Vec::new();

        while !self.is_eof() {
            let ch = self.peek();
            match ch {
                b' ' | b'\t' | b'\r' => {
                    self.advance();
                }
                b'\n' => {
                    let span = Span::new(self.line, self.col, 1);
                    tokens.push(Token::new(TokenKind::Newline, span));
                    self.advance_line();
                }
                b'/' if self.peek_next() == Some(b'/') => {
                    while !self.is_eof() && self.peek() != b'\n' {
                        self.advance();
                    }
                }
                b'/' if self.peek_next() == Some(b'*') => {
                    let start_line = self.line;
                    let start_col = self.col;
                    self.advance();
                    self.advance();
                    let mut closed = false;
                    while !self.is_eof() {
                        if self.peek() == b'*' && self.peek_next() == Some(b'/') {
                            self.advance();
                            self.advance();
                            closed = true;
                            break;
                        }
                        if self.peek() == b'\n' {
                            self.advance_line();
                        } else {
                            self.advance();
                        }
                    }
                    if !closed {
                        errors.push(Diagnostic::error(
                            "E0001",
                            "unterminated block comment",
                            Span::new(start_line, start_col, 2),
                        ));
                    }
                }
                b'"' => match self.read_string() {
                    Ok(tok) => tokens.push(tok),
                    Err(d) => errors.push(d),
                },
                b'\'' => match self.read_char() {
                    Ok(tok) => tokens.push(tok),
                    Err(d) => errors.push(d),
                },
                b'0'..=b'9' => match self.read_number() {
                    Ok(tok) => tokens.push(tok),
                    Err(d) => errors.push(d),
                },
                b'a'..=b'z' | b'A'..=b'Z' | b'_' => tokens.push(self.read_ident_or_keyword()),
                _ => {
                    if let Some(tok) = self.read_symbol() {
                        tokens.push(tok);
                    } else {
                        let span = Span::new(self.line, self.col, 1);
                        let ch = self.peek() as char;
                        errors.push(Diagnostic::error(
                            "E0002",
                            format!("unexpected character '{}'", ch),
                            span,
                        ));
                        self.advance();
                    }
                }
            }
        }

        tokens.push(Token::new(TokenKind::Eof, Span::new(self.line, self.col, 0)));
        if errors.is_empty() {
            Ok(tokens)
        } else {
            Err(errors)
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.src.len()
    }

    fn peek(&self) -> u8 {
        self.src[self.pos]
    }

    fn peek_next(&self) -> Option<u8> {
        self.src.get(self.pos + 1).copied()
    }

    fn advance(&mut self) -> u8 {
        let ch = self.src[self.pos];
        self.pos += 1;
        self.col += 1;
        ch
    }

    fn advance_line(&mut self) {
        self.pos += 1;
        self.line += 1;
        self.col = 1;
    }

    fn read_ident_or_keyword(&mut self) -> Token {
        let start = self.pos;
        let line = self.line;
        let col = self.col;
        while !self.is_eof() {
            let ch = self.peek();
            if ch.is_ascii_alphanumeric() || ch == b'_' {
                self.advance();
            } else {
                break;
            }
        }
        let text = String::from_utf8_lossy(&self.src[start..self.pos]).to_string();
        let kind = match text.as_str() {
            "fn" => TokenKind::Fn,
            "let" => TokenKind::Let,
            "mut" => TokenKind::Mut,
            "type" => TokenKind::Type,
            "enum" => TokenKind::Enum,
            "trait" => TokenKind::Trait,
            "impl" => TokenKind::Impl,
            "mod" => TokenKind::Mod,
            "use" => TokenKind::Use,
            "pub" => TokenKind::Pub,
            "return" => TokenKind::Return,
            "if" => TokenKind::If,
            "else" => TokenKind::Else,
            "match" => TokenKind::Match,
            "for" => TokenKind::For,
            "while" => TokenKind::While,
            "break" => TokenKind::Break,
            "continue" => TokenKind::Continue,
            "true" => TokenKind::True,
            "false" => TokenKind::False,
            "unsafe" => TokenKind::Unsafe,
            "asm" => TokenKind::Asm,
            "comptime" => TokenKind::Comptime,
            "as" => TokenKind::As,
            "own" => TokenKind::Own,
            "ref" => TokenKind::Ref,
            "extern" => TokenKind::Extern,
            "const" => TokenKind::Const,
            _ => TokenKind::Ident(text),
        };
        Token::new(kind, Span::new(line, col, self.pos - start))
    }

    fn read_number(&mut self) -> Result<Token, Diagnostic> {
        let start = self.pos;
        let line = self.line;
        let col = self.col;
        let mut is_float = false;

        while !self.is_eof() {
            let ch = self.peek();
            if ch.is_ascii_digit() || ch == b'_' {
                self.advance();
            } else {
                break;
            }
        }

        if !self.is_eof() && self.peek() == b'.' && self.peek_next().is_some_and(|c| c.is_ascii_digit()) {
            is_float = true;
            self.advance(); // dot
            while !self.is_eof() {
                let ch = self.peek();
                if ch.is_ascii_digit() || ch == b'_' {
                    self.advance();
                } else {
                    break;
                }
            }
        }

        let raw = String::from_utf8_lossy(&self.src[start..self.pos]).replace('_', "");
        let span = Span::new(line, col, self.pos - start);
        if is_float {
            let value = raw.parse::<f64>().map_err(|_| {
                Diagnostic::error("E0003", format!("invalid float literal '{}'", raw), span)
            })?;
            Ok(Token::new(TokenKind::Float(value), span))
        } else {
            let value = raw.parse::<i64>().map_err(|_| {
                Diagnostic::error("E0004", format!("invalid integer literal '{}'", raw), span)
            })?;
            Ok(Token::new(TokenKind::Int(value), span))
        }
    }

    fn read_string(&mut self) -> Result<Token, Diagnostic> {
        let line = self.line;
        let col = self.col;
        self.advance(); // opening quote
        let mut value = String::new();
        while !self.is_eof() {
            let ch = self.peek();
            if ch == b'"' {
                self.advance();
                let span = Span::new(line, col, 2 + value.len());
                return Ok(Token::new(TokenKind::String(value), span));
            }
            if ch == b'\n' {
                return Err(Diagnostic::error(
                    "E0005",
                    "unterminated string literal",
                    Span::new(line, col, 1),
                ));
            }
            if ch == b'\\' {
                self.advance();
                if self.is_eof() {
                    return Err(Diagnostic::error(
                        "E0005",
                        "unterminated string literal",
                        Span::new(line, col, 1),
                    ));
                }
                let esc = self.advance();
                let decoded = match esc {
                    b'n' => '\n',
                    b'r' => '\r',
                    b't' => '\t',
                    b'\\' => '\\',
                    b'"' => '"',
                    b'\'' => '\'',
                    b'0' => '\0',
                    _ => {
                        return Err(Diagnostic::error(
                            "E0006",
                            format!("unknown escape '\\{}'", esc as char),
                            Span::new(self.line, self.col.saturating_sub(2), 2),
                        ))
                    }
                };
                value.push(decoded);
            } else {
                let c = self.advance();
                value.push(c as char);
            }
        }
        Err(Diagnostic::error(
            "E0005",
            "unterminated string literal",
            Span::new(line, col, 1),
        ))
    }

    fn read_char(&mut self) -> Result<Token, Diagnostic> {
        let line = self.line;
        let col = self.col;
        self.advance(); // opening quote
        if self.is_eof() {
            return Err(Diagnostic::error(
                "E0007",
                "unterminated char literal",
                Span::new(line, col, 1),
            ));
        }

        let ch = if self.peek() == b'\\' {
            self.advance();
            if self.is_eof() {
                return Err(Diagnostic::error(
                    "E0007",
                    "unterminated char literal",
                    Span::new(line, col, 1),
                ));
            }
            let esc = self.advance();
            match esc {
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'\\' => '\\',
                b'"' => '"',
                b'\'' => '\'',
                b'0' => '\0',
                _ => {
                    return Err(Diagnostic::error(
                        "E0006",
                        format!("unknown escape '\\{}'", esc as char),
                        Span::new(self.line, self.col.saturating_sub(2), 2),
                    ))
                }
            }
        } else {
            let c = self.advance();
            c as char
        };

        if self.is_eof() || self.peek() != b'\'' {
            return Err(Diagnostic::error(
                "E0007",
                "unterminated char literal",
                Span::new(line, col, 1),
            ));
        }
        self.advance(); // closing quote
        Ok(Token::new(TokenKind::Char(ch), Span::new(line, col, 3)))
    }

    fn read_symbol(&mut self) -> Option<Token> {
        let line = self.line;
        let col = self.col;
        let ch = self.peek();
        let next = self.peek_next();

        let (kind, len) = match (ch, next) {
            (b'-', Some(b'>')) => (TokenKind::Arrow, 2),
            (b'=', Some(b'>')) => (TokenKind::FatArrow, 2),
            (b'=', Some(b'=')) => (TokenKind::EqEq, 2),
            (b'!', Some(b'=')) => (TokenKind::BangEq, 2),
            (b'<', Some(b'=')) => (TokenKind::LtEq, 2),
            (b'>', Some(b'=')) => (TokenKind::GtEq, 2),
            (b'&', Some(b'&')) => (TokenKind::AndAnd, 2),
            (b'|', Some(b'|')) => (TokenKind::OrOr, 2),
            (b'+', Some(b'=')) => (TokenKind::PlusEq, 2),
            (b'-', Some(b'=')) => (TokenKind::MinusEq, 2),
            (b'*', Some(b'=')) => (TokenKind::StarEq, 2),
            (b'/', Some(b'=')) => (TokenKind::SlashEq, 2),
            (b'%', Some(b'=')) => (TokenKind::PercentEq, 2),
            (b':', Some(b':')) => (TokenKind::ColonColon, 2),
            (b'+', _) => (TokenKind::Plus, 1),
            (b'-', _) => (TokenKind::Minus, 1),
            (b'*', _) => (TokenKind::Star, 1),
            (b'/', _) => (TokenKind::Slash, 1),
            (b'%', _) => (TokenKind::Percent, 1),
            (b'=', _) => (TokenKind::Eq, 1),
            (b'!', _) => (TokenKind::Bang, 1),
            (b'<', _) => (TokenKind::Lt, 1),
            (b'>', _) => (TokenKind::Gt, 1),
            (b'.', _) => (TokenKind::Dot, 1),
            (b',', _) => (TokenKind::Comma, 1),
            (b':', _) => (TokenKind::Colon, 1),
            (b'?', _) => (TokenKind::Question, 1),
            (b'(', _) => (TokenKind::LParen, 1),
            (b')', _) => (TokenKind::RParen, 1),
            (b'{', _) => (TokenKind::LBrace, 1),
            (b'}', _) => (TokenKind::RBrace, 1),
            (b'[', _) => (TokenKind::LBracket, 1),
            (b']', _) => (TokenKind::RBracket, 1),
            _ => return None,
        };

        for _ in 0..len {
            self.advance();
        }
        Some(Token::new(kind, Span::new(line, col, len)))
    }
}
