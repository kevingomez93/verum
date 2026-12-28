use super::{K, Parser, Result};
use verum_ast::{Data, Module, Name, Program, Ty};
use verum_lexer::Token;

impl Parser<'_> {
    pub(super) fn item(&mut self, p: &mut Program, module: &str) -> Result<()> {
        if self.at(K::Identifier) && matches!(self.spelling().as_str(), "mod" | "module") {
            if !module.is_empty() {
                return Err(self.error("E0101", "nested module", "declare modules at the root"));
            }
            self.pos += 1;
            let name = self.name()?;
            let external = self.take(K::Semicolon);
            p.modules.push(Module {
                name: name.clone(),
                external,
            });
            if !external {
                self.expect(K::LeftBrace, "expected module body", "use '{ ... }' or ';'")?;
                while !self.take(K::RightBrace) {
                    self.item(p, &name.value)?;
                }
            }
        } else if self.take(K::Type) {
            if !module.is_empty() {
                return Err(self.error(
                    "E0101",
                    "module refinement",
                    "declare refinements at the root",
                ));
            }
            let name = self.name()?;
            self.expect(K::Equal, "expected '='", "provide a base type")?;
            let base = self.ty(1)?;
            self.expect(K::Where, "expected 'where'", "give a refinement predicate")?;
            let predicate = self.expression()?;
            self.expect(K::Semicolon, "expected ';'", "terminate the refinement")?;
            p.refinements.push(verum_ast::Refinement {
                name,
                base,
                predicate,
            });
        } else if self.take(K::Use) {
            let path = self.path()?;
            p.imports.push((module.into(), path));
            self.expect(K::Semicolon, "expected ';'", "terminate the import")?;
        } else if matches!(self.kind(), K::Struct | K::Enum) {
            let is_enum = self.at(K::Enum);
            self.pos += 1;
            let name = self.name()?;
            let generics = self.generics()?;
            self.expect(K::LeftBrace, "expected '{'", "open the type declaration")?;
            let mut members = vec![];
            while !self.at(K::RightBrace) {
                let member = self.name()?;
                let fields = if is_enum {
                    if self.take(K::LeftParen) {
                        self.list(|p| p.ty(1))?
                    } else {
                        vec![]
                    }
                } else {
                    self.expect(K::Colon, "expected ':'", "annotate this field")?;
                    vec![self.ty(1)?]
                };
                members.push((member, fields));
                if !self.take(K::Comma) {
                    break;
                }
            }
            self.expect(
                K::RightBrace,
                "expected ',' or '}'",
                "close the declaration",
            )?;
            p.data.push(Data {
                module: module.into(),
                name,
                generics,
                is_enum,
                members,
            });
        } else {
            let mut f = self.function()?;
            f.value.module = module.into();
            p.functions.push(f);
        }
        Ok(())
    }

    pub(super) fn path(&mut self) -> Result<Name> {
        let start = self.pos;
        let mut value = self.name()?.value;
        while self.at(K::ColonColon) && self.tokens[self.pos + 1].kind == K::Identifier {
            self.pos += 1;
            value.push_str("::");
            value.push_str(&self.name()?.value);
        }
        Ok(self.node(start, value))
    }

    fn angle_list<T>(&mut self, mut parse: impl FnMut(&mut Self) -> Result<T>) -> Result<Vec<T>> {
        self.expect(K::Less, "expected '<'", "open the type list")?;
        let mut args = vec![parse(self)?];
        while self.take(K::Comma) && !self.at(K::Greater) {
            args.push(parse(self)?);
        }
        // In a type annotation the closing bracket may touch '='.
        if !self.probing_types && self.at(K::GreaterEqual) {
            let r = self.current().span.range();
            let tokens = self.tokens.to_mut();
            tokens[self.pos] = Token {
                kind: K::Greater,
                span: self.file.span(r.start..r.start + 1).unwrap(),
            };
            tokens.insert(
                self.pos + 1,
                Token {
                    kind: K::Equal,
                    span: self.file.span(r.start + 1..r.end).unwrap(),
                },
            );
        }
        self.expect(K::Greater, "expected '>'", "close the type list")?;
        Ok(args)
    }

    pub(super) fn generics(&mut self) -> Result<Vec<Name>> {
        if self.at(K::Less) {
            self.angle_list(Self::name)
        } else {
            Ok(vec![])
        }
    }

    // Index nodes reuse type-argument spans. Operator names cannot be identifiers.
    fn natural(&mut self, depth: usize, min: u8) -> Result<Ty> {
        self.check_depth(depth)?;
        let start = self.pos;
        let mut lhs = if self.take(K::LeftParen) {
            let n = self.natural(depth + 1, 0)?;
            self.expect(K::RightParen, "expected ')'", "close the index")?;
            n
        } else {
            let value = self.spelling();
            self.expect(
                K::Integer,
                "expected a natural index",
                "use a nonnegative integer",
            )?;
            Ty {
                value,
                span: self.node(start, ()).span,
                args: vec![],
                length: None,
            }
        };
        let mut height = depth;
        loop {
            let power = match self.kind() {
                K::Star => 2,
                K::Plus => 1,
                _ => break,
            };
            if power < min {
                break;
            }
            height += 1;
            self.check_depth(height)?;
            let value = self.spelling();
            self.pos += 1;
            let rhs = self.natural(height, power + 1)?;
            lhs = Ty {
                value,
                span: self.node(start, ()).span,
                args: vec![lhs, rhs],
                length: None,
            };
        }
        Ok(lhs)
    }
    pub(super) fn types(&mut self, depth: usize) -> Result<Vec<Ty>> {
        self.angle_list(|p| {
            if matches!(p.kind(), K::Integer | K::LeftParen) {
                p.natural(depth + 1, 0)
            } else {
                p.ty(depth + 1)
            }
        })
    }

    pub(super) fn ty(&mut self, depth: usize) -> Result<Ty> {
        self.check_depth(depth)?;
        let start = self.pos;
        let (value, args, length) = if self.take(K::LeftBracket) {
            let element = self.ty(depth + 1)?;
            self.expect(K::Semicolon, "expected ';'", "use [element; length]")?;
            let n = self
                .spelling()
                .replace('_', "")
                .parse::<usize>()
                .ok()
                .filter(|_| self.at(K::Integer))
                .ok_or_else(|| {
                    self.error("E0101", "invalid array length", "use a decimal integer")
                })?;
            self.pos += 1;
            self.expect(K::RightBracket, "expected ']'", "close the array type")?;
            (String::new(), vec![element], Some(n))
        } else {
            let value = self.path()?.value;
            let args = if self.at(K::Less) {
                self.types(depth)?
            } else {
                vec![]
            };
            (value, args, None)
        };
        Ok(Ty {
            span: self.node(start, ()).span,
            value,
            args,
            length,
        })
    }
}
