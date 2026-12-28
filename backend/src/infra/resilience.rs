use std::sync::{
    Mutex,
    atomic::{AtomicU8, AtomicU32, Ordering},
};
use std::time::{Duration, Instant};

const STATE_CLOSED: u8 = 0;
const STATE_OPEN: u8 = 1;
const STATE_HALF_OPEN: u8 = 2;

/// Lightweight lock-free/low-contention Circuit Breaker for external infra
/// (Kafka, S3, SMTP, Redis) to fail fast when a dependency is degraded.
#[derive(Debug)]
pub struct CircuitBreaker {
    name: &'static str,
    state: AtomicU8,
    consecutive_failures: AtomicU32,
    failure_threshold: u32,
    recovery_timeout: Duration,
    opened_at: Mutex<Option<Instant>>,
}

impl CircuitBreaker {
    pub fn new(name: &'static str, failure_threshold: u32, recovery_timeout: Duration) -> Self {
        Self {
            name,
            state: AtomicU8::new(STATE_CLOSED),
            consecutive_failures: AtomicU32::new(0),
            failure_threshold: failure_threshold.max(1),
            recovery_timeout,
            opened_at: Mutex::new(None),
        }
    }

    pub fn name(&self) -> &'static str {
        self.name
    }

    pub fn state_label(&self) -> &'static str {
        match self.state.load(Ordering::Acquire) {
            STATE_OPEN => "open",
            STATE_HALF_OPEN => "half_open",
            _ => "closed",
        }
    }

    /// Returns `true` if a request is permitted to execute.
    /// Transitions `Open -> HalfOpen` once `recovery_timeout` has elapsed.
    pub fn allow_request(&self) -> bool {
        match self.state.load(Ordering::Acquire) {
            STATE_CLOSED => true,
            STATE_HALF_OPEN => true,
            STATE_OPEN => {
                let elapsed = self
                    .opened_at
                    .lock()
                    .ok()
                    .and_then(|g| *g)
                    .is_some_and(|t| t.elapsed() >= self.recovery_timeout);
                if elapsed {
                    let _ = self.state.compare_exchange(
                        STATE_OPEN,
                        STATE_HALF_OPEN,
                        Ordering::AcqRel,
                        Ordering::Acquire,
                    );
                    true
                } else {
                    false
                }
            }
            _ => true,
        }
    }

    pub fn record_success(&self) {
        self.consecutive_failures.store(0, Ordering::Release);
        self.state.store(STATE_CLOSED, Ordering::Release);
        if let Ok(mut g) = self.opened_at.lock() {
            *g = None;
        }
    }

    pub fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures.load(Ordering::Acquire)
    }

    pub fn failure_threshold(&self) -> u32 {
        self.failure_threshold
    }

    pub fn reset(&self) {
        self.record_success();
    }

    pub fn record_failure(&self) {
        let failures = self.consecutive_failures.fetch_add(1, Ordering::AcqRel) + 1;
        let current = self.state.load(Ordering::Acquire);
        if current == STATE_HALF_OPEN || failures >= self.failure_threshold {
            self.state.store(STATE_OPEN, Ordering::Release);
            if let Ok(mut g) = self.opened_at.lock() {
                *g = Some(Instant::now());
            }
        }
    }
}

/// Computes bounded exponential backoff in seconds for retry attempt `attempt` (1-indexed).
/// Caps at 300 seconds (5 minutes).
pub fn compute_backoff_secs(attempt: i32) -> i64 {
    let exp = attempt.clamp(1, 10) as u32;
    let base = 2i64.saturating_pow(exp);
    base.min(300)
}
