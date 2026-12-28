//! Finite i32 register derivations. No parser, backend, SMT or OS dependency.
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Rule {
    Literal(i32),
    Copy(usize),
    Neg(usize),
    Add(usize, usize),
    Sub(usize, usize),
    Mul(usize, usize),
    Div(usize, usize),
    Rem(usize, usize),
    Print(Vec<usize>),
    Unit,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    pub dst: usize,
    pub rule: Rule,
    pub conclusion: Conclusion,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Conclusion {
    Int(i32),
    Line(Vec<i32>),
    Unit,
}

/// A step is justified only by already initialized slots and checked operations.
/// A line conclusion represents one intended print event, independent of I/O success.
pub fn check(proof: &[Step]) -> Result<(), &'static str> {
    if proof.is_empty() || proof.len() > 4096 {
        return Err("expected 1..4096 proof steps");
    }
    let mut slots = vec![None::<i32>; 4096];
    for step in proof {
        let read = |i: usize| {
            slots
                .get(i)
                .copied()
                .flatten()
                .ok_or("missing integer premise")
        };
        use Rule::*;
        let expected = match &step.rule {
            Print(ids) => {
                if ids.is_empty() {
                    return Err("empty output");
                }
                Conclusion::Line(
                    ids.iter()
                        .copied()
                        .map(read)
                        .collect::<Result<Vec<_>, _>>()?,
                )
            }
            Unit => Conclusion::Unit,
            op => {
                let v = match *op {
                    Literal(n) => Some(n),
                    Copy(i) => Some(read(i)?),
                    Neg(i) => read(i)?.checked_neg(),
                    Add(i, j) => read(i)?.checked_add(read(j)?),
                    Sub(i, j) => read(i)?.checked_sub(read(j)?),
                    Mul(i, j) => read(i)?.checked_mul(read(j)?),
                    Div(i, j) => read(i)?.checked_div(read(j)?),
                    Rem(i, j) => read(i)?.checked_rem(read(j)?),
                    _ => return Err("invalid rule"),
                };
                Conclusion::Int(v.ok_or("arithmetic trap")?)
            }
        };
        if expected != step.conclusion {
            return Err("invalid proof conclusion");
        }
        *slots.get_mut(step.dst).ok_or("invalid destination")? = match expected {
            Conclusion::Int(n) => Some(n),
            _ => None,
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Rule::*;
    fn step(dst: usize, rule: Rule, n: i32) -> Step {
        Step {
            dst,
            rule,
            conclusion: Conclusion::Int(n),
        }
    }
    #[test]
    fn no_traps_or_fabricated_values() {
        for (a, b, rule) in [
            (i32::MAX, 1, Add(0, 1)),
            (i32::MIN, -1, Div(0, 1)),
            (i32::MIN, -1, Rem(0, 1)),
            (2, 0, Div(0, 1)),
            (3, 2, Mul(0, 1)),
        ] {
            assert!(
                check(&[
                    step(0, Literal(a), a),
                    step(1, Literal(b), b),
                    step(2, rule, 0)
                ])
                .is_err()
            );
        }
    }
    #[test]
    fn no_missing_premises_or_invalid_registers() {
        assert!(check(&[]).is_err());
        assert!(check(&[step(0, Copy(0), 0)]).is_err());
        assert!(check(&[step(4096, Literal(0), 0)]).is_err());
        assert!(check(&[step(0, Literal(1), 1), step(0, Neg(0), -1)]).is_ok());
    }
}
