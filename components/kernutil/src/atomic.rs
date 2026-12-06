//! Portable 64-bit atomics shared by the scheduler and runtime crates.
//!
//! On `riscv32` (and other targets without native 64-bit atomics), the
//! fallback implementation serializes 64-bit accesses with an internal spin
//! lock and local interrupt masking. On `riscv32`, interrupt masking toggles
//! `mstatus.MIE` (bit 3) and therefore carries a strict **M-mode** execution
//! precondition: callers must never invoke the `riscv32` fallback in S-mode
//! (accessing `mstatus` traps as an illegal instruction, and `sstatus.SIE` is
//! not masked).

#[cfg(target_has_atomic = "64")]
pub use core::sync::atomic::{AtomicI64, AtomicU64};

#[cfg(any(not(target_has_atomic = "64"), test))]
mod fallback {
    #[cfg(target_arch = "riscv32")]
    use core::arch::asm;
    use core::{
        cell::UnsafeCell,
        sync::atomic::{AtomicU32, Ordering},
    };

    /// A lock-protected 64-bit integer for targets without native 64-bit atomics.
    ///
    /// On `riscv32`, acquiring this lock clears and restores `mstatus.MIE`, so
    /// operations on this type require M-mode execution and must not be used in
    /// S-mode.
    #[repr(C)]
    #[derive(Debug)]
    pub struct AtomicU64 {
        value: UnsafeCell<u64>,
        lock: AtomicU32,
    }

    // The lock serializes every access to `value`; the lock's acquire/release
    // operations publish the protected value to all observers.
    unsafe impl Send for AtomicU64 {}
    unsafe impl Sync for AtomicU64 {}

    impl Default for AtomicU64 {
        fn default() -> Self {
            Self::new(0)
        }
    }

    impl AtomicU64 {
        pub const fn new(value: u64) -> Self {
            Self {
                value: UnsafeCell::new(value),
                lock: AtomicU32::new(0),
            }
        }

        pub fn get_mut(&mut self) -> &mut u64 {
            self.value.get_mut()
        }

        pub fn into_inner(self) -> u64 {
            self.value.into_inner()
        }

        pub fn load(&self, _order: Ordering) -> u64 {
            let _guard = self.lock();
            // SAFETY: the lock excludes all other accesses to `value`.
            unsafe { *self.value.get() }
        }

        pub fn store(&self, value: u64, _order: Ordering) {
            let _guard = self.lock();
            // SAFETY: the lock excludes all other accesses to `value`.
            unsafe { *self.value.get() = value };
        }

        pub fn swap(&self, value: u64, _order: Ordering) -> u64 {
            let _guard = self.lock();
            // SAFETY: the lock excludes all other accesses to `value`.
            unsafe { core::mem::replace(&mut *self.value.get(), value) }
        }

        pub fn compare_exchange(
            &self,
            current: u64,
            new: u64,
            _success: Ordering,
            _failure: Ordering,
        ) -> Result<u64, u64> {
            let _guard = self.lock();
            // SAFETY: the lock excludes all other accesses to `value`.
            unsafe {
                let value = &mut *self.value.get();
                if *value == current {
                    *value = new;
                    Ok(current)
                } else {
                    Err(*value)
                }
            }
        }

        pub fn compare_exchange_weak(
            &self,
            current: u64,
            new: u64,
            success: Ordering,
            failure: Ordering,
        ) -> Result<u64, u64> {
            self.compare_exchange(current, new, success, failure)
        }

        pub fn fetch_add(&self, value: u64, order: Ordering) -> u64 {
            self.update(order, |current| current.wrapping_add(value))
        }

        pub fn fetch_sub(&self, value: u64, order: Ordering) -> u64 {
            self.update(order, |current| current.wrapping_sub(value))
        }

        pub fn fetch_or(&self, value: u64, order: Ordering) -> u64 {
            self.update(order, |current| current | value)
        }

