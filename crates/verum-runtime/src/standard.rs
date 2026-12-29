//! Shared scalar primitives. Fallible operations replace the current error.
use serde_json::Value;
use std::{
    cell::RefCell,
    collections::HashSet,
    env, fs,
    io::Write,
    time::{SystemTime, UNIX_EPOCH},
};
thread_local! {
    static ERROR:RefCell<String>=const {RefCell::new(String::new())};
    static TEXT:RefCell<Vec<HashSet<Box<str>>>>=RefCell::new(vec![HashSet::new()]);
}

// A scope can be closed only if the Verum result cannot contain text.
// Runtime services own copies of any data they retain beyond a call.
#[unsafe(no_mangle)]
pub extern "C" fn vr1_text_enter() {
    TEXT.with_borrow_mut(|stack| stack.push(HashSet::new()))
}
#[unsafe(no_mangle)]
pub extern "C" fn vr1_text_leave() {
    TEXT.with_borrow_mut(|stack| {
        stack.pop();
    })
}

#[derive(Debug, PartialEq)]
pub enum Output {
    Text(String),
    Number(i64),
}

fn parse(s: &str) -> Result<Value, String> {
    serde_json::from_str(s).map_err(|e| e.to_string())
}
fn perform(name: &str, a: &str, b: &str, n: i64) -> Result<Output, String> {
    use Output::*;
    if name.starts_with("http_") {
        return crate::http::apply(name, a, b, n);
    }
    if name.starts_with("async_") {
        return crate::tasks::apply(name, a, n);
    }
    Ok(match name {
        "stdin_line" => Text(crate::data::input_line()?),
        "pg_query" => Text(crate::data::postgres(a, b)?),
        "csv_field" => Text(crate::data::csv_field(a, n)?),
        "concat" => Text(format!("{a}{b}")),
        "byte_len" => Number(a.len() as i64),
        "char_count" => Number(a.chars().count() as i64),
        "key_string" | "int_string" => Text(n.to_string()),
        "hash_code" => Number(i64::from(
            a.bytes().fold(2166136261u32, |h, c| {
                (h ^ u32::from(c)).wrapping_mul(16777619)
            }) & 0x7fff_ffff,
        )),
        "json_quote" => Text(Value::String(a.into()).to_string()),
        "json_field" => Text(parse(a)?.get(b).ok_or("missing field")?.to_string()),
        "json_text" => Text(parse(a)?.as_str().ok_or("expected JSON string")?.into()),
        "json_number" => Number(parse(a)?.as_i64().ok_or("expected JSON i64")?),
        "json_encode" => Text(parse(a)?.to_string()),
        "file_read" => Text(fs::read_to_string(a).map_err(|e| e.to_string())?),
        "file_write" => {
            fs::write(a, b).map_err(|e| e.to_string())?;
            Number(1)
        }
        "environment" => Text(env::var(a).map_err(|e| e.to_string())?),
        "unix_seconds" => Number(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(|e| e.to_string())?
                .as_secs()
                .try_into()
                .map_err(|_| "timestamp overflow")?,
        ),
        "integer_sqrt" => Number(n.checked_isqrt().ok_or("negative square root")?),
        "log_info" => {
            writeln!(std::io::stderr().lock(), "[INFO] {a}").map_err(|e| e.to_string())?;
            Number(1)
        }
        _ => unreachable!("unknown standard operation"),
    })
}
pub fn apply(name: &str, a: &str, b: &str, n: i64) -> Output {
    if name == "last_ok" {
        return Output::Number(i64::from(ERROR.with_borrow(String::is_empty)));
    }
    if name == "last_error" {
        return Output::Text(ERROR.with_borrow(Clone::clone));
    }
    let result = perform(name, a, b, n);
    ERROR.with_borrow_mut(|e| *e = result.as_ref().err().cloned().unwrap_or_default());
    result.unwrap_or_else(|_| match name {
        "http_next" | "http_stop" | "http_route" | "http_respond" | "http_set_header"
        | "async_after" | "async_read" | "async_channel" | "async_send" | "async_set"
        | "async_cancel" | "file_write" | "json_number" | "unix_seconds" | "integer_sqrt"
        | "log_info" => Output::Number(0),
        _ => Output::Text(String::new()),
    })
}
#[repr(C)]
pub struct Pair {
    ptr: *const u8,
    value: i64,
}

/// # Safety
/// Each nonempty slice must be valid immutable UTF-8 for the duration of the call.
unsafe fn string<'a>(p: *const u8, len: usize) -> &'a str {
    if len == 0 {
        return "";
    }
    // SAFETY: the caller supplies initialized bytes valid for the borrow.
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(p, len) }).expect("UTF-8")
}
/// # Safety
/// All pointer/length pairs refer to immutable UTF-8 until the call returns.
/// An empty input may be null. The compiler supplies a known operation name.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vr1_std(
    op: *const u8,
    size: usize,
    a: *const u8,
    na: usize,
    b: *const u8,
    nb: usize,
    n: i64,
) -> Pair {
    // SAFETY: lengths and pointer lifetimes follow the compiler ABI above.
    let (op, a, b) = unsafe { (string(op, size), string(a, na), string(b, nb)) };
    match apply(op, a, b, n) {
        Output::Number(value) => Pair {
            ptr: std::ptr::null(),
            value,
        },
        Output::Text(s) => TEXT.with_borrow_mut(|stack| {
            let pool = stack.last_mut().unwrap();
            if let Some(old) = pool.get(s.as_str()) {
                return Pair {
                    ptr: old.as_ptr(),
                    value: old.len() as i64,
                };
            }
            let s = s.into_boxed_str();
            let pair = Pair {
                ptr: s.as_ptr(),
                value: s.len() as i64,
            };
            pool.insert(s);
            pair
        }),
    }
}
/// # Safety
/// Inputs satisfy the same slice invariants as vr1_std.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vr1_equal(a: *const u8, na: usize, b: *const u8, nb: usize) -> i32 {
    // SAFETY: both inputs are valid during this comparison.
    i32::from(unsafe { string(a, na) == string(b, nb) })
}
