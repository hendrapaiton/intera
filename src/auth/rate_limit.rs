//! Rate-limit login per (IP, email): maksimal 5 kegagalan dalam 15 menit
//! (in-memory, single instance — cukup untuk MVP).

use std::collections::{HashMap, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const WINDOW: Duration = Duration::from_secs(15 * 60);
const MAX_FAILURES: usize = 5;

pub struct LoginRateLimiter {
    failures: Mutex<HashMap<(String, String), VecDeque<Instant>>>,
}

impl Default for LoginRateLimiter {
    fn default() -> Self {
        Self::new()
    }
}

impl LoginRateLimiter {
    pub fn new() -> Self {
        Self {
            failures: Mutex::new(HashMap::new()),
        }
    }

    fn key(ip: &str, email: &str) -> (String, String) {
        (ip.to_string(), email.trim().to_lowercase())
    }

    fn prune(queue: &mut VecDeque<Instant>, now: Instant) {
        while let Some(front) = queue.front() {
            if now.duration_since(*front) >= WINDOW {
                queue.pop_front();
            } else {
                break;
            }
        }
    }

    /// `false` = upaya login harus diblokir (429).
    pub fn check(&self, ip: &str, email: &str) -> bool {
        let now = Instant::now();
        let mut map = self.failures.lock().expect("lock rate limiter");
        let Some(queue) = map.get_mut(&Self::key(ip, email)) else {
            return true;
        };
        Self::prune(queue, now);
        queue.len() < MAX_FAILURES
    }

    pub fn record_failure(&self, ip: &str, email: &str) {
        let now = Instant::now();
        let mut map = self.failures.lock().expect("lock rate limiter");
        let queue = map.entry(Self::key(ip, email)).or_default();
        Self::prune(queue, now);
        queue.push_back(now);
    }

    pub fn record_success(&self, ip: &str, email: &str) {
        let mut map = self.failures.lock().expect("lock rate limiter");
        map.remove(&Self::key(ip, email));
    }
}
