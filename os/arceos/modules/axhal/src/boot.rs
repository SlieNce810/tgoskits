//! Boot metadata exposed through protocol-independent accessors.

/// Returns boot arguments when the selected backend provides them.
pub fn bootargs() -> Option<&'static str> {
    #[cfg(all(
        ax_platform_dyn,
        not(any(test, feature = "host-test", target_arch = "riscv32"))
    ))]
    if let Some(value) = axplat_dyn::bootargs() {
        return Some(value);
    }
    #[cfg(feature = "dtb")]
    {
        crate::dtb::get_chosen_bootargs()
    }
    #[cfg(not(feature = "dtb"))]
    {
        None
    }
}

/// A validated reserved archive range.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InitramfsRange {
    pub start: usize,
    pub end: usize,
    pub reclaimable: bool,
}

#[cfg(all(
    ax_platform_dyn,
    not(any(test, feature = "host-test", target_arch = "riscv32"))
))]
pub fn initramfs_range() -> Option<InitramfsRange> {
    axplat_dyn::initramfs_range().map(|range| InitramfsRange {
        start: range.start,
        end: range.end,
        reclaimable: range.reclaimable,
    })
}

#[cfg(not(all(
    ax_platform_dyn,
    not(any(test, feature = "host-test", target_arch = "riscv32"))
)))]
pub fn initramfs_range() -> Option<InitramfsRange> {
    None
}

/// Claims the reserved external archive, if any.
pub fn take_initramfs_range() -> Option<Initramfs> {
    #[cfg(all(
        ax_platform_dyn,
        not(any(test, feature = "host-test", target_arch = "riscv32"))
    ))]
    {
        axplat_dyn::take_initramfs_range().map(|inner| Initramfs { inner })
    }
    #[cfg(not(all(
        ax_platform_dyn,
        not(any(test, feature = "host-test", target_arch = "riscv32"))
    )))]
    {
        None
    }
}

/// Unique archive ownership kept inside the HAL.
#[derive(Debug)]
pub struct Initramfs {
    #[cfg(all(
        ax_platform_dyn,
        not(any(test, feature = "host-test", target_arch = "riscv32"))
    ))]
    inner: axplat_dyn::Initramfs,
    #[cfg(not(all(
        ax_platform_dyn,
        not(any(test, feature = "host-test", target_arch = "riscv32"))
    )))]
    unavailable: core::convert::Infallible,
}

impl Initramfs {
    pub fn bytes(&self) -> &[u8] {
        cfg_select! {
            all(
                ax_platform_dyn,
                not(any(test, feature = "host-test", target_arch = "riscv32"))
            ) => self.inner.bytes(),
            _ => match self.unavailable {},
        }
    }

    pub fn finish(self) -> Option<InitramfsReclaim> {
        cfg_select! {
            all(
                ax_platform_dyn,
                not(any(test, feature = "host-test", target_arch = "riscv32"))
            ) => self.inner.finish().map(|inner| InitramfsReclaim { inner }),
            _ => match self.unavailable {},
        }
    }
}

/// One-shot transfer of complete archive pages to the general allocator.
#[derive(Debug)]
pub struct InitramfsReclaim {
    #[cfg(all(
        ax_platform_dyn,
        not(any(test, feature = "host-test", target_arch = "riscv32"))
    ))]
    inner: axplat_dyn::InitramfsReclaim,
    #[cfg(not(all(
        ax_platform_dyn,
        not(any(test, feature = "host-test", target_arch = "riscv32"))
    )))]
    unavailable: core::convert::Infallible,
}

impl InitramfsReclaim {
    pub fn range(&self) -> ax_memory_addr::PhysAddrRange {
        cfg_select! {
            all(
                ax_platform_dyn,
                not(any(test, feature = "host-test", target_arch = "riscv32"))
            ) => {
                let range = self.inner.range();
                ax_memory_addr::PhysAddrRange::from_start_size(
                    (range.start as usize).into(),
                    range.len as usize,
                )
            }
            _ => match self.unavailable {},
        }
    }

    /// # Safety
    /// The complete range must have been successfully transferred to the allocator.
    pub unsafe fn complete(self) {
        cfg_select! {
            all(
                ax_platform_dyn,
                not(any(test, feature = "host-test", target_arch = "riscv32"))
            ) => {
                // SAFETY: forwarded from the caller's successful transfer proof.
                unsafe { self.inner.complete() };
            }
            _ => match self.unavailable {},
        }
    }
}

/// Returns the trusted firmware seed captured during early boot.
pub fn boot_entropy() -> Option<[u8; 32]> {
    #[cfg(all(
        ax_platform_dyn,
        not(any(test, feature = "host-test", target_arch = "riscv32"))
    ))]
    {
        axplat_dyn::boot_entropy()
    }
    #[cfg(not(all(
        ax_platform_dyn,
        not(any(test, feature = "host-test", target_arch = "riscv32"))
    )))]
    {
        None
    }
}

#[cfg(all(
    ax_platform_dyn,
    not(any(test, feature = "host-test", target_arch = "riscv32"))
))]
pub use axplat_dyn::{ExecutionSnapshot, HandoffError, PhysicalRange};
