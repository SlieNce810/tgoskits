//! Real-time scheduling facade for ArceOS applications.

pub use ax_api::task::{
    AxDeadlineFlags as DeadlineFlags, AxDeadlinePolicy as DeadlinePolicy, AxFairMode as FairMode,
    AxNice as Nice, AxRtPriority as RtPriority, AxSchedulePolicy as SchedulePolicy,
};

use crate::{StdError, StdResult};

/// Sets the complete policy of the calling thread.
pub fn set_current_policy(policy: SchedulePolicy) -> StdResult {
    ax_api::task::ax_set_current_policy(policy).map_err(StdError::from)
}

/// Returns the complete policy of the calling thread.
pub fn current_policy() -> StdResult<SchedulePolicy> {
    ax_api::task::ax_current_policy().map_err(StdError::from)
}

/// Updates the priority of a FIFO or round-robin calling thread.
pub fn set_current_rt_priority(priority: RtPriority) -> StdResult {
    let policy = current_policy()?;
    let policy = match policy {
        SchedulePolicy::Fifo { .. } => SchedulePolicy::fifo(priority),
        SchedulePolicy::RoundRobin { quantum_ns, .. } => {
            SchedulePolicy::round_robin_with_quantum(priority, quantum_ns)
                .map_err(|_| StdError::Api(ax_api::ApiError::InvalidInput))?
        }
        SchedulePolicy::Fair { .. } | SchedulePolicy::Deadline(_) | SchedulePolicy::KernelStop => {
            return Err(StdError::Api(ax_api::ApiError::OperationNotSupported));
        }
    };
    set_current_policy(policy)
}

/// Updates a thread's complete base policy.
pub fn set_thread_policy<T>(
    handle: &crate::thread::JoinHandle<T>,
    policy: SchedulePolicy,
) -> StdResult {
    ax_api::task::ax_set_task_policy(handle.api_handle(), policy).map_err(StdError::from)
}

/// Returns a thread's complete base policy.
pub fn thread_policy<T>(handle: &crate::thread::JoinHandle<T>) -> SchedulePolicy {
    ax_api::task::ax_task_policy(handle.api_handle())
}

/// Converts a FreeRTOS priority number to the ArceOS POSIX real-time range.
///
/// `max_priorities` is the number of valid FreeRTOS levels. The conversion is
/// explicit and preserves order: level zero maps to priority one.
pub fn rt_priority_from_freertos(priority: u8, max_priorities: u8) -> StdResult<RtPriority> {
    if !(1..=99).contains(&max_priorities) || priority >= max_priorities {
        return Err(StdError::Api(ax_api::ApiError::InvalidInput));
    }
    RtPriority::new(priority.saturating_add(1))
        .map_err(|_| StdError::Api(ax_api::ApiError::InvalidInput))
}

/// Converts an ArceOS POSIX real-time priority into a FreeRTOS level.
pub fn freertos_priority_from_rt(priority: RtPriority, max_priorities: u8) -> StdResult<u8> {
    if !(1..=99).contains(&max_priorities) || priority.get() > max_priorities {
        return Err(StdError::Api(ax_api::ApiError::InvalidInput));
    }
    Ok(priority.get() - 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn freertos_mapping_is_monotonic_and_bounded() {
        let low = rt_priority_from_freertos(0, 8).unwrap();
        let high = rt_priority_from_freertos(7, 8).unwrap();
        assert_eq!(low.get(), 1);
        assert_eq!(high.get(), 8);
        assert!(low < high);
        assert_eq!(freertos_priority_from_rt(high, 8).unwrap(), 7);
    }

    #[test]
    fn freertos_mapping_rejects_invalid_ranges() {
        assert!(rt_priority_from_freertos(0, 0).is_err());
        assert!(rt_priority_from_freertos(99, 99).is_err());
        assert!(rt_priority_from_freertos(0, 100).is_err());
        assert!(freertos_priority_from_rt(RtPriority::new(9).unwrap(), 8).is_err());
    }
}
