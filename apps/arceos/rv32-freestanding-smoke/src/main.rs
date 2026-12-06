#![no_std]
#![no_main]

use core::sync::atomic::Ordering;

use ax_std::{
    os::rtos::{RtPriority, SchedulePolicy, current_policy, set_current_policy},
    println,
    sync::Arc,
    thread,
    time::Duration,
    vec::Vec,
};
use kernutil::atomic::AtomicU64;

#[unsafe(no_mangle)]
fn main() {
    println!("RV32_TLSF_SMOKE_START");

    // 1. Verify TLSF heap allocation and deallocation on RV32.
    let mut values = Vec::with_capacity(64);
    for i in 0..64u32 {
        values.push(i.wrapping_mul(3) ^ 0x5a5a_a5a5);
    }
    assert_eq!(values.len(), 64);
    assert_eq!(values[63], 63u32.wrapping_mul(3) ^ 0x5a5a_a5a5);
    drop(values);

    // 2. Verify 64-bit atomic carry across the 32-bit word boundary across threads.
    let counter = Arc::new(AtomicU64::new(0x0000_0000_ffff_fffe));
    let worker_counter = Arc::clone(&counter);
    let worker = thread::Builder::new()
        .name(ax_std::string::String::from("rv32-worker"))
        .policy(SchedulePolicy::fifo(RtPriority::new(10).unwrap()))
        .spawn(move || {
            let prev = worker_counter.fetch_add(4, Ordering::AcqRel);
            assert_eq!(prev, 0x0000_0000_ffff_fffe);
            thread::sleep(Duration::from_millis(20));
            worker_counter.fetch_add(1, Ordering::AcqRel)
        })
        .expect("failed to spawn RV32 worker thread");

    let before_last = worker.join().expect("RV32 worker thread panicked");
    assert_eq!(before_last, 0x0000_0001_0000_0002);
    assert_eq!(counter.load(Ordering::Acquire), 0x0000_0001_0000_0003);

    // 3. Verify RT scheduling policy update and query.
    let original_policy = current_policy().expect("failed to query current scheduling policy");
    let rr = SchedulePolicy::round_robin(RtPriority::new(5).unwrap());
    set_current_policy(rr).expect("failed to switch current thread to RT RR policy");
    assert_eq!(current_policy().expect("failed to re-read RT policy"), rr);
    set_current_policy(original_policy).expect("failed to restore original scheduling policy");

    #[cfg(feature = "fp-simd")]
    run_fpu_smoke();

    #[cfg(feature = "smp")]
    run_smp_smoke();

    #[cfg(all(feature = "esp32p4", target_arch = "riscv32"))]
    run_esp32p4_phase5_smoke();

    println!("allocator=TLSF");
    println!("RV32_TLSF_SMOKE_OK");
    ax_std::process::exit(0);
}

#[cfg(feature = "smp")]
fn run_smp_smoke() {
    #[cfg(target_arch = "riscv32")]
    use core::sync::atomic::AtomicU32;

    use ax_std::sync::Mutex;

    const THREADS: usize = 4;
    const ITERS: u64 = 250;

    let shared_atomic = Arc::new(AtomicU64::new(0xffff_ffe0));
    let shared_mutex = Arc::new(Mutex::new(0u32));
    #[cfg(target_arch = "riscv32")]
    let seen_harts = Arc::new(AtomicU32::new(0));
    let mut handles = Vec::with_capacity(THREADS);

    for _ in 0..THREADS {
        let a = Arc::clone(&shared_atomic);
        let m = Arc::clone(&shared_mutex);
        #[cfg(target_arch = "riscv32")]
        let h = Arc::clone(&seen_harts);
        handles.push(thread::spawn(move || {
            for step in 0..ITERS {
                #[cfg(target_arch = "riscv32")]
                {
                    let hart: usize;
                    // SAFETY: Running in M-mode on RV32; reading `mhartid` is side-effect free.
                    unsafe {
                        core::arch::asm!("csrr {}, mhartid", out(reg) hart, options(nomem, nostack))
                    };
                    h.fetch_or(1u32 << (hart & 31), Ordering::Relaxed);
                }
                a.fetch_add(1, Ordering::AcqRel);
                {
                    let mut guard = m.lock();
                    *guard += 1;
                }
                if step % 50 == 0 {
                    thread::sleep(Duration::from_millis(2));
                } else {
                    thread::yield_now();
                }
            }
        }));
    }

    for handle in handles {
        handle.join().expect("SMP worker thread panicked");
    }

    let expected_atomic = 0xffff_ffe0u64 + (THREADS as u64) * ITERS;
    assert_eq!(shared_atomic.load(Ordering::Acquire), expected_atomic);
    assert_eq!(*shared_mutex.lock(), (THREADS as u32) * (ITERS as u32));
    #[cfg(target_arch = "riscv32")]
    {
        let mask = seen_harts.load(Ordering::Acquire);
        println!("RV32_SMP_HARTS_MASK={mask:#x}");
        assert_eq!(
            mask, 0x3,
            "expected SMP workers to execute on both HP Core 0 and HP Core 1"
        );
    }
    println!("RV32_SMP_SMOKE_OK");
}

