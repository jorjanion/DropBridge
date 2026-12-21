use crate::config::AppConfig;
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const DEFAULT_PAIRING_TTL: Duration = Duration::from_secs(10 * 60);
pub const DEFAULT_MAX_TRACKED_IPS: usize = 1024;

/// Constant-time string equality check to mitigate timing side-channel attacks.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let a_bytes = a.as_bytes();
    let b_bytes = b.as_bytes();
    if a_bytes.len() != b_bytes.len() {
        return false;
    }

    let mut diff = 0u8;
    for (lhs, rhs) in a_bytes.iter().zip(b_bytes.iter()) {
        diff |= lhs ^ rhs;
    }
    std::hint::black_box(diff) == 0
}

#[derive(Debug, Clone)]
struct ActivePairingToken {
    token: String,
    expires_at: Instant,
}

/// Manages single-use, short-lived pairing tokens stored only in memory.
pub struct PairingManager {
    active: Mutex<Option<ActivePairingToken>>,
    ttl: Duration,
}

impl Default for PairingManager {
    fn default() -> Self {
        Self::new()
    }
}

impl PairingManager {
    pub fn new() -> Self {
        Self::with_ttl(DEFAULT_PAIRING_TTL)
    }

    pub fn with_ttl(ttl: Duration) -> Self {
        let initial = ActivePairingToken {
            token: AppConfig::generate_token(),
            expires_at: Instant::now() + ttl,
        };
        Self {
            active: Mutex::new(Some(initial)),
            ttl,
        }
    }

    fn mint_locked(&self, guard: &mut Option<ActivePairingToken>) -> String {
        let token = AppConfig::generate_token();
        *guard = Some(ActivePairingToken {
            token: token.clone(),
            expires_at: Instant::now() + self.ttl,
        });
        token
    }

    /// Returns the active pairing token, minting a fresh one if missing or expired.
    pub fn current_token(&self) -> String {
        let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        if let Some(ref current) = *guard
            && now < current.expires_at
        {
            return current.token.clone();
        }
        self.mint_locked(&mut guard)
    }

    /// Checks whether a pairing token is currently valid without consuming it.
    pub fn is_valid(&self, candidate: &str) -> bool {
        if candidate.is_empty() {
            return false;
        }
        let guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        match *guard {
            Some(ref current) if now < current.expires_at => {
                constant_time_eq(candidate, &current.token)
            }
            _ => false,
        }
    }

    /// Atomically validates and consumes a pairing token (single-use burn after redemption).
    pub fn redeem(&self, candidate: &str) -> bool {
        let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let Some(ref current) = *guard else {
            return false;
        };

        if now >= current.expires_at {
            *guard = None;
            return false;
        }

        if !candidate.is_empty() && constant_time_eq(candidate, &current.token) {
            *guard = None;
            return true;
        }

        false
    }

    /// Immediately invalidates any existing pairing token and generates a fresh one.
    pub fn rotate(&self) -> String {
        let mut guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        self.mint_locked(&mut guard)
    }

    /// Returns true if no pairing token is active or if the current one has expired.
    pub fn is_expired_or_empty(&self) -> bool {
        let guard = self.active.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        match *guard {
            Some(ref current) => now >= current.expires_at,
            None => true,
        }
    }
}

/// Sliding-window in-memory rate limiter for failed authentication attempts, scoped per client IP.
pub struct AuthRateLimiter {
    failures: Mutex<HashMap<IpAddr, VecDeque<Instant>>>,
    max_failures: usize,
    window: Duration,
    max_tracked_ips: usize,
}

impl Default for AuthRateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl AuthRateLimiter {
    pub fn new() -> Self {
        Self::with_limits(15, Duration::from_secs(60))
    }

    pub fn with_limits(max_failures: usize, window: Duration) -> Self {
        Self::with_limits_and_cap(max_failures, window, DEFAULT_MAX_TRACKED_IPS)
    }

    pub fn with_limits_and_cap(
        max_failures: usize,
        window: Duration,
        max_tracked_ips: usize,
    ) -> Self {
        Self {
            failures: Mutex::new(HashMap::new()),
            max_failures,
            window,
            max_tracked_ips: max_tracked_ips.max(1),
        }
    }

    fn prune_queue(failures: &mut VecDeque<Instant>, now: Instant, window: Duration) {
        while let Some(&front) = failures.front() {
            if now.saturating_duration_since(front) >= window {
                failures.pop_front();
            } else {
                break;
            }
        }
    }

    fn prune_all_locked(
        map: &mut HashMap<IpAddr, VecDeque<Instant>>,
        now: Instant,
        window: Duration,
    ) {
        map.retain(|_, queue| {
            Self::prune_queue(queue, now, window);
            !queue.is_empty()
        });
    }

    /// Returns true when the given client IP is below the failure threshold in the current window.
    pub fn check_allowed_ip(&self, ip: IpAddr) -> bool {
        let mut guard = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        let Some(queue) = guard.get_mut(&ip) else {
            return true;
        };
        Self::prune_queue(queue, now, self.window);
        if queue.is_empty() {
            guard.remove(&ip);
            return true;
        }
        queue.len() < self.max_failures
    }