        pub fn fetch_and(&self, value: u64, order: Ordering) -> u64 {
            self.update(order, |current| current & value)
        }

        pub fn fetch_max(&self, value: u64, order: Ordering) -> u64 {
            self.update(order, |current| current.max(value))
        }

        pub fn fetch_min(&self, value: u64, order: Ordering) -> u64 {
            self.update(order, |current| current.min(value))
        }

        pub fn fetch_update<F>(
            &self,
            _set_order: Ordering,
            _fetch_order: Ordering,
            mut update: F,
        ) -> Result<u64, u64>
        where
            F: FnMut(u64) -> Option<u64>,
        {
            let _guard = self.lock();
            // SAFETY: the lock excludes all other accesses to `value`.
            unsafe {
                let value = &mut *self.value.get();
                let current = *value;
                if let Some(next) = update(current) {
                    *value = next;
                    Ok(current)
                } else {
                    Err(current)
                }
            }
        }

        pub fn try_update<F>(
            &self,
            set_order: Ordering,
            fetch_order: Ordering,
            update: F,
        ) -> Result<u64, u64>
        where
            F: FnMut(u64) -> Option<u64>,
        {
            self.fetch_update(set_order, fetch_order, update)
        }

        fn update(&self, _order: Ordering, update: impl FnOnce(u64) -> u64) -> u64 {
            let _guard = self.lock();
            // SAFETY: the lock excludes all other accesses to `value`.
            unsafe {
                let value = &mut *self.value.get();
                let current = *value;
                *value = update(current);
                current
            }
        }

