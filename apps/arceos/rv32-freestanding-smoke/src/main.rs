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

    println!("allocator=TLSF");
    println!("RV32_TLSF_SMOKE_OK");
    ax_std::process::exit(0);
}
