//! Recursive descent over the Phase 1 token stream, with Pratt expressions.

mod expression;
mod items;
mod statement;

use verum_ast::{Function, Name, Node, Parameter, Program};
use verum_diagnostics::{Diagnostic, SourceFile};
use verum_lexer::{Lexed, Token, TokenKind as K};

#[derive(Debug, PartialEq, Eq)]
pub struct Parsed {
    /// May contain recovered functions. Always check `errors` before using it.
    pub program: Program,
    pub errors: Vec<Diagnostic>,
}

/// Parse the result of `verum_lexer::lex(file)` for this exact snapshot.
/// Lexical errors stop parsing so discarded tokens cannot change the program.
pub fn parse(file: &SourceFile, lexed: &Lexed) -> Parsed {
    let mut program = Program {
        span: file.span(0..file.text().len()).unwrap(),
        functions: Vec::new(),
        refinements: vec![],
        modules: vec![],
        imports: vec![],
        data: vec![],
    };
    if !lexed.errors.is_empty() {
        return Parsed {
            program,
            errors: lexed.errors.clone(),
        };
    }

    let mut parser = Parser {
        file,
        tokens: std::borrow::Cow::Borrowed(&lexed.tokens),
        pos: 0,
        probing_types: false,
        errors: Vec::new(),
    };
    while !parser.at(K::Eof) {
        let start = parser.pos;
        if let Err(error) = parser.item(&mut program, "") {
            parser.errors.push(error);
            if start == parser.pos {
                parser.pos += 1;
            }
            while !matches!(
                parser.kind(),
                K::Fn | K::Type | K::Struct | K::Enum | K::Use | K::Eof
            ) {
                parser.pos += 1;
            }
        }
    }
    Parsed {
        program,
        errors: parser.errors,
    }
}

struct Parser<'a> {
    file: &'a SourceFile,
    tokens: std::borrow::Cow<'a, [Token]>,
    pos: usize,
    probing_types: bool,
    errors: Vec<Diagnostic>,
}

type Result<T> = std::result::Result<T, Diagnostic>;
const MAX_DEPTH: usize = 64;

impl Parser<'_> {
    fn current(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn kind(&self) -> &K {
        &self.current().kind
    }

    fn at(&self, kind: K) -> bool {
        self.kind() == &kind
    }

    fn take(&mut self, kind: K) -> bool {
        if self.at(kind) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn error(&self, code: &'static str, message: &'static str, help: &'static str) -> Diagnostic {
        Diagnostic {
            code,
            span: self.current().span,
            message: message.into(),
            help,
        }
    }

    fn expect(&mut self, kind: K, message: &'static str, help: &'static str) -> Result<()> {
        if self.take(kind) {
            Ok(())
        } else {
            Err(self.error("E0101", message, help))
        }
    }

    fn check_depth(&self, depth: usize) -> Result<()> {
        if depth > MAX_DEPTH {
            Err(self.error(
                "E0106",
                "syntax nesting limit exceeded",
                "split this expression or statement into smaller parts",
            ))
        } else {
            Ok(())
        }
    }

    /// Cover every byte from the first consumed token through the last.
    fn node<T>(&self, start: usize, value: T) -> Node<T> {
        let lo = self.tokens[start].span.range().start;
        let hi = self.tokens[self.pos - 1].span.range().end;
        Node {
            value,
            span: self.file.span(lo..hi).expect("ordered lexer spans"),
        }
    }

    fn spelling(&self) -> String {
        self.file
            .slice(self.current().span)
            .expect("token belongs to this snapshot")
            .to_owned()
    }

    fn name(&mut self) -> Result<Name> {
        if !self.at(K::Identifier) {
            return Err(self.error(
                "E0102",
                "expected an identifier",
                "provide a name that is not a reserved word",
            ));
        }
        let name = Node {
            span: self.current().span,
            value: self.spelling(),
        };
        self.pos += 1;
        Ok(name)
    }

    fn function(&mut self) -> Result<Node<Function>> {
        let start = self.pos;
        let asynchronous = self.take(K::Async);
        let proof = !asynchronous && self.take(K::Proof);
        let pure = !asynchronous && self.at(K::Identifier) && self.spelling() == "pure";
        if pure {
            self.pos += 1;
        }
        if !self.take(K::Fn) {
            return Err(self.error(
                "E0100",
                "expected a function declaration",
                "start a top-level declaration with 'fn'",
            ));
        }
        let name = self.name()?;
        let generics = self.generics()?;
        self.expect(
            K::LeftParen,
            "expected '('",
            "open the function parameter list",
        )?;
        let params = self.list(Self::parameter)?;
        let result = self.take(K::Arrow).then(|| self.ty(1)).transpose()?;
        let mut requires = vec![];
        let mut ensures = vec![];
        while self.take(K::Requires) {
            requires.push(self.expression()?);
        }
        while self.take(K::Ensures) {
            ensures.push(self.expression()?);
        }
        let decreases = self
            .take(K::Decreases)
            .then(|| self.expression())
            .transpose()?;
        let body = self.block(0)?;
        Ok(self.node(
            start,
            Function {
                name,
                generics,
                requires,
                ensures,
                asynchronous,
                pure,
                proof,
                decreases,
                module: String::new(),
                params,
                result,
                body,
            },
        ))
    }

    fn parameter(&mut self) -> Result<Node<Parameter>> {
        let start = self.pos;
        let name = self.name()?;
        self.expect(
            K::Colon,
            "expected ':'",
            "annotate this parameter, for example 'n: i64'",
        )?;
        let ty = self.ty(1)?;
        Ok(self.node(start, Parameter { name, ty }))
    }

    /// Parse a comma-separated list after '(', allowing a trailing comma.
    fn list<T>(&mut self, mut item: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        let mut items = Vec::new();
        while !self.at(K::RightParen) {
            items.push(item(self)?);
            if !self.take(K::Comma) {
                break;
            }
        }
        self.expect(
            K::RightParen,
            "expected ',' or ')'",
            "separate items with commas and close the list with ')'",
        )?;
        Ok(items)
    }
}