    /// Records a failed attempt for the given client IP in the current window.
    pub fn record_failure_ip(&self, ip: IpAddr) {
        let mut guard = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();

        if !guard.contains_key(&ip) && guard.len() >= self.max_tracked_ips {
            Self::prune_all_locked(&mut guard, now, self.window);
            while guard.len() >= self.max_tracked_ips {
                let oldest_ip = guard
                    .iter()
                    .min_by_key(|(_, queue)| queue.back().copied())
                    .map(|(k, _)| *k);
                if let Some(evict_ip) = oldest_ip {
                    guard.remove(&evict_ip);
                } else {
                    break;
                }
            }
        }

        let queue = guard.entry(ip).or_default();
        Self::prune_queue(queue, now, self.window);
        queue.push_back(now);
    }

    /// Returns true when localhost is below the failure threshold in the current window.
    pub fn check_allowed(&self) -> bool {
        self.check_allowed_ip(IpAddr::V4(Ipv4Addr::LOCALHOST))
    }

    /// Records a failed attempt for localhost in the current window.
    pub fn record_failure(&self) {
        self.record_failure_ip(IpAddr::V4(Ipv4Addr::LOCALHOST));
    }

    #[cfg(test)]
    fn tracked_ip_count(&self) -> usize {
        let guard = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        guard.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_constant_time_eq() {
        assert!(constant_time_eq("abcdef123456", "abcdef123456"));
        assert!(!constant_time_eq("abcdef123456", "abcdef123457"));
        assert!(!constant_time_eq("abcdef", "abcdefg"));
        assert!(constant_time_eq("", ""));
        assert!(!constant_time_eq("", "a"));
    }

    #[test]
    fn test_pairing_manager_single_use_and_rotation() {
        let mgr = PairingManager::new();
        let token = mgr.current_token();
        assert_eq!(token.len(), 64);

        // is_valid does not consume
        assert!(mgr.is_valid(&token));
        assert!(mgr.is_valid(&token));
        assert!(!mgr.is_expired_or_empty());

        // Wrong token does not burn the active token
        assert!(!mgr.redeem("wrong-token"));
        assert!(mgr.is_valid(&token));

        // First redeem succeeds and burns token immediately
        assert!(mgr.redeem(&token));
        assert!(!mgr.is_valid(&token));
        assert!(!mgr.redeem(&token));
        assert!(mgr.is_expired_or_empty());

        // current_token mints a fresh token after burn
        let next = mgr.current_token();
        assert_ne!(next, token);
        assert!(mgr.is_valid(&next));

        // rotate invalidates previous token and activates a new one
        let rotated = mgr.rotate();
        assert_ne!(rotated, next);
        assert!(!mgr.is_valid(&next));
        assert!(!mgr.redeem(&next));
        assert!(mgr.is_valid(&rotated));
    }

    #[test]
    fn test_pairing_manager_expires_after_ttl() {
        let mgr = PairingManager::with_ttl(Duration::from_millis(20));
        let token = mgr.current_token();
        assert!(mgr.is_valid(&token));

        std::thread::sleep(Duration::from_millis(40));

        assert!(mgr.is_expired_or_empty());
        assert!(!mgr.is_valid(&token));
        assert!(!mgr.redeem(&token));

        let fresh = mgr.current_token();
        assert_ne!(fresh, token);
        assert!(mgr.is_valid(&fresh));
    }

    #[test]
    fn test_auth_rate_limiter_blocks_and_recovers() {
        let limiter = AuthRateLimiter::with_limits(3, Duration::from_millis(30));
        assert!(limiter.check_allowed());
        limiter.record_failure();
        limiter.record_failure();
        assert!(limiter.check_allowed());
        limiter.record_failure();
        assert!(!limiter.check_allowed());

        std::thread::sleep(Duration::from_millis(45));
        assert!(limiter.check_allowed());
    }

    #[test]
    fn test_auth_rate_limiter_scopes_per_ip() {
        let limiter = AuthRateLimiter::with_limits(2, Duration::from_secs(60));
        let ip_a = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 10));
        let ip_b = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 20));

        assert!(limiter.check_allowed_ip(ip_a));
        assert!(limiter.check_allowed_ip(ip_b));

        limiter.record_failure_ip(ip_a);
        limiter.record_failure_ip(ip_a);

        assert!(!limiter.check_allowed_ip(ip_a));
        assert!(limiter.check_allowed_ip(ip_b));
    }

    #[test]
    fn test_auth_rate_limiter_caps_tracked_ips() {
        let limiter = AuthRateLimiter::with_limits_and_cap(3, Duration::from_secs(60), 2);
        let ip_1 = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1));
        let ip_2 = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2));
        let ip_3 = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 3));

        limiter.record_failure_ip(ip_1);
        limiter.record_failure_ip(ip_2);
        assert_eq!(limiter.tracked_ip_count(), 2);

        limiter.record_failure_ip(ip_3);
        assert_eq!(limiter.tracked_ip_count(), 2);
    }
}
