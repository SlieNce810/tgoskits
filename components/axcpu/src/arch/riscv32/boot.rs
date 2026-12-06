//! Helper functions to initialize the CPU states on systems bootstrapping.

pub use super::super::riscv::boot::jump_to;

/// Initializes trap handling on the current CPU.
///
/// In detail, it initializes the machine trap vector on RV32 M-mode platforms.
pub fn init_trap() {
    unsafe extern "C" {
        fn trap_vector_base();
    }
    // SAFETY: `trap_vector_base` is a four-byte aligned machine trap vector.
    unsafe {
        crate::asm::write_trap_vector_base(trap_vector_base as *const () as usize);
    }
}

/// Returns the current running address of the Machine boot vector.
pub fn boot_vector() -> usize {
    unsafe extern "C" {
        fn trap_vector_base();
    }
    trap_vector_base as *const () as usize
}

/// Installs the Machine boot vector in direct mode.
///
/// # Safety
/// Execute in M-mode with IRQs masked and a valid Machine stack and boot
/// handler. All handler code must remain mapped until the owner installs
/// runtime vectors.
pub unsafe fn install_boot_vector() {
    // SAFETY: the owner retains the CPU vector and the Machine stack contract,
    // and `boot_vector()` returns the linked four-byte aligned trap entry.
    unsafe { crate::asm::write_trap_vector_base(boot_vector()) };
}