        fn lock(&self) -> LockGuard<'_> {
            let irq_state = irq_save();
            loop {
                if self
                    .lock
                    .compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
                    .is_ok()
                {
                    return LockGuard {
                        lock: &self.lock,
                        irq_state,
                    };
                }
                core::hint::spin_loop();
            }
        }
    }

    struct LockGuard<'a> {
        lock: &'a AtomicU32,
        irq_state: usize,
    }

    impl Drop for LockGuard<'_> {
        fn drop(&mut self) {
            self.lock.store(0, Ordering::Release);
            irq_restore(self.irq_state);
        }
    }

    /// Clears `mstatus.MIE` (bit 3) and returns the prior `mstatus` value.
    ///
    /// # Precondition
    ///
    /// Must execute in **Machine mode (M-mode)**. Do not call in S-mode, where
    /// accessing `mstatus` traps as an illegal instruction and `sstatus.SIE` is
    /// separate.
    #[cfg(target_arch = "riscv32")]
    fn irq_save() -> usize {
        let state: usize;
        // SAFETY: caller upholds the M-mode precondition; this only clears
        // `mstatus.MIE` (bit 3) and returns the previous `mstatus` value for the
        // matching `irq_restore`.
        unsafe {
            asm!(
                "csrrc {state}, mstatus, {mie}",
                state = out(reg) state,
                mie = in(reg) (1usize << 3),
                options(nostack, preserves_flags),
            );
        }
        state
    }

    /// Restores `mstatus.MIE` (bit 3) from a token returned by [`irq_save`].
    ///
    /// # Precondition
    ///
    /// Must execute on the same hart in **Machine mode (M-mode)**; never call
    /// in S-mode.
    #[cfg(target_arch = "riscv32")]
    fn irq_restore(state: usize) {
        if state & (1usize << 3) != 0 {
            // SAFETY: caller upholds the M-mode precondition; restores only the
            // `mstatus.MIE` bit saved by `irq_save` on this same CPU.
            unsafe {
                asm!(
                    "csrs mstatus, {mie}",
                    mie = in(reg) (1usize << 3),
                    options(nostack, preserves_flags),
                );
            }
        }
    }

    // Non-riscv32 builds only compile this module under `cfg(test)` on hosts
    // (or non-riscv32 targets without 64-bit atomics), where `self.lock` still
    // serializes concurrent threads without hardware interrupt CSR access.
    #[cfg(not(target_arch = "riscv32"))]
    const fn irq_save() -> usize {
        0
    }

    #[cfg(not(target_arch = "riscv32"))]
    const fn irq_restore(_state: usize) {}

    /// Signed view over the same lock-protected representation.
    #[repr(transparent)]
    #[derive(Debug)]
    pub struct AtomicI64(AtomicU64);

    unsafe impl Send for AtomicI64 {}
    unsafe impl Sync for AtomicI64 {}

    impl Default for AtomicI64 {
        fn default() -> Self {
            Self::new(0)
        }
    }

    impl AtomicI64 {
        pub const fn new(value: i64) -> Self {
            Self(AtomicU64::new(value as u64))
        }

        pub fn get_mut(&mut self) -> &mut i64 {
            // SAFETY: `AtomicI64` stores the two's-complement bit pattern of an
            // `i64` in an exclusively borrowed `u64` cell.
            unsafe { &mut *(self.0.get_mut() as *mut u64 as *mut i64) }
        }

        pub fn into_inner(self) -> i64 {
            self.0.into_inner() as i64
        }

        pub fn load(&self, order: Ordering) -> i64 {
            self.0.load(order) as i64
        }

        pub fn store(&self, value: i64, order: Ordering) {
            self.0.store(value as u64, order)
        }

        pub fn swap(&self, value: i64, order: Ordering) -> i64 {
            self.0.swap(value as u64, order) as i64
        }

        pub fn compare_exchange(
            &self,
            current: i64,
            new: i64,
            success: Ordering,
            failure: Ordering,
        ) -> Result<i64, i64> {
            self.0
                .compare_exchange(current as u64, new as u64, success, failure)
                .map(|value| value as i64)
                .map_err(|value| value as i64)
        }

        pub fn compare_exchange_weak(
            &self,
            current: i64,
            new: i64,
            success: Ordering,
            failure: Ordering,
        ) -> Result<i64, i64> {
            self.compare_exchange(current, new, success, failure)
        }

        pub fn fetch_add(&self, value: i64, order: Ordering) -> i64 {
            self.0.fetch_add(value as u64, order) as i64
        }

        pub fn fetch_sub(&self, value: i64, order: Ordering) -> i64 {
            self.0.fetch_sub(value as u64, order) as i64
        }

        pub fn fetch_or(&self, value: i64, order: Ordering) -> i64 {
            self.0.fetch_or(value as u64, order) as i64
        }

        pub fn fetch_and(&self, value: i64, order: Ordering) -> i64 {
            self.0.fetch_and(value as u64, order) as i64
        }

        pub fn fetch_max(&self, value: i64, order: Ordering) -> i64 {
            self.fetch_update(order, order, |current| (current < value).then_some(value))
                .unwrap_or_else(|current| current)
        }

        pub fn fetch_min(&self, value: i64, order: Ordering) -> i64 {
            self.fetch_update(order, order, |current| (current > value).then_some(value))
                .unwrap_or_else(|current| current)
        }

        pub fn fetch_update<F>(
            &self,
            set_order: Ordering,
            fetch_order: Ordering,
            mut update: F,
        ) -> Result<i64, i64>
        where
            F: FnMut(i64) -> Option<i64>,
        {
            self.0
                .fetch_update(set_order, fetch_order, |value| {
                    update(value as i64).map(|v| v as u64)
                })
                .map(|value| value as i64)
                .map_err(|value| value as i64)
        }

        pub fn try_update<F>(
            &self,
            set_order: Ordering,
            fetch_order: Ordering,
            update: F,
        ) -> Result<i64, i64>
        where
            F: FnMut(i64) -> Option<i64>,
        {
            self.fetch_update(set_order, fetch_order, update)
        }
    }
}

