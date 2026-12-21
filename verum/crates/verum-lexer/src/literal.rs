use super::{Lexer, TokenKind, is_xid_continue, line_break};

impl Lexer<'_> {
    /// A separator must have a digit immediately on each side.
    fn digits(&mut self, radix: u32, mut previous_digit: bool) -> bool {
        let mut valid = true;
        while let Some(c) = self.peek() {
            if c == '_' {
                valid &= previous_digit;
                previous_digit = false;
            } else if c.is_digit(radix) {
                previous_digit = true;
            } else {
                break;
            }
            self.bump();
        }
        valid && previous_digit
    }

    pub(super) fn number(&mut self, start: usize, first: char) -> Option<TokenKind> {
        let radix = match (first, self.peek()) {
            ('0', Some('x')) => 16,
            ('0', Some('o')) => 8,
            ('0', Some('b')) => 2,
            _ => 10,
        };
        if radix != 10 {
            self.bump();
        }
        let mut valid = self.digits(radix, radix == 10);
        let mut help = match radix {
            2 => "use binary digits 0 and 1 after 0b, with underscores only between digits",
            8 => "use octal digits 0 through 7 after 0o, with underscores only between digits",
            16 => "use hexadecimal digits after 0x, with underscores only between digits",
            _ => "place each underscore between two digits",
        };
        let mut kind = TokenKind::Integer;
        // Leave the dot in `42.method` for the next token.
        if radix == 10
            && self
                .rest()
                .strip_prefix('.')
                .is_some_and(|s| s.starts_with(|c: char| c.is_ascii_digit()))
        {
            self.bump();
            kind = TokenKind::Float;
            valid &= self.digits(10, false);
        }
        if radix == 10 && (self.take('e') || self.take('E')) {
            kind = TokenKind::Float;
            if !self.take('+') {
                self.take('-');
            }
            if !self.digits(10, false) {
                valid = false;
                help = "write decimal digits after the exponent and optional sign, as in 1e+3";
            }
        }
        // Consume bad radix digits, suffixes and malformed exponents together.
        while self.peek().is_some_and(is_xid_continue) {
            if valid && radix == 10 {
                help = "separate the number and identifier with whitespace or an operator";
            }
            self.bump();
            valid = false;
        }
        if valid {
            Some(kind)
        } else {
            self.error(start, "E0004", "invalid numeric literal", help);
            None
        }
    }

    pub(super) fn string(&mut self, start: usize) -> Option<TokenKind> {
        let mut value = String::new();
        let initial_errors = self.output.errors.len();
        while let Some(c) = self.peek() {
            if line_break(c) {
                break;
            }
            self.bump();
            match c {
                '"' => {
                    return (initial_errors == self.output.errors.len())
                        .then_some(TokenKind::String(value));
                }
                '\\' => {
                    let escape_start = self.pos - 1;
                    if self.peek().is_none_or(line_break) {
                        break;
                    }
                    if let Some(decoded) = self.escape() {
                        value.push(decoded);
                    } else {
                        self.error(
                            escape_start,
                            "E0003",
                            "invalid string escape",
                            r#"use \\, \", \n, \r, \t, \0 or a Unicode scalar such as \u{41}"#,
                        );
                    }
                }
                _ => value.push(c),
            }
        }
        // A malformed escape is already more specific than a second error
        // covering the entire unterminated string.
        if initial_errors == self.output.errors.len() {
            self.error(
                start,
                "E0002",
                "unterminated string",
                "close the string with \" before the end of the line",
            );
        }
        None
    }

    fn escape(&mut self) -> Option<char> {
        match self.bump()? {
            '\\' => Some('\\'),
            '"' => Some('"'),
            'n' => Some('\n'),
            'r' => Some('\r'),
            't' => Some('\t'),
            '0' => Some('\0'),
            'u' if self.take('{') => {
                let start = self.pos;
                while self.peek().is_some_and(|c| c.is_ascii_hexdigit()) {
                    self.bump();
                }
                let digits = &self.source.text()[start..self.pos];
                if !self.take('}') || !(1..=6).contains(&digits.len()) {
                    return None;
                }
                char::from_u32(u32::from_str_radix(digits, 16).ok()?)
            }
            _ => None,
        }
    }
}
