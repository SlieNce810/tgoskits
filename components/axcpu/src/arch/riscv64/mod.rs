pub(crate) use super::riscv::{barrier, cache, context, interrupt, registers, trap};

pub mod asm;
pub(crate) mod boot;

#[cfg(feature = "paging")]
pub(crate) mod paging;

#[cfg(feature = "uspace")]
pub mod uspace;

pub(crate) mod timer;

// Preserve the native local-invalidation cost threshold.
#[cfg(feature = "paging")]
pub(crate) const TLB_RANGE_PAGE_LIMIT: usize = 64;

pub(crate) mod capability;

#[cfg(feature = "virtualization")]
pub(crate) mod virtualization;

mod entry;

// Legacy RISC-V fixups use a section base; the other formats use each field.
#[cfg(feature = "exception-table")]
pub(crate) const EX_TABLE_RELATIVE_TO_START: bool = true;

#[cfg(feature = "paging")]
pub(crate) mod mmu;
