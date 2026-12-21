//! Equality constraints for monomorphic primitive types. Each numeric
//! literal gets a variable whose class survives until all uses are known.

use crate::Type;

#[derive(Clone, Copy, Debug)]
pub(super) enum Term {
    Known(Type),
    Var(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    Integer,
    Float,
}

struct Var {
    parent: usize,
    class: Class,
    binding: Option<Type>,
}

#[derive(Default)]
pub(super) struct Unifier(Vec<Var>);

impl Unifier {
    pub fn literal(&mut self, float: bool) -> Term {
        let id = self.0.len();
        let class = if float { Class::Float } else { Class::Integer };
        self.0.push(Var {
            parent: id,
            class,
            binding: None,
        });
        Term::Var(id)
    }

    fn root(&mut self, mut id: usize) -> usize {
        while self.0[id].parent != id {
            let parent = self.0[id].parent;
            self.0[id].parent = self.0[parent].parent;
            id = self.0[id].parent;
        }
        id
    }

    fn resolve(&mut self, term: Term) -> Term {
        if let Term::Var(id) = term {
            let root = self.root(id);
            self.0[root].binding.map_or(Term::Var(root), Term::Known)
        } else {
            term
        }
    }

    pub fn unify(&mut self, a: Term, b: Term) -> bool {
        use Term::*;
        match (self.resolve(a), self.resolve(b)) {
            (Known(a), Known(b)) => a == b,
            (Var(a), Var(b)) => {
                if self.0[a].class != self.0[b].class {
                    return false;
                }
                self.0[b].parent = a;
                true
            }
            (Var(id), Known(ty)) | (Known(ty), Var(id)) => {
                let compatible = match self.0[id].class {
                    Class::Integer => ty.bounds().is_some(),
                    Class::Float => ty.float(),
                };
                if compatible {
                    self.0[id].binding = Some(ty);
                }
                compatible
            }
        }
    }

    pub fn finish(&mut self, term: Term) -> Type {
        match self.resolve(term) {
            Term::Known(ty) => ty,
            Term::Var(id) => match self.0[id].class {
                Class::Integer => Type::I32,
                Class::Float => Type::F64,
            },
        }
    }
}
