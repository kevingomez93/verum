//! Only generated identifiers, numeric literals and fixed operators enter SMT.
use super::{
    Conditions, Obligation,
    logic::{Node, Sort, Term},
};
use std::fmt::Write;
use verum_ast::{BinaryOp as B, UnaryOp as U};

fn binary(op: B, signed: bool) -> &'static str {
    match op {
        B::Equal => "=",
        B::NotEqual => "distinct",
        B::And => "and",
        B::Or => "or",
        B::Add => "bvadd",
        B::Subtract => "bvsub",
        B::Multiply => "bvmul",
        B::Divide => {
            if signed {
                "bvsdiv"
            } else {
                "bvudiv"
            }
        }
        B::Remainder => {
            if signed {
                "bvsrem"
            } else {
                "bvurem"
            }
        }
        B::Less => {
            if signed {
                "bvslt"
            } else {
                "bvult"
            }
        }
        B::LessEqual => {
            if signed {
                "bvsle"
            } else {
                "bvule"
            }
        }
        B::Greater => {
            if signed {
                "bvsgt"
            } else {
                "bvugt"
            }
        }
        B::GreaterEqual => {
            if signed {
                "bvsge"
            } else {
                "bvuge"
            }
        }
    }
}

fn bits(sort: Sort) -> u32 {
    let Sort::Bits(w, _) = sort else {
        unreachable!()
    };
    w
}

fn definition(out: &mut String, i: usize, sort: Sort, node: Node) {
    let ty = match sort {
        Sort::Bool => "Bool".into(),
        Sort::Bits(w, _) => format!("(_ BitVec {w})"),
    };
    let rhs = match node {
        Node::Input => {
            writeln!(out, "(declare-fun t{i} () {ty})").unwrap();
            return;
        }
        Node::Boolean(b) => b.to_string(),
        Node::Integer(n) => format!("(_ bv{n} {})", bits(sort)),
        Node::Extend(x) => {
            let op = if matches!(x.sort, Sort::Bits(_, true)) {
                "sign_extend"
            } else {
                "zero_extend"
            };
            format!("((_ {op} {}) t{})", bits(sort) - bits(x.sort), x.id)
        }
        Node::Low(x) => format!("((_ extract {} 0) t{})", bits(sort) - 1, x.id),
        Node::Unary(op, x) => {
            let sym = match op {
                U::Not => "not",
                U::Negate => "bvneg",
                U::Positive => unreachable!(),
            };
            format!("({sym} t{})", x.id)
        }
        Node::Binary(op, x, y) => format!(
            "({} t{} t{})",
            binary(op, matches!(x.sort, Sort::Bits(_, true))),
            x.id,
            y.id
        ),
        Node::Select(c, x, y) => format!("(ite t{} t{} t{})", c.id, x.id, y.id),
    };
    writeln!(out, "(define-fun t{i} () {ty} {rhs})").unwrap();
}

impl Obligation {
    fn assertion(&self, out: &mut String) {
        writeln!(
            out,
            "; {} file {} bytes {:?}\n(assert t{})\n(assert (not t{}))\n(check-sat)",
            self.kind,
            self.span.file().0,
            self.span.range(),
            self.guard.id,
            self.goal.id
        )
        .unwrap();
    }
}

impl Conditions {
    fn definitions(&self, out: &mut String, limit: usize) {
        out.push_str("(set-logic QF_BV)\n");
        for (i, &(sort, node)) in self.graph.0.iter().take(limit).enumerate() {
            definition(out, i, sort, node);
        }
    }

    pub(crate) fn query(&self, vc: &Obligation, ms: u32) -> String {
        let mut out = format!("(set-option :timeout {ms})\n");
        let last = vc
            .goal
            .id
            .max(vc.guard.id)
            .max(vc.witnesses.iter().map(|p| p.1.id).max().unwrap_or(0))
            .max(self.inputs[..vc.input_count].last().map_or(0, |p| p.1.id));
        self.definitions(&mut out, last + 1);
        vc.assertion(&mut out);
        out
    }

    pub(crate) fn values<'a>(&'a self, vc: &'a Obligation) -> Vec<(&'a str, Term)> {
        let mut values = self.inputs[..vc.input_count]
            .iter()
            .map(|(n, t)| (n.as_str(), *t))
            .collect::<Vec<_>>();
        for (name, v) in &vc.witnesses {
            if !values.iter().any(|(_, t)| t.id == v.id) {
                values.push((name.as_str(), *v));
            }
        }
        values
    }

    /// A replayable query per goal. Each unsat response discharges exactly one.
    pub fn smtlib(&self) -> String {
        let mut out = String::new();
        self.definitions(&mut out, usize::MAX);
        for vc in &self.obligations {
            out.push_str("(push 1)\n");
            vc.assertion(&mut out);
            out.push_str("(pop 1)\n");
        }
        out.push_str("(reset)\n");
        out
    }
}
