use verum_diagnostics::{FileId, SourceFile};
use verum_lexer::{
    TokenKind::{self, *},
    lex,
};

fn source(text: &str) -> SourceFile {
    SourceFile::new(FileId(42), text)
}

fn check(text: &str, expected: &[TokenKind]) {
    let file = source(text);
    let result = lex(&file);
    assert!(result.errors.is_empty(), "{:?}", result.errors);
    let tokens: Vec<_> = result.tokens.into_iter().map(|t| t.kind).collect();
    assert_eq!(tokens, expected, "{text:?}");
}

#[test]
fn keywords_booleans_and_identifiers_are_whole_words() {
    check(
        "fn let mut return if else while for in break continue struct enum match use type where self async await proof requires ensures invariant decreases ghost assert true false fn2 _while let_ TRUE i32 _",
        &[
            Fn,
            Let,
            Mut,
            Return,
            If,
            Else,
            While,
            For,
            In,
            Break,
            Continue,
            Struct,
            Enum,
            Match,
            Use,
            Type,
            Where,
            SelfValue,
            Async,
            Await,
            Proof,
            Requires,
            Ensures,
            Invariant,
            Decreases,
            Ghost,
            Assert,
            Boolean(true),
            Boolean(false),
            Identifier,
            Identifier,
            Identifier,
            Identifier,
            Identifier,
            Identifier,
            Eof,
        ],
    );
}

#[test]
fn unicode_identifiers_retain_the_original_bytes() {
    let file = source("π2 名称 e\u{301} é _0");
    let result = lex(&file);
    assert!(result.errors.is_empty());
    assert_eq!(result.tokens[0].span.range(), 0..3);
    assert_eq!(result.tokens[1].span.range(), 4..10);
    let spellings: Vec<_> = result
        .tokens
        .iter()
        .map(|t| file.slice(t.span).unwrap())
        .collect();
    assert_eq!(spellings, ["π2", "名称", "e\u{301}", "é", "_0", ""]);
    assert!(result.tokens[..5].iter().all(|t| t.kind == Identifier));
}

#[test]
fn operators_match_the_longest_supported_spelling() {
    check(
        "+ - * / % == != < <= > >= ! && || = += -= *= /= %= (){}[],; : :: . -> => #",
        &[
            Plus,
            Minus,
            Star,
            Slash,
            Percent,
            EqualEqual,
            BangEqual,
            Less,
            LessEqual,
            Greater,
            GreaterEqual,
            Bang,
            AndAnd,
            OrOr,
            Equal,
            PlusEqual,
            MinusEqual,
            StarEqual,
            SlashEqual,
            PercentEqual,
            LeftParen,
            RightParen,
            LeftBrace,
            RightBrace,
            LeftBracket,
            RightBracket,
            Comma,
            Semicolon,
            Colon,
            ColonColon,
            Dot,
            Arrow,
            FatArrow,
            Hash,
            Eof,
        ],
    );
    check(
        "x+=-y!=z&&a==b||!c",
        &[
            Identifier, PlusEqual, Minus, Identifier, BangEqual, Identifier, AndAnd, Identifier,
            EqualEqual, Identifier, OrOr, Bang, Identifier, Eof,
        ],
    );
}

#[test]
fn integers_keep_spelling_and_defer_machine_range_checks() {
    let text = "0 0007 127 128 255 256 2_147_483_648 9223372036854775808 18446744073709551615 18446744073709551616 0xff_FF 0b10_01 0o77";
    let file = source(text);
    let result = lex(&file);
    assert!(result.errors.is_empty());
    let mut tokens = result.tokens.iter();
    for raw in text.split_whitespace() {
        let t = tokens.next().unwrap();
        assert_eq!(t.kind, Integer);
        assert_eq!(file.slice(t.span), Some(raw));
    }
    assert_eq!(tokens.next().unwrap().kind, Eof);
    check("-9223372036854775808", &[Minus, Integer, Eof]);
    check(&"9".repeat(100_000), &[Integer, Eof]);
}

#[test]
fn decimals_exponents_and_field_dots() {
    check(
        "1.0 1e3 5E-324 1.7976931348623157e+308 1_0.2_3e4_5 1e99999",
        &[Float, Float, Float, Float, Float, Float, Eof],
    );
    check(
        "42. 1.foo .5 2.0.x",
        &[
            Integer, Dot, Integer, Dot, Identifier, Dot, Integer, Float, Dot, Identifier, Eof,
        ],
    );
}

#[test]
fn malformed_numbers_are_single_diagnostics_and_recover() {
    for raw in [
        "1_", "1__2", "1.0_", "1e", "1e+", "1e-foo", "1E_2", "123abc", "1π", "0x", "0x_ff", "0b2",
        "0o78", "0xfg",
    ] {
        let file = source(&format!("{raw};42"));
        let result = lex(&file);
        assert_eq!(result.errors.len(), 1, "{raw}");
        assert_eq!(result.errors[0].code, "E0004");
        assert_eq!(file.slice(result.errors[0].span), Some(raw));
        assert_eq!(result.tokens[0].kind, Semicolon);
        assert_eq!(result.tokens[1].kind, Integer);
    }
}

