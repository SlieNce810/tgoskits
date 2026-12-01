use core::sync::atomic::Ordering;

use kernutil::atomic::{AtomicI64, AtomicU64};

#[test]
fn atomic_u64_preserves_core_update_semantics() {
    let value = AtomicU64::new(4);
    assert_eq!(value.load(Ordering::Acquire), 4);
    assert_eq!(value.fetch_add(3, Ordering::AcqRel), 4);
    assert_eq!(value.load(Ordering::Relaxed), 7);
    assert_eq!(value.fetch_max(9, Ordering::AcqRel), 7);
    assert_eq!(value.fetch_min(8, Ordering::AcqRel), 9);
    assert_eq!(value.swap(12, Ordering::AcqRel), 8);
    assert_eq!(
        value.compare_exchange(12, 13, Ordering::AcqRel, Ordering::Acquire),
        Ok(12)
    );
    assert_eq!(
        value.try_update(Ordering::AcqRel, Ordering::Acquire, |current| {
            Some(current + 1)
        }),
        Ok(13)
    );
    assert_eq!(value.load(Ordering::Acquire), 14);
    assert_eq!(
        value.try_update(Ordering::AcqRel, Ordering::Acquire, |_| None),
        Err(14)
    );
}

#[test]
fn atomic_i64_uses_signed_extrema_and_bitwise_updates() {
    let value = AtomicI64::new(-2);
    assert_eq!(value.fetch_max(-5, Ordering::AcqRel), -2);
    assert_eq!(value.fetch_min(-5, Ordering::AcqRel), -2);
    assert_eq!(value.load(Ordering::Acquire), -5);
    assert_eq!(value.fetch_or(0b11, Ordering::AcqRel), -5);
    assert_eq!(value.fetch_and(-2, Ordering::AcqRel), -5);
    assert_eq!(value.load(Ordering::Acquire), -6);
}
