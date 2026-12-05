//! ESP32-P4 CLIC and Interrupt Matrix routing helpers.

use crate::{Peripherals, regs};

impl Peripherals {
    /// Configures the current hart's CLIC for 3-bit priority levels (`NLBITS = 3`)
    /// and sets the machine interrupt threshold (`mintthresh`, CSR `0x347`) to zero.
    ///
    /// # Safety
    /// The calling hart must exclusively own its core-local CLIC and `mintthresh`
    /// CSR, with local interrupts masked during initialization.
    pub unsafe fn init_local_clic(&self) {
        let clic = self.window(regs::CLIC_BASE, regs::CLIC_SIZE);
        clic.write(regs::CLIC_INT_CONFIG_OFFSET, regs::CLIC_INT_CONFIG_NLBITS_3);
        // SAFETY: The caller guarantees exclusive ownership of this hart's
        // machine interrupt threshold register (`mintthresh`, CSR 0x347).
        unsafe { core::arch::asm!("csrw 0x347, zero", options(nostack)) };
    }

    /// Routes an ESP32-P4 Interrupt Matrix `source` to CLIC `vector` on `core_id`.
    pub fn route_intmtx(&self, core_id: usize, source: usize, vector: usize) {
        let base = if core_id == 0 {
            regs::INTMTX_CORE0_BASE
        } else {
            regs::INTMTX_CORE1_BASE
        };
        let matrix = self.window(base, regs::INTMTX_SIZE);
        matrix.write(source * 4, vector as u32);
    }

    /// Configures a non-vectored, active-high level-triggered CLIC input on the
    /// current hart.
    pub fn configure_local_clic_level(&self, vector: usize, enabled: bool) {
        let clic = self.window(regs::CLIC_BASE, regs::CLIC_SIZE);
        let value = if enabled {
            regs::CLIC_ENTRY_LEVEL_ENABLED
        } else {
            regs::CLIC_ENTRY_LEVEL_MASKED
        };
        clic.write(0x1000 + 4 * vector, value);
    }

    /// Masks or unmasks a CLIC input on the current hart using its byte IE register.
    pub fn set_local_clic_enable(&self, vector: usize, enabled: bool) {
        let ctrl = self.window(regs::CLIC_CTRL_BASE, regs::CLIC_CTRL_SIZE);
        ctrl.write(vector * 4 + 1, u8::from(enabled));
    }
}
