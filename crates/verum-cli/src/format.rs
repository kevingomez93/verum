//! Conservative token-based formatting. Comments and literal spelling are preserved.
use verum_diagnostics::{FileId, SourceFile};
use verum_lexer::{TokenKind as K, lex};

fn gap(a: &K, b: &K) -> Option<&'static str> {
    use K::*;
    // Angle brackets and unary operators can have several grammatical roles.
    if matches!(a, Less | Greater) || matches!(b, Less | Greater) {
        return None;
    }
    if matches!(
        b,
        Comma | Semicolon | RightParen | RightBracket | Dot | Colon | ColonColon
    ) || matches!(a, LeftParen | LeftBracket | Dot | ColonColon | Hash | Bang)
        || matches!((a, b), (LeftBrace, RightBrace))
        || matches!(b, LeftParen) && matches!(a, Identifier | RightParen)
        || matches!(b, LeftBracket) && matches!(a, Identifier | RightBracket)
    {
        Some("")
    } else {
        Some(" ")
    }
}

// Mark comment bytes in lexer trivia. Strings are tokens, so comment markers
// inside them never enter this scanner. Nested block comments are supported.
fn comments(text: &str, tokens: &[verum_lexer::Token]) -> Vec<bool> {
    let mut protected = vec![false; text.len()];
    let mut start = 0;
    for token in tokens {
        let end = token.span.range().start;
        let bytes = text.as_bytes();
        let mut i = start;
        while i < end {
            if bytes[i..end].starts_with(b"//") {
                let from = i;
                while i < end && bytes[i] != b'\n' && bytes[i] != b'\r' {
                    i += 1;
                }
                protected[from..i].fill(true);
            } else if bytes[i..end].starts_with(b"/*") {
                let from = i;
                let mut depth = 1;
                i += 2;
                while i < end && depth > 0 {
                    if bytes[i..end].starts_with(b"/*") {
                        depth += 1;
                        i += 2;
                    } else if bytes[i..end].starts_with(b"*/") {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                protected[from..i].fill(true);
            } else {
                i += 1;
            }
        }
        start = token.span.range().end;
    }
    protected
}

/// Return None for invalid syntax or if a proposed edit changes tokenization.
pub fn format(text: &str) -> Option<String> {
    let file = SourceFile::new(FileId(0), text);
    let lexed = lex(&file);
    if !lexed.errors.is_empty() || !verum_parser::parse(&file, &lexed).errors.is_empty() {
        return None;
    }
    let tokens: Vec<_> = lexed.tokens.iter().filter(|t| t.kind != K::Eof).collect();
    let protected = comments(text, &lexed.tokens);
    let mut edits = Vec::new();
    let mut depth = 0usize;
    let mut previous: Option<&verum_lexer::Token> = None;
    let mut before_previous: Option<&K> = None;
    for token in tokens {
        let r = token.span.range();
        let line = text[..r.start].rfind('\n').map_or(0, |i| i + 1);
        let prefix = &text[line..r.start];
        if prefix.bytes().all(|b| b == b' ' || b == b'\t')
            && !protected
                .get(line..r.start)
                .is_some_and(|p| p.iter().any(|v| *v))
            && !protected.get(r.start).copied().unwrap_or(false)
        {
            let level = depth.saturating_sub(usize::from(token.kind == K::RightBrace));
            edits.push((line, r.start, " ".repeat(level * 4)));
        } else if let Some(prev) = previous {
            let end = prev.span.range().end;
            let between = &text[end..r.start];
            if between.bytes().all(|b| b == b' ' || b == b'\t') {
                let unary = matches!(prev.kind, K::Minus | K::Plus)
                    && before_previous.is_none_or(|k| {
                        matches!(
                            k,
                            K::Equal
                                | K::LeftParen
                                | K::Comma
                                | K::Return
                                | K::Colon
                                | K::LeftBracket
                                | K::Plus
                                | K::Minus
                                | K::Star
                                | K::Slash
                        )
                    });
                if let Some(space) = if unary {
                    Some("")
                } else {
                    gap(&prev.kind, &token.kind)
                } {
                    edits.push((end, r.start, space.to_owned()));
                }
            }
        }
        match token.kind {
            K::LeftBrace => depth += 1,
            K::RightBrace => depth = depth.saturating_sub(1),
            _ => {}
        }
        before_previous = previous.map(|t| &t.kind);
        previous = Some(token);
    }
    let mut result = String::new();
    let mut cursor = 0;
    for (start, end, replacement) in edits {
        if start < cursor {
            return None;
        }
        result.push_str(&text[cursor..start]);
        result.push_str(&replacement);
        cursor = end;
    }
    result.push_str(&text[cursor..]);
    if !result.is_empty() && !result.ends_with('\n') {
        result.push('\n');
    }
    let new_file = SourceFile::new(FileId(0), &result);
    let new = lex(&new_file);
    if !new.errors.is_empty()
        || lexed.tokens.len() != new.tokens.len()
        || !lexed
            .tokens
            .iter()
            .zip(&new.tokens)
            .all(|(a, b)| a.kind == b.kind && file.slice(a.span) == new_file.slice(b.span))
    {
        return None;
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_comments_strings_and_is_idempotent() {
        let input =
            "fn main(){\nlet x=1+2; // hi\n/* a\n  /* nested */ b */\nprintln(\"// x\");\n}";
        let formatted = format(input).unwrap();
        assert!(formatted.contains("    let x = 1 + 2; // hi"));
        assert!(formatted.contains("/* a\n  /* nested */ b */"));
        assert_eq!(format(&formatted).unwrap(), formatted);
    }

    #[test]
    fn rejects_broken_syntax() {
        assert!(format("fn main( {").is_none());
    }
}
