//! Host LLVM code generation. Only checked MIR crosses the frontend boundary.

mod ir;
mod link;

use inkwell::{
    OptimizationLevel,
    context::Context,
    memory_buffer::MemoryBuffer,
    passes::PassBuilderOptions,
    targets::{CodeModel, FileType, InitializationConfig, RelocMode, Target, TargetMachine},
};
use std::{io, path::Path};
use verum_mir::Program;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Debug,
    Release,
}

pub enum Emit {
    Llvm,
    Object,
}

/// Construct, validate and emit one module. All LLVM resources are scoped to
/// this call. A failed verification never reaches object emission.
pub fn emit(program: &Program, profile: Profile, kind: Emit) -> io::Result<Vec<u8>> {
    emit_module(program, profile, kind, false)
}

/// Emit a relocatable library object. Its numeric symbols are compiler private.
pub fn emit_library(program: &Program, profile: Profile) -> io::Result<Vec<u8>> {
    emit_module(program, profile, Emit::Object, true)
}

fn emit_module(
    program: &Program,
    profile: Profile,
    kind: Emit,
    library: bool,
) -> io::Result<Vec<u8>> {
    if !cfg!(all(
        target_pointer_width = "64",
        any(target_os = "macos", target_os = "linux"),
        any(target_arch = "aarch64", target_arch = "x86_64")
    )) {
        return Err(io::Error::other("unsupported native host"));
    }
    Target::initialize_native(&InitializationConfig::default()).map_err(io::Error::other)?;
    let triple = TargetMachine::get_default_triple();
    let target = Target::from_triple(&triple).map_err(|e| io::Error::other(e.to_string()))?;
    let level = match profile {
        Profile::Debug => OptimizationLevel::None,
        Profile::Release => OptimizationLevel::Default,
    };
    let machine = target
        .create_target_machine(
            &triple,
            "generic",
            "",
            level,
            RelocMode::PIC,
            CodeModel::Default,
        )
        .ok_or_else(|| io::Error::other("cannot create host target machine"))?;
    let text = ir::lower(program, library)?;
    let context = Context::create();
    let input = MemoryBuffer::create_from_memory_range_copy(text.as_bytes(), "verum");
    let module = context
        .create_module_from_ir(input)
        .map_err(|e| io::Error::other(format!("LLVM IR parsing failed: {e}")))?;
    module.set_triple(&triple);
    module.set_data_layout(&machine.get_target_data().get_data_layout());
    let verify = || {
        module
            .verify()
            .map_err(|e| io::Error::other(format!("LLVM verification failed: {e}")))
    };
    verify()?;
    if profile == Profile::Release {
        module
            .run_passes("default<O2>", &machine, PassBuilderOptions::create())
            .map_err(|e| io::Error::other(format!("LLVM optimization failed: {e}")))?;
        verify()?;
    }
    match kind {
        Emit::Llvm => Ok(module.print_to_string().to_bytes().to_vec()),
        Emit::Object => machine
            .write_to_memory_buffer(&module, FileType::Object)
            .map(|bytes| bytes.as_slice().to_vec())
            .map_err(|e| io::Error::other(format!("LLVM object emission failed: {e}"))),
    }
}

/// Link an already emitted object using the embedded runtime.
pub fn link_object(object: &[u8], output: &Path) -> io::Result<()> {
    link::executable(object, output)
}

pub fn build(program: &Program, profile: Profile, output: &Path) -> io::Result<()> {
    let object = emit(program, profile, Emit::Object)?;
    link::executable(&object, output)
}

/// Independently relink without publishing or executing the program.
pub fn reproduce(program: &Program, profile: Profile) -> io::Result<Vec<u8>> {
    link::reproduce(&emit(program, profile, Emit::Object)?)
}