#[test]
fn strings_decode_escapes_and_preserve_raw_spans() {
    let raw = r#""π \n\r\t\0\\\" \u{1F980} \u{0} \u{10ffff} /* */""#;
    let file = source(raw);
    let result = lex(&file);
    assert!(result.errors.is_empty());
    assert_eq!(
        result.tokens[0].kind,
        String("π \n\r\t\0\\\" 🦀 \0 \u{10ffff} /* */".into())
    );
    assert_eq!(file.slice(result.tokens[0].span), Some(raw));
    check(r#""""#, &[String("".into()), Eof]);
}

#[test]
fn invalid_escapes_do_not_create_string_tokens() {
    for escape in [
        r"\q",
        r"\π",
        r"\u",
        r"\u{}",
        r"\u{d800}",
        r"\u{110000}",
        r"\u{0000041}",
        r"\u{41",
        r"\u{xyz}",
    ] {
        let file = source(&format!(r#""a{escape}"; let"#));
        let result = lex(&file);
        assert_eq!(result.errors.len(), 1, "{escape}");
        assert_eq!(result.errors[0].code, "E0003");
        assert_eq!(result.errors[0].span.range().start, 2);
        assert_eq!(result.tokens[0].kind, Semicolon);
        assert_eq!(result.tokens[1].kind, Let);
    }
}

#[test]
fn strings_recover_on_line_breaks_or_eof() {
    for text in [
        "\"",
        "\"ñ",
        "\"end\\",
        "\"open\r\n",
        "\"a\\\n",
        "\"a\u{2028}",
    ] {
        let result = lex(&source(text));
        assert_eq!(result.errors.len(), 1);
        assert_eq!(result.errors[0].code, "E0002");
        assert_eq!(result.tokens.len(), 1);
        assert_eq!(result.tokens[0].kind, Eof);
        assert_eq!(result.tokens[0].span.range(), text.len()..text.len());
    }
    let result = lex(&source("\"bad\nlet y"));
    assert_eq!(result.tokens[0].kind, Let);
}

#[test]
fn comments_handle_nesting_division_and_unicode_line_endings() {
    check(
        "a/* π /* inner */ // */b / 2 // quote \"\r\n /= // eof",
        &[Identifier, Identifier, Slash, Integer, SlashEqual, Eof],
    );
    check(
        "//x\r1//x\u{2028}2//x\u{85}3",
        &[Integer, Integer, Integer, Eof],
    );
    check(
        &format!("{}{}", "/*".repeat(20_000), "*/".repeat(20_000)),
        &[Eof],
    );
}

#[test]
fn unterminated_comment_points_at_open_delimiter() {
    let file = source("x /* open /* inner */");
    let result = lex(&file);
    assert_eq!(result.errors.len(), 1);
    assert_eq!(result.errors[0].code, "E0005");
    assert_eq!(result.errors[0].span.range(), 2..file.text().len());
    assert_eq!(result.tokens[1].kind, Eof);
}

#[test]
fn invalid_characters_are_consumed_one_scalar_at_a_time() {
    let file = source("@🍎 & | \0 let");
    let result = lex(&file);
    let errors: Vec<_> = result
        .errors
        .iter()
        .map(|e| {
            assert_eq!(e.code, "E0001");
            file.slice(e.span).unwrap()
        })
        .collect();
    assert_eq!(errors, ["@", "🍎", "&", "|", "\0"]);
    assert_eq!(result.tokens[0].kind, Let);
}

#[test]
fn empty_and_trivia_only_inputs_have_one_empty_eof() {
    for text in ["", " \t\n", "// abc", "/* */", "\u{2003}"] {
        let result = lex(&source(text));
        assert!(result.errors.is_empty());
        assert_eq!(result.tokens.len(), 1);
        assert_eq!(result.tokens[0].kind, Eof);
        assert_eq!(result.tokens[0].span.range(), text.len()..text.len());
    }
}

#[test]
fn generated_inputs_preserve_progress_spans_and_determinism() {
    let alphabet = [
        'π', 'a', '界', '\u{301}', '🍎', '\0', '0', '2', 'x', 'e', '_', '+', '-', '*', '/', '\r',
        '\n', ' ', '"', '\\', '{', '}', '!', '@', ';', '&', '|', '.',
    ];
    let mut state = 42u32;
    for n in 0..4096 {
        let text: std::string::String = (0..n % 80)
            .map(|_| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                alphabet[(state >> 16) as usize % alphabet.len()]
            })
            .collect();
        let file = source(&text);
        let result = lex(&file);
        assert_eq!(lex(&file), result);
        let (eof, tokens) = result.tokens.split_last().unwrap();
        assert_eq!(eof.kind, Eof);
        assert_eq!(eof.span.range(), text.len()..text.len());
        assert!(tokens.iter().all(|t| t.kind != Eof));
        let mut spans: Vec<_> = tokens
            .iter()
            .map(|t| t.span)
            .chain(result.errors.iter().map(|e| e.span))
            .collect();
        spans.sort_by_key(|s| s.range().start);
        let mut end = 0;
        for span in spans {
            assert!(span.range().start >= end);
            assert!(!file.slice(span).unwrap().is_empty());
            end = span.range().end;
        }
    }
}
