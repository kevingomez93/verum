//! Lex one immutable UTF-8 source. No file I/O, parsing or type conversion.

mod literal;
mod token;

pub use token::{Token, TokenKind};
use unicode_ident::{is_xid_continue, is_xid_start};
use verum_diagnostics::{Diagnostic, SourceFile, Span};

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Lexed {
    /// Includes exactly one final EOF, even if errors were recovered.
    pub tokens: Vec<Token>,
    pub errors: Vec<Diagnostic>,
}

pub fn lex(source: &SourceFile) -> Lexed {
    let mut lexer = Lexer {
        source,
        pos: 0,
        output: Lexed::default(),
    };
    while let Some(first) = lexer.bump() {
        let start = lexer.pos - first.len_utf8();
        if let Some(kind) = lexer.scan(start, first) {
            lexer.emit(start, kind);
        }
    }
    lexer.emit(lexer.pos, TokenKind::Eof);
    lexer.output
}

struct Lexer<'a> {
    source: &'a SourceFile,
    pos: usize,
    output: Lexed,
}

// Keep string and comment termination in sync with diagnostic line indexing.
fn line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\x0b' | '\x0c' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

impl Lexer<'_> {
    fn rest(&self) -> &str {
        &self.source.text()[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn take(&mut self, ch: char) -> bool {
        if self.peek() == Some(ch) {
            self.bump();
            true
        } else {
            false
        }
    }

    fn span(&self, start: usize) -> Span {
        self.source
            .span(start..self.pos)
            .expect("lexer cursor stays on UTF-8 boundaries")
    }

    fn emit(&mut self, start: usize, kind: TokenKind) {
        self.output.tokens.push(Token {
            kind,
            span: self.span(start),
        });
    }

    fn error(
        &mut self,
        start: usize,
        code: &'static str,
        message: &'static str,
        help: &'static str,
    ) {
        self.output.errors.push(Diagnostic {
            code,
            span: self.span(start),
            message: message.into(),
            help,
        });
    }

    /// The caller already consumed one scalar, so every iteration makes progress.
    fn scan(&mut self, start: usize, first: char) -> Option<TokenKind> {
        use TokenKind::*;
        Some(match first {
            c if c.is_whitespace() => return None,
            c if c == '_' || is_xid_start(c) => {
                while self.peek().is_some_and(is_xid_continue) {
                    self.bump();
                }
                token::word(&self.source.text()[start..self.pos])
            }
            '0'..='9' => return self.number(start, first),
            '"' => return self.string(start),
            '/' if self.take('/') => {
                while self.peek().is_some_and(|c| !line_break(c)) {
                    self.bump();
                }
                return None;
            }
            '/' if self.take('*') => {
                self.block_comment(start);
                return None;
            }
            '+' if self.take('=') => PlusEqual,
            '-' if self.take('=') => MinusEqual,
            '*' if self.take('=') => StarEqual,
            '/' if self.take('=') => SlashEqual,
            '%' if self.take('=') => PercentEqual,
            '=' if self.take('=') => EqualEqual,
            '!' if self.take('=') => BangEqual,
            '<' if self.take('=') => LessEqual,
            '>' if self.take('=') => GreaterEqual,
            '&' if self.take('&') => AndAnd,
            '|' if self.take('|') => OrOr,
            '-' if self.take('>') => Arrow,
            '=' if self.take('>') => FatArrow,
            ':' if self.take(':') => ColonColon,
            '+' => Plus,
            '-' => Minus,
            '*' => Star,
            '/' => Slash,
            '%' => Percent,
            '=' => Equal,
            '!' => Bang,
            '<' => Less,
            '>' => Greater,
            '(' => LeftParen,
            ')' => RightParen,
            '{' => LeftBrace,
            '}' => RightBrace,
            '[' => LeftBracket,
            ']' => RightBracket,
            ',' => Comma,
            ';' => Semicolon,
            ':' => Colon,
            '.' => Dot,
            '#' => Hash,
            _ => {
                let help = match first {
                    '&' => "use && for logical AND",
                    '|' => "use || for logical OR",
                    _ => "remove this character or put it inside a string",
                };
                self.error(start, "E0001", "unexpected character", help);
                return None;
            }
        })
    }

    fn block_comment(&mut self, start: usize) {
        let mut depth = 1usize;
        while let Some(c) = self.bump() {
            match c {
                '/' if self.take('*') => depth += 1,
                '*' if self.take('/') => {
                    depth -= 1;
                    if depth == 0 {
                        return;
                    }
                }
                _ => {}
            }
        }
        self.error(
            start,
            "E0005",
            "unterminated block comment",
            "close each /* with */",
        );
    }
}