#[cfg(feature = "fp-simd")]
fn run_fpu_smoke() {
    use core::hint::black_box;

    const WORKERS: usize = 4;
    const STEPS: usize = 200;

    fn compute_expected(seed: f32) -> f32 {
        let mut acc = seed;
        let step = 0.125f32 * (seed + 1.0f32);
        for i in 0..STEPS {
            let factor = if (i & 1) == 0 { 1.0005f32 } else { 0.9995f32 };
            acc = acc * factor + step;
        }
        acc
    }

    let mut handles = Vec::with_capacity(WORKERS);
    for id in 0..WORKERS {
        let seed = (id as f32) * 3.25f32 + 1.5f32;
        let expected = compute_expected(seed);
        handles.push(thread::spawn(move || {
            let mut acc = black_box(seed);
            let step = black_box(0.125f32 * (seed + 1.0f32));
            for i in 0..STEPS {
                let factor = black_box(if (i & 1) == 0 { 1.0005f32 } else { 0.9995f32 });
                acc = black_box(acc * factor + step);
                if i % 40 == 0 {
                    thread::sleep(Duration::from_millis(2));
                } else {
                    thread::yield_now();
                }
            }
            assert_eq!(
                acc.to_bits(),
                expected.to_bits(),
                "FPU register state corrupted across context switches for worker {id}"
            );
        }));
    }

    for handle in handles {
        handle.join().expect("RV32 FPU worker thread panicked");
    }
    println!("RV32_FPU_SMOKE_OK");
}

