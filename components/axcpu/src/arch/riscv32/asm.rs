//! RV32 M-mode instruction wrappers.

pub use super::super::riscv::asm::*;

/// Enables machine interrupts.
#[inline]
pub fn enable_irqs() {
    // SAFETY: the caller owns the local machine interrupt state.
    unsafe { riscv::register::mstatus::set_mie() }
}

/// Disables machine interrupts.
#[inline]
pub fn disable_irqs() {
    // SAFETY: clearing MIE cannot expose an interrupting instruction.
    unsafe { riscv::register::mstatus::clear_mie() }
}

/// Returns whether machine interrupts are enabled.
#[inline]
pub fn irqs_enabled() -> bool {
    riscv::register::mstatus::read().mie()
}

/// Halts this hart until an interrupt arrives.
#[inline]
pub fn halt() -> ! {
    disable_irqs();
    loop {
        riscv::asm::wfi();
    }
}

/// Installs a direct machine trap vector.
///
/// # Safety
/// The address must point to a four-byte aligned machine-mode trap handler.
#[inline]
pub unsafe fn write_trap_vector_base(vector: usize) {
    let mut value = riscv::register::mtvec::read();
    value.set_address(vector);
    value.set_trap_mode(riscv::register::mtvec::TrapMode::Direct);
    // SAFETY: validated by the caller and owned by the current hart.
    unsafe { riscv::register::mtvec::write(value) };
}

/// Installs a CLIC non-vectored machine trap vector (`mtvec[1:0] = 0b11`).
///
/// # Safety
/// The current hart must implement RISC-V CLIC mode and `vector` must be at
/// least 64-byte aligned, pointing to a permanent machine-mode trap entry that
/// preserves `mcause` across `mret`.
#[inline]
pub unsafe fn write_clic_trap_vector_base(vector: usize) {
    debug_assert_eq!(vector & 0x3f, 0, "CLIC mtvec base must be 64-byte aligned");
    let encoded = (vector & !0x3f) | 0b11;
    // SAFETY: caller upholds CLIC hardware support and permanent vector alignment.
    unsafe { core::arch::asm!("csrw mtvec, {}", in(reg) encoded, options(nostack)) };
}
