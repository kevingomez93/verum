//! Native runtime ABI v1. Only the compiler emits calls to these symbols.
//! All export names use the reserved vr1_ prefix and occur once per link.

use std::{
    io::{self, Write},
    process,
};

fn output(result: io::Result<()>) {
    if let Err(err) = result {
        let _ = writeln!(io::stderr().lock(), "[E0305] Error: output failed: {err}");
        process::exit(1);
    }
}

macro_rules! number {
    ($name:ident, $ty:ty) => {
        #[unsafe(no_mangle)]
        pub extern "C" fn $name(n: $ty) {
            output(write!(io::stdout().lock(), "{n}"));
        }
    };
}

number!(vr1_i64, i64);
number!(vr1_u64, u64);
number!(vr1_f32, f32);
number!(vr1_f64, f64);

#[unsafe(no_mangle)]
pub extern "C" fn vr1_bool(n: u32) {
    output(write!(io::stdout().lock(), "{}", n != 0));
}

/// Write exactly `len` bytes, including any embedded zeroes.
///
/// # Safety
/// The compiler passes a non-null pointer to a single immutable global with
/// at least `len` initialized bytes. Its size fits in isize on the host.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn vr1_bytes(ptr: *const u8, len: usize) {
    // SAFETY: the caller guarantees the global's bounds and lifetime above.
    let bytes = unsafe { std::slice::from_raw_parts(ptr, len) };
    output(io::stdout().lock().write_all(bytes));
}

#[unsafe(no_mangle)]
pub extern "C" fn vr1_space() {
    output(io::stdout().lock().write_all(b" "));
}

#[unsafe(no_mangle)]
pub extern "C" fn vr1_newline() {
    output(io::stdout().lock().write_all(b"\n"));
}

#[unsafe(no_mangle)]
pub extern "C" fn vr1_trap(code: u32, start: u64, end: u64) -> ! {
    vr1_file_trap(code, 0, start, end)
}

#[unsafe(no_mangle)]
pub extern "C" fn vr1_file_trap(code: u32, file: u32, start: u64, end: u64) -> ! {
    let source = if file == 0 {
        String::new()
    } else {
        format!(" in module file #{file}")
    };
    let reason = match code {
        301 => "integer overflow",
        302 => "integer division or remainder by zero",
        306 => "array index out of bounds",
        _ => "invalid trap code",
    };
    let _ = io::stdout().flush();
    let _ = writeln!(
        io::stderr().lock(),
        "[E{code:04}] Error: {reason}{source} at bytes {start}..{end}"
    );
    process::exit(1);
}
pub mod data;
pub mod gc;
pub mod http;
pub mod standard;
pub mod tasks;
