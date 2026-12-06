use ax_memory_addr::{PhysAddr, VirtAddr, VirtAddrRange};
use ax_plat::mem::{
    CpuSharedMemoryModel, DCacheOp, IomapAttrs, IomapDecision, IomapError, RawRange,
    StageOneTlbDomain, VirtualAddressSpaceError, VirtualAddressSpaceLayout,
};

use super::Machine;

#[ax_plat::impl_plat_interface]
impl ax_plat::mem::MemIf for Machine {
    fn cpu_shared_memory_model() -> CpuSharedMemoryModel {
        CpuSharedMemoryModel::Coherent
    }

    fn stage_one_tlb_domain() -> StageOneTlbDomain {
        StageOneTlbDomain::Unavailable
    }

    fn phys_ram_ranges() -> &'static [RawRange] {
        somehal::arch::ram()
    }

    fn reserved_phys_ram_ranges() -> &'static [RawRange] {
        somehal::arch::reserved_ram()
    }

    fn mmio_ranges() -> &'static [RawRange] {
        somehal::arch::MMIO_RANGES
    }

    fn prepare_iomap(
        addr: PhysAddr,
        size: usize,
        attrs: IomapAttrs,
    ) -> Result<IomapDecision, IomapError> {
        let start = addr.as_usize();
        if attrs == IomapAttrs::DEVICE
            && size != 0
            && Self::mmio_ranges().iter().any(|&(base, len)| {
                start >= base && start.checked_add(size).is_some_and(|end| end <= base + len)
            })
        {
            Ok(IomapDecision::Mapped(VirtAddr::from_usize(start)))
        } else {
            Err(IomapError::Unsupported)
        }
    }

    fn phys_to_virt(addr: PhysAddr) -> VirtAddr {
        VirtAddr::from_usize(addr.as_usize())
    }

    fn virt_to_phys(addr: VirtAddr) -> PhysAddr {
        let raw = addr.as_usize();
        PhysAddr::from_usize(somehal::arch::cache::from_non_cacheable_alias(raw).unwrap_or(raw))
    }

    fn virtual_address_space() -> Result<VirtualAddressSpaceLayout, VirtualAddressSpaceError> {
        let ranges = Self::phys_ram_ranges();
        let start = ranges[0].0;
        let last = ranges[ranges.len() - 1];
        let end = last.0 + last.1;
        VirtualAddressSpaceLayout::try_new(
            VirtAddrRange::from_start_size(0.into(), 0),
            VirtAddrRange::from_start_size(start.into(), end - start),
        )
    }

    fn user_aspace_needs_kernel_mappings() -> bool {
        false
    }

    fn dcache_range(op: DCacheOp, addr: VirtAddr, size: usize) {
        let base = addr.as_usize();
        match op {
            DCacheOp::Clean => somehal::arch::cache::dcache_clean(base, size),
            DCacheOp::Invalidate => somehal::arch::cache::dcache_invalidate(base, size),
            DCacheOp::CleanInvalidate => somehal::arch::cache::dcache_clean_invalidate(base, size),
        }
    }

    fn dma_coherent_alias(paddr: PhysAddr, size: usize) -> Option<VirtAddr> {
        somehal::arch::cache::to_non_cacheable_alias(paddr.as_usize(), size)
            .map(VirtAddr::from_usize)
    }

    fn dma_coherent_before_map_uncached(addr: VirtAddr, size: usize) {
        let cached = Self::virt_to_phys(addr).as_usize();
        somehal::arch::cache::dcache_clean_invalidate(cached, size);
        ax_cpu::barrier::data_fence();
    }

    fn dma_coherent_before_unmap_uncached(addr: VirtAddr, size: usize) {
        let cached = Self::virt_to_phys(addr).as_usize();
        somehal::arch::cache::dcache_invalidate(cached, size);
        ax_cpu::barrier::data_fence();
    }

    fn dma_coherent_after_mapping_update() {
        ax_cpu::barrier::data_fence();
    }
}
