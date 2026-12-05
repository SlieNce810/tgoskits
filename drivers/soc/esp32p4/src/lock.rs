//! Lightweight IRQ-safe spinlock for shared ESP32-P4 peripheral registers.

use core::sync::atomic::{AtomicBool, Ordering};

/// Spinlock that masks local machine interrupts while held on `riscv32`.
pub(crate) struct IrqSpinLock {
    locked: AtomicBool,
}

impl IrqSpinLock {
    pub(crate) const fn new() -> Self {
        Self {
            locked: AtomicBool::new(false),
        }
    }

    pub(crate) fn lock(&self) -> IrqSpinGuard<'_> {
        #[cfg(target_arch = "riscv32")]
        let restore_mie = {
            let was_enabled = riscv::register::mstatus::read().mie();
            riscv::interrupt::machine::disable();
            was_enabled
        };

        while self
            .locked
            .compare_exchange_weak(false, true, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            core::hint::spin_loop();
        }

        IrqSpinGuard {
            lock: self,
            #[cfg(target_arch = "riscv32")]
            restore_mie,
        }
    }
}

pub(crate) struct IrqSpinGuard<'a> {
    lock: &'a IrqSpinLock,
    #[cfg(target_arch = "riscv32")]
    restore_mie: bool,
}

impl Drop for IrqSpinGuard<'_> {
    fn drop(&mut self) {
        self.lock.locked.store(false, Ordering::Release);
        #[cfg(target_arch = "riscv32")]
        if self.restore_mie {
            // SAFETY: Restoring the caller's prior M-mode interrupt-enable bit
            // after releasing the peripheral spinlock.
            unsafe { riscv::interrupt::machine::enable() };
        }
    }
}
