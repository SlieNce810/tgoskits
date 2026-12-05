//! RV32 machine counter access.

macro_rules! read_u64_csr {
    ($low:literal, $high:literal) => {{
        loop {
            let high_before: u32;
            let low: u32;
            let high_after: u32;
            // SAFETY: these are read-only machine counter CSRs.
            unsafe {
                core::arch::asm!(concat!("csrr {0}, ", $high), out(reg) high_before, options(nomem, nostack));
                core::arch::asm!(concat!("csrr {0}, ", $low), out(reg) low, options(nomem, nostack));
                core::arch::asm!(concat!("csrr {0}, ", $high), out(reg) high_after, options(nomem, nostack));
            }
            if high_before == high_after {
                break (u64::from(high_after) << 32) | u64::from(low);
            }
        }
    }};
}

/// Reads the 64-bit `time` counter using a high-low-high tear-free sequence.
#[inline]
pub fn read_counter() -> u64 {
    read_u64_csr!("time", "timeh")
}

/// Reads the 64-bit cycle counter using a high-low-high tear-free sequence.
#[inline]
pub fn read_cycle_counter() -> u64 {
    read_u64_csr!("cycle", "cycleh")
}

/// Reads the 64-bit retired-instruction counter using a high-low-high tear-free sequence.
#[inline]
pub fn read_instruction_counter() -> u64 {
    read_u64_csr!("instret", "instreth")
}

/// Returns whether machine timer delivery is enabled in `mie`.
#[inline]
pub fn irq_enabled() -> bool {
    riscv::register::mie::read().is_enabled(riscv::interrupt::machine::Interrupt::MachineTimer)
}

/// Enables or disables machine timer delivery.
///
/// # Safety
/// The caller must have installed the timer trap handler before enabling it.
#[inline]
pub unsafe fn set_irq_enabled(enabled: bool) {
    if enabled {
        // SAFETY: the caller owns MTIE delivery.
        unsafe { riscv::register::mie::set_mtimer() };
    } else {
        // SAFETY: disabling a local source cannot create a trap.
        unsafe { riscv::register::mie::clear_mtimer() };
    }
}