#[cfg(not(target_has_atomic = "64"))]
pub use fallback::{AtomicI64, AtomicU64};

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;

    use super::fallback::{AtomicI64, AtomicU64};

    #[test]
    fn fallback_atomic_u64_crosses_word_boundaries_and_preserves_ops() {
        let mut atom = AtomicU64::new(0x0000_0000_ffff_ffff);
        assert_eq!(atom.load(Ordering::Acquire), 0x0000_0000_ffff_ffff);

        // Carry across the 32-bit low/high word boundary and borrow back.
        assert_eq!(atom.fetch_add(1, Ordering::AcqRel), 0x0000_0000_ffff_ffff);
        assert_eq!(atom.load(Ordering::Acquire), 0x0000_0001_0000_0000);
        assert_eq!(atom.fetch_sub(2, Ordering::AcqRel), 0x0000_0001_0000_0000);
        assert_eq!(atom.load(Ordering::Acquire), 0x0000_0000_ffff_fffe);

        assert_eq!(
            atom.fetch_or(0x8000_0000_0000_0001, Ordering::AcqRel),
            0x0000_0000_ffff_fffe
        );
        assert_eq!(
            atom.fetch_and(0x0000_0001_0000_00ff, Ordering::AcqRel),
            0x8000_0000_ffff_ffff
        );
        assert_eq!(atom.load(Ordering::Relaxed), 0x0000_0000_0000_00ff);

        atom.store(0x0000_0002_0000_0000, Ordering::Release);
        assert_eq!(
            atom.fetch_max(0x0000_0001_ffff_ffff, Ordering::AcqRel),
            0x0000_0002_0000_0000
        );
        assert_eq!(atom.load(Ordering::Acquire), 0x0000_0002_0000_0000);
        assert_eq!(
            atom.fetch_max(0x0000_0003_0000_0001, Ordering::AcqRel),
            0x0000_0002_0000_0000
        );
        assert_eq!(
            atom.fetch_min(0x0000_0001_ffff_ffff, Ordering::AcqRel),
            0x0000_0003_0000_0001
        );
        assert_eq!(atom.load(Ordering::Acquire), 0x0000_0001_ffff_ffff);

        // Wraparound at u64::MAX <-> 0.
        assert_eq!(atom.swap(u64::MAX, Ordering::AcqRel), 0x0000_0001_ffff_ffff);
        assert_eq!(atom.fetch_add(1, Ordering::AcqRel), u64::MAX);
        assert_eq!(atom.fetch_sub(1, Ordering::AcqRel), 0);
        assert_eq!(atom.load(Ordering::Acquire), u64::MAX);

        assert_eq!(
            atom.compare_exchange(0, 1, Ordering::AcqRel, Ordering::Acquire),
            Err(u64::MAX)
        );
        assert_eq!(
            atom.compare_exchange(
                u64::MAX,
                0x0000_0001_0000_0002,
                Ordering::AcqRel,
                Ordering::Acquire
            ),
            Ok(u64::MAX)
        );
        assert_eq!(
            atom.compare_exchange_weak(0, 1, Ordering::AcqRel, Ordering::Acquire),
            Err(0x0000_0001_0000_0002)
        );
        assert_eq!(
            atom.compare_exchange_weak(
                0x0000_0001_0000_0002,
                0x0000_0002_0000_0003,
                Ordering::AcqRel,
                Ordering::Acquire
            ),
            Ok(0x0000_0001_0000_0002)
        );

        assert_eq!(
            atom.fetch_update(Ordering::AcqRel, Ordering::Acquire, |cur| {
                Some(cur.wrapping_sub(4))
            }),
            Ok(0x0000_0002_0000_0003)
        );
        assert_eq!(atom.load(Ordering::Acquire), 0x0000_0001_ffff_ffff);
        assert_eq!(
            atom.fetch_update(Ordering::AcqRel, Ordering::Acquire, |_| None),
            Err(0x0000_0001_ffff_ffff)
        );
        assert_eq!(
            atom.try_update(Ordering::AcqRel, Ordering::Acquire, |cur| Some(cur + 1)),
            Ok(0x0000_0001_ffff_ffff)
        );
        assert_eq!(
            atom.try_update(Ordering::AcqRel, Ordering::Acquire, |_| None),
            Err(0x0000_0002_0000_0000)
        );

        *atom.get_mut() |= 0x0000_0000_0000_0042;
        assert_eq!(atom.into_inner(), 0x0000_0002_0000_0042);
    }

    #[test]
    fn fallback_atomic_i64_handles_signed_extrema_and_word_boundaries() {
        let mut atom = AtomicI64::new(-2);
        assert_eq!(atom.load(Ordering::Acquire), -2);

        // Cross -1 <-> 0 and the signed 32-bit boundary.
        assert_eq!(atom.fetch_add(3, Ordering::AcqRel), -2);
        assert_eq!(atom.load(Ordering::Acquire), 1);
        assert_eq!(atom.fetch_sub(i64::from(i32::MAX) + 2, Ordering::AcqRel), 1);
        assert_eq!(atom.load(Ordering::Acquire), i64::from(i32::MIN));

        // Signed overflow wrap at i64::MIN <-> i64::MAX.
        atom.store(i64::MIN, Ordering::Release);
        assert_eq!(atom.fetch_sub(1, Ordering::AcqRel), i64::MIN);
        assert_eq!(atom.load(Ordering::Acquire), i64::MAX);
        assert_eq!(atom.fetch_add(1, Ordering::AcqRel), i64::MAX);
        assert_eq!(atom.load(Ordering::Acquire), i64::MIN);

        assert_eq!(atom.swap(-2, Ordering::AcqRel), i64::MIN);
        assert_eq!(atom.fetch_max(-5, Ordering::AcqRel), -2);
        assert_eq!(atom.fetch_min(-5, Ordering::AcqRel), -2);
        assert_eq!(atom.load(Ordering::Acquire), -5);
        assert_eq!(atom.fetch_max(1, Ordering::AcqRel), -5);
        assert_eq!(atom.load(Ordering::Acquire), 1);

        assert_eq!(atom.fetch_or(i64::MIN, Ordering::AcqRel), 1);
        assert_eq!(atom.load(Ordering::Acquire), i64::MIN | 1);
        assert_eq!(atom.fetch_and(-2, Ordering::AcqRel), i64::MIN | 1);
        assert_eq!(atom.load(Ordering::Acquire), i64::MIN);

        assert_eq!(
            atom.compare_exchange(0, -1, Ordering::AcqRel, Ordering::Acquire),
            Err(i64::MIN)
        );
        assert_eq!(
            atom.compare_exchange(i64::MIN, -1, Ordering::AcqRel, Ordering::Acquire),
            Ok(i64::MIN)
        );
        assert_eq!(
            atom.compare_exchange_weak(0, 1, Ordering::AcqRel, Ordering::Acquire),
            Err(-1)
        );
        assert_eq!(
            atom.compare_exchange_weak(
                -1,
                0x0000_0001_0000_0000,
                Ordering::AcqRel,
                Ordering::Acquire
            ),
            Ok(-1)
        );

        assert_eq!(
            atom.fetch_update(Ordering::AcqRel, Ordering::Acquire, |cur| Some(-cur)),
            Ok(0x0000_0001_0000_0000)
        );
        assert_eq!(
            atom.fetch_update(Ordering::AcqRel, Ordering::Acquire, |_| None),
            Err(-0x0000_0001_0000_0000)
        );
        assert_eq!(
            atom.try_update(Ordering::AcqRel, Ordering::Acquire, |cur| Some(cur - 1)),
            Ok(-0x0000_0001_0000_0000)
        );
        assert_eq!(
            atom.try_update(Ordering::AcqRel, Ordering::Acquire, |_| None),
            Err(-0x0000_0001_0000_0001)
        );

        *atom.get_mut() = -0x1234_5678_9abc_def0;
        assert_eq!(atom.into_inner(), -0x1234_5678_9abc_def0);
    }
}
