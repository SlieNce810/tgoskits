//! Shared RISC-V assembly wrappers independent of privilege mode or XLEN.

#[cfg(kernel_tls)]
use crate::KernelTlsBase;

/// Relaxes the current CPU and waits for interrupts.
///
/// It must be called with interrupts enabled, otherwise it will never return.
#[inline]
pub fn wait_for_irqs() {
    riscv::asm::wfi()
}

/// Waits for an interrupt after the caller masks local IRQ delivery.
///
/// RISC-V `WFI` may resume for a locally enabled pending interrupt regardless
/// of global IE. Keeping IE clear through `WFI` closes the scheduler
/// wake-loss window. The function returns with local IRQs enabled.
#[inline]
pub fn wait_for_irqs_disabled() {
    debug_assert!(!crate::asm::irqs_enabled());
    riscv::asm::wfi();
    crate::asm::enable_irqs();
}

/// Flushes the entire instruction cache.
#[inline]
pub fn flush_icache_all() {
    riscv::asm::fence_i();
}

/// Reads the current task's kernel thread pointer (`tp`).
///
/// The value is task-owned kernel TLS. CPU-local state is anchored by the
/// privilege scratch CSR and must not be inferred from this register.
#[inline]
#[cfg(kernel_tls)]
pub fn read_thread_pointer() -> KernelTlsBase {
    KernelTlsBase::new(super::registers::read_tp())
}

/// Writes the current task's kernel thread pointer (`tp`).
///
/// The value is task-owned kernel TLS. CPU-local state is anchored by the
/// privilege scratch CSR and must not be installed through this API.
///
/// # Safety
///
/// The caller must ensure that `tls_base` belongs to the execution context
/// currently being installed and remains valid while that context can run.
#[inline]
#[cfg(kernel_tls)]
pub unsafe fn write_thread_pointer(tls_base: KernelTlsBase) {
    // SAFETY: this TLS boundary owns the raw register transition.
    unsafe { super::registers::write_tp(tls_base.as_usize()) }
}

#[cfg(feature = "exception-table")]
core::arch::global_asm!(include_str!("kernel_copy.S"));
