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