#[cfg(all(feature = "esp32p4", target_arch = "riscv32"))]
fn run_esp32p4_phase5_smoke() {
    // 1. Verify chip revision and 400 MHz (rev3+) / 360 MHz (rev<3) CPLL clock upscale.
    let rev = somehal::arch::chip_revision();
    let measured_mhz = somehal::arch::measure_cpu_freq_mhz();
    let expected_mhz = rev.rated_cpll_mhz();
    println!(
        "RV32_CHIP_REV={}.{} RV32_CPU_FREQ_MHZ={measured_mhz}",
        rev.major, rev.minor
    );
    assert!(
        measured_mhz + 15 >= expected_mhz && measured_mhz <= expected_mhz + 15,
        "unexpected ESP32-P4 CPU frequency: {measured_mhz} MHz (expected ~{expected_mhz} MHz)"
    );

    // 2. Verify nommu hardware non-cacheable DMA alias + cache flush/invalidate round-trip.
    let page = axklib::klib::dma_alloc_pages(u32::MAX as u64, 1, 4096)
        .expect("allocate 4 KiB DMA test page");
    let cached_ptr = page.as_ptr().cast::<u32>();
    // SAFETY: `page` is a freshly allocated exclusive 4 KiB page.
    unsafe {
        cached_ptr.write_volatile(0xCAFE_BABE);
        cached_ptr.add(1).write_volatile(0x1234_5678);
    }

    let alias = match axklib::mem::map_dma_coherent_uncached(page, 4096) {
        axklib::DmaCoherentMappingOutcome::Mapped(ptr) => ptr,
        other => panic!("expected hardware uncached DMA alias, got {other:?}"),
    };
    assert_eq!(
        alias.as_ptr() as usize,
        page.as_ptr() as usize + 0x4000_0000,
        "uncached DMA alias must apply ESP32-P4 +0x4000_0000 offset"
    );
    assert_eq!(
        axklib::mem::virt_to_phys(axklib::VirtAddr::from_usize(alias.as_ptr() as usize)),
        axklib::mem::virt_to_phys(axklib::VirtAddr::from_usize(page.as_ptr() as usize)),
        "virt_to_phys must translate uncached alias back to cached physical address"
    );

    let uncached_ptr = alias.as_ptr().cast::<u32>();
    // SAFETY: `alias` maps the same exclusive 4 KiB page through ESP32-P4's non-cacheable window.
    unsafe {
        assert_eq!(uncached_ptr.read_volatile(), 0xCAFE_BABE);
        assert_eq!(uncached_ptr.add(1).read_volatile(), 0x1234_5678);
        uncached_ptr.write_volatile(0xDEAD_BEEF);
        uncached_ptr.add(1).write_volatile(0xA5A5_5A5A);
    }
    axklib::mem::unmap_dma_coherent(alias, 4096).expect("unmap coherent DMA alias");
    // SAFETY: After unmapping, the cached view must see the uncached writes via D-cache invalidation.
    unsafe {
        assert_eq!(cached_ptr.read_volatile(), 0xDEAD_BEEF);
        assert_eq!(cached_ptr.add(1).read_volatile(), 0xA5A5_5A5A);
    }
    axklib::klib::dma_dealloc_pages(page, 1);
    println!("RV32_DMA_ALIAS_OK");

    // 3. Verify ASSIST_DEBUG hardware stack-pointer spill detector without raising a fatal trap.
    let (spill_raw, spill_pc) = {
        let prev_mstatus: usize;
        let core_id: usize;
        let cur_sp: usize;
        // SAFETY: Brief local IRQ-masked window on the current M-mode hart to
        // keep SP stable on one core while exercising ASSIST_DEBUG status capture.
        unsafe {
            core::arch::asm!(
                "csrrci {mstatus}, mstatus, 8",
                "csrr {hart}, mhartid",
                "mv {sp_out}, sp",
                mstatus = out(reg) prev_mstatus,
                hart = out(reg) core_id,
                sp_out = out(reg) cur_sp,
                options(nomem, nostack),
            );
        }
        somehal::arch::enable_stack_guard(core_id, cur_sp + 64, cur_sp + 128, false);
        // SAFETY: Symmetric 16-byte SP adjustment triggers SP_SPILL_MIN without modifying memory.
        unsafe {
            core::arch::asm!("addi sp, sp, -16", "nop", "addi sp, sp, 16", options(nomem),);
        }
        let raw = somehal::arch::stack_guard_raw_status(core_id);
        let pc = somehal::arch::stack_guard_pc(core_id);
        somehal::arch::disable_stack_guard(core_id);
        // SAFETY: Restore previous local interrupt enable bit (`MIE`, bit 3).
        unsafe {
            if (prev_mstatus & 0x8) != 0 {
                core::arch::asm!("csrsi mstatus, 8", options(nomem, nostack));
            }
        }
        (raw, pc)
    };
    assert_ne!(
        spill_raw & (1 << 8),
        0,
        "ASSIST_DEBUG failed to latch SP_SPILL_MIN (raw={spill_raw:#x})"
    );
    assert_ne!(
        spill_pc, 0,
        "ASSIST_DEBUG failed to capture offending SP_PC"
    );
    println!("RV32_STACK_GUARD_OK");

    // 4. Verify external PSRAM capacity, bandwidth mapping, and 2 MiB heap allocation when enabled.
    if let Some(info) = somehal::arch::psram_info() {
        let mb = info.size_bytes / (1024 * 1024);
        println!(
            "RV32_PSRAM_MB={mb} RV32_PSRAM_MHZ={} RV32_PSRAM_DQS=phase{}_dl{}_{}",
            info.freq_mhz, info.dqs_phase, info.delayline.0, info.delayline.1
        );
        assert!(
            info.size_bytes >= 16 * 1024 * 1024,
            "expected at least 16 MiB PSRAM, got {} bytes",
            info.size_bytes
        );

        // Allocate a 2 MiB vector (exceeds 444 KiB HP SRAM, proving PSRAM backs TLSF).
        const WORDS: usize = 512 * 1024;
        let mut big = Vec::with_capacity(WORDS);
        for i in 0..WORDS {
            big.push((i as u32).wrapping_mul(0x9e37_79b9) ^ 0x55aa_33cc);
        }
        let base_addr = big.as_ptr() as usize;
        assert!(
            (0x4800_0000..0x4C00_0000).contains(&base_addr),
            "expected 2 MiB allocation in PSRAM window, got {base_addr:#x}"
        );
        for step in (0..WORDS).step_by(257) {
            let expected = (step as u32).wrapping_mul(0x9e37_79b9) ^ 0x55aa_33cc;
            assert_eq!(big[step], expected, "PSRAM data mismatch at word {step}");
        }
        drop(big);
        println!("RV32_PSRAM_SMOKE_OK");
    }
}
