pub(crate) use super::riscv::{barrier, cache, context, interrupt, registers, trap};

pub mod asm;
pub(crate) mod boot;
pub(crate) mod timer;

#[cfg(feature = "paging")]
compile_error!("RISC-V RV32 M-mode has no MMU support");

#[cfg(feature = "uspace")]
compile_error!("RISC-V RV32 M-mode does not support user space");

#[cfg(feature = "virtualization")]
compile_error!("RISC-V RV32 M-mode does not support virtualization in this backend");

#[cfg(feature = "fp-simd")]
compile_error!(
    "RISC-V RV32 M-mode does not support hardware floating-point (fp-simd) in this backend"
);

#[cfg(feature = "riscv-thead-mae")]
compile_error!("RISC-V RV32 M-mode does not support T-Head MAE extensions");

// Legacy RISC-V fixups use a section base; the other formats use each field.
#[cfg(feature = "exception-table")]
pub(crate) const EX_TABLE_RELATIVE_TO_START: bool = true;
