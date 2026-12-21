//! Interpreter semantics are independent of the constant evaluator.
//! Use the exact machine width for every integer operation.

use std::ops::{Add, Div, Mul, Sub};

use verum_diagnostics::{Diagnostic, Span};
use verum_mir::{BinaryOp, Type, UnaryOp, Value};

use crate::diagnostic;

fn integer(op: BinaryOp, ty: Type, a: i128, b: i128, span: Span) -> Result<Value, Diagnostic> {
    use BinaryOp::*;
    if matches!(op, Divide | Remainder) && b == 0 {
        return Err(diagnostic(
            span,
            "E0302",
            "integer division or remainder by zero",
            "check the divisor before evaluating this expression",
        ));
    }

    macro_rules! checked {
        ($width:ty) => {{
            let x = <$width>::try_from(a).expect("left operand fits its slot");
            let y = <$width>::try_from(b).expect("right operand fits its slot");
            match op {
                Add => x.checked_add(y),
                Subtract => x.checked_sub(y),
                Multiply => x.checked_mul(y),
                Divide => x.checked_div(y),
                Remainder => x.checked_rem(y),
                _ => unreachable!("integer arithmetic operator"),
            }
            .map(i128::from)
        }};
    }
    let result = match ty {
        Type::I8 => checked!(i8),
        Type::I16 => checked!(i16),
        Type::I32 => checked!(i32),
        Type::I64 => checked!(i64),
        Type::U8 => checked!(u8),
        Type::U16 => checked!(u16),
        Type::U32 => checked!(u32),
        Type::U64 => checked!(u64),
        _ => unreachable!("integer slot"),
    };
    result.map(Value::Int).ok_or_else(|| {
        diagnostic(
            span,
            "E0301",
            format!("integer overflow in {ty} arithmetic"),
            "check the operand bounds or use a wider type",
        )
    })
}

pub(crate) fn unary(op: UnaryOp, ty: Type, value: &Value, span: Span) -> Result<Value, Diagnostic> {
    match (op, value) {
        (UnaryOp::Positive, v) => Ok(v.clone()),
        (UnaryOp::Not, Value::Bool(b)) => Ok(Value::Bool(!b)),
        (UnaryOp::Negate, Value::Int(n)) => integer(BinaryOp::Subtract, ty, 0, *n, span),
        (UnaryOp::Negate, Value::F32(n)) => Ok(Value::F32(-n)),
        (UnaryOp::Negate, Value::F64(n)) => Ok(Value::F64(-n)),
        _ => unreachable!("well-typed unary operation"),
    }
}

fn float<T>(op: BinaryOp, a: T, b: T) -> T
where
    T: Add<Output = T> + Sub<Output = T> + Mul<Output = T> + Div<Output = T>,
{
    match op {
        BinaryOp::Add => a + b,
        BinaryOp::Subtract => a - b,
        BinaryOp::Multiply => a * b,
        BinaryOp::Divide => a / b,
        _ => unreachable!("floating-point arithmetic operator"),
    }
}

fn ordered<T: PartialOrd>(op: BinaryOp, a: T, b: T) -> bool {
    match op {
        BinaryOp::Less => a < b,
        BinaryOp::LessEqual => a <= b,
        BinaryOp::Greater => a > b,
        BinaryOp::GreaterEqual => a >= b,
        _ => unreachable!("ordering operator"),
    }
}

pub(crate) fn binary(
    op: BinaryOp,
    ty: Type,
    a: &Value,
    b: &Value,
    span: Span,
) -> Result<Value, Diagnostic> {
    use BinaryOp::*;
    use Value::*;
    match op {
        Equal => Ok(Bool(a == b)),
        NotEqual => Ok(Bool(a != b)),
        Less | LessEqual | Greater | GreaterEqual => Ok(Bool(match (a, b) {
            (Int(x), Int(y)) => ordered(op, x, y),
            (F32(x), F32(y)) => ordered(op, x, y),
            (F64(x), F64(y)) => ordered(op, x, y),
            _ => unreachable!("matching ordered operands"),
        })),
        And | Or => unreachable!("logical operators lower to branches"),
        _ => match (a, b) {
            (Int(x), Int(y)) => integer(op, ty, *x, *y, span),
            (F32(x), F32(y)) => Ok(F32(float(op, *x, *y))),
            (F64(x), F64(y)) => Ok(F64(float(op, *x, *y))),
            _ => unreachable!("matching arithmetic operands"),
        },
    }
}
