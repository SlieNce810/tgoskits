//! Helper functions to initialize the CPU states on systems bootstrapping.

pub use super::super::riscv::boot::jump_to;

/// Initializes trap handling on the current CPU.
///
/// In detail, it initializes the trap vector on RISC-V platforms.
pub fn init_trap() {
    unsafe extern "C" {
        fn trap_vector_base();
    }
    unsafe {
        #[cfg(feature = "uspace")]
        riscv::register::sstatus::set_sum();
        crate::asm::write_trap_vector_base(trap_vector_base as *const () as usize);
    }
}

/// Returns the current running address of the supervisor boot vector.
pub fn boot_vector() -> usize {
    super::entry::boot::vector()
}

/// Installs the supervisor boot vector in direct mode.
///
/// # Safety
/// Execute at S mode with IRQs masked and a valid supervisor stack and boot
/// handler. No user may enter through this vector; all handler code must remain
/// mapped until the owner installs runtime vectors.
pub unsafe fn install_boot_vector() {
    // SAFETY: the owner retains the CPU vector and the supervisor stack contract.
    unsafe {
        core::arch::asm!("csrw stvec, {}", in(reg) boot_vector(), options(nostack));
    }
}
