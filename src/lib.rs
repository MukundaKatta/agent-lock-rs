/*!
agent-lock: cooperative lock preventing concurrent runs of the same agent.

In systems where multiple agent invocations can overlap (webhooks, scheduled
triggers, queue workers), a shared lock prevents double-execution. This crate
provides a key-based in-process lock registry with optional owner tracking.

```rust
use agent_lock::LockRegistry;

let mut reg = LockRegistry::new();
assert!(reg.try_acquire("job-42", "worker-1").is_ok());
assert!(reg.try_acquire("job-42", "worker-2").is_err());
reg.release("job-42");
assert!(reg.try_acquire("job-42", "worker-2").is_ok());
```
*/

use std::collections::HashMap;

/// Reason a lock acquisition failed.
#[derive(Debug, Clone, PartialEq)]
pub struct LockConflict {
    pub key: String,
    pub held_by: Option<String>,
}

impl std::fmt::Display for LockConflict {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.held_by {
            Some(owner) => write!(f, "lock '{}' held by '{}'", self.key, owner),
            None => write!(f, "lock '{}' is held", self.key),
        }
    }
}

// Implementing `std::error::Error` lets a `LockConflict` propagate through `?`
// and be boxed as `Box<dyn std::error::Error>`, the way callers expect a real
// error type to behave.
impl std::error::Error for LockConflict {}

/// A single lock entry.
#[derive(Debug, Clone)]
pub struct LockEntry {
    pub owner: Option<String>,
    pub acquire_count: u32,
}

/// Key-based cooperative lock registry (in-process).
#[derive(Debug, Default)]
pub struct LockRegistry {
    locks: HashMap<String, LockEntry>,
}

impl LockRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Try to acquire the lock for `key`. Returns Err if already held.
    pub fn try_acquire(
        &mut self,
        key: impl Into<String>,
        owner: impl Into<String>,
    ) -> Result<(), LockConflict> {
        let key = key.into();
        if self.locks.contains_key(&key) {
            let held_by = self.locks[&key].owner.clone();
            return Err(LockConflict { key, held_by });
        }
        self.locks.insert(
            key,
            LockEntry {
                owner: Some(owner.into()),
                acquire_count: 1,
            },
        );
        Ok(())
    }

    /// Try to acquire without an owner tag.
    pub fn try_acquire_anon(&mut self, key: impl Into<String>) -> Result<(), LockConflict> {
        let key = key.into();
        if self.locks.contains_key(&key) {
            let held_by = self.locks[&key].owner.clone();
            return Err(LockConflict { key, held_by });
        }
        self.locks.insert(
            key,
            LockEntry {
                owner: None,
                acquire_count: 1,
            },
        );
        Ok(())
    }

    /// Release the lock for `key`. No-op if not held.
    pub fn release(&mut self, key: &str) {
        self.locks.remove(key);
    }

    /// Release the lock for `key`, returning whether a lock was actually held.
    ///
    /// Unlike [`release`](Self::release), this reports back so a caller can tell
    /// the difference between releasing a held lock and a no-op on a free key.
    ///
    /// ```
    /// use agent_lock::LockRegistry;
    /// let mut reg = LockRegistry::new();
    /// reg.try_acquire("k", "a").unwrap();
    /// assert!(reg.try_release("k"));   // was held
    /// assert!(!reg.try_release("k"));  // already free
    /// ```
    pub fn try_release(&mut self, key: &str) -> bool {
        self.locks.remove(key).is_some()
    }

    /// Release the lock for `key`, returning the previous owner if it was held.
    ///
    /// Returns `None` if the key was not held, or was held without an owner tag
    /// (see [`try_acquire_anon`](Self::try_acquire_anon)).
    pub fn release_owned(&mut self, key: &str) -> Option<String> {
        self.locks.remove(key).and_then(|e| e.owner)
    }

    /// Is the lock currently held?
    pub fn is_locked(&self, key: &str) -> bool {
        self.locks.contains_key(key)
    }

    /// Who holds the lock (if anyone).
    pub fn owner(&self, key: &str) -> Option<&str> {
        self.locks.get(key)?.owner.as_deref()
    }

    /// Number of held locks.
    pub fn held_count(&self) -> usize {
        self.locks.len()
    }

    /// Release all locks.
    pub fn release_all(&mut self) {
        self.locks.clear();
    }

    /// All currently held keys.
    pub fn held_keys(&self) -> Vec<&str> {
        self.locks.keys().map(String::as_str).collect()
    }

    /// Force-acquire: take the lock even if held. Returns previous owner if any.
    pub fn force_acquire(
        &mut self,
        key: impl Into<String>,
        owner: impl Into<String>,
    ) -> Option<String> {
        let key = key.into();
        let prev = self.locks.get(&key).and_then(|e| e.owner.clone());
        self.locks.insert(
            key,
            LockEntry {
                owner: Some(owner.into()),
                acquire_count: 1,
            },
        );
        prev
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acquire_and_release() {
        let mut r = LockRegistry::new();
        assert!(r.try_acquire("k", "a").is_ok());
        r.release("k");
        assert!(r.try_acquire("k", "b").is_ok());
    }

    #[test]
    fn double_acquire_fails() {
        let mut r = LockRegistry::new();
        r.try_acquire("k", "a").unwrap();
        assert!(r.try_acquire("k", "b").is_err());
    }

    #[test]
    fn conflict_has_owner() {
        let mut r = LockRegistry::new();
        r.try_acquire("k", "alice").unwrap();
        let err = r.try_acquire("k", "bob").unwrap_err();
        assert_eq!(err.held_by.as_deref(), Some("alice"));
    }

    #[test]
    fn is_locked() {
        let mut r = LockRegistry::new();
        assert!(!r.is_locked("k"));
        r.try_acquire("k", "x").unwrap();
        assert!(r.is_locked("k"));
    }

    #[test]
    fn owner_returns_holder() {
        let mut r = LockRegistry::new();
        r.try_acquire("k", "bob").unwrap();
        assert_eq!(r.owner("k"), Some("bob"));
    }

    #[test]
    fn held_count() {
        let mut r = LockRegistry::new();
        r.try_acquire("a", "x").unwrap();
        r.try_acquire("b", "x").unwrap();
        assert_eq!(r.held_count(), 2);
    }

    #[test]
    fn release_all() {
        let mut r = LockRegistry::new();
        r.try_acquire("a", "x").unwrap();
        r.try_acquire("b", "y").unwrap();
        r.release_all();
        assert_eq!(r.held_count(), 0);
    }

    #[test]
    fn force_acquire_returns_prev_owner() {
        let mut r = LockRegistry::new();
        r.try_acquire("k", "alice").unwrap();
        let prev = r.force_acquire("k", "bob");
        assert_eq!(prev.as_deref(), Some("alice"));
        assert_eq!(r.owner("k"), Some("bob"));
    }

    #[test]
    fn anon_acquire() {
        let mut r = LockRegistry::new();
        assert!(r.try_acquire_anon("k").is_ok());
        assert!(r.try_acquire_anon("k").is_err());
    }

    #[test]
    fn held_keys_listed() {
        let mut r = LockRegistry::new();
        r.try_acquire("x", "a").unwrap();
        r.try_acquire("y", "b").unwrap();
        let keys = r.held_keys();
        assert_eq!(keys.len(), 2);
    }

    #[test]
    fn release_nonexistent_is_noop() {
        let mut r = LockRegistry::new();
        r.release("no-such-key"); // should not panic
    }

    #[test]
    fn conflict_display() {
        let c = LockConflict {
            key: "k".into(),
            held_by: Some("alice".into()),
        };
        assert!(c.to_string().contains("alice"));
    }

    #[test]
    fn conflict_display_anon() {
        let c = LockConflict {
            key: "k".into(),
            held_by: None,
        };
        let s = c.to_string();
        assert!(s.contains("'k'"));
        assert!(s.contains("is held"));
    }

    #[test]
    fn try_release_reports_state() {
        let mut r = LockRegistry::new();
        r.try_acquire("k", "a").unwrap();
        assert!(r.try_release("k")); // was held
        assert!(!r.try_release("k")); // already free
        assert!(!r.is_locked("k"));
    }

    #[test]
    fn release_owned_returns_owner() {
        let mut r = LockRegistry::new();
        r.try_acquire("k", "alice").unwrap();
        assert_eq!(r.release_owned("k").as_deref(), Some("alice"));
        // Releasing again yields None and is a no-op.
        assert_eq!(r.release_owned("k"), None);
    }

    #[test]
    fn release_owned_anon_lock_has_no_owner() {
        let mut r = LockRegistry::new();
        r.try_acquire_anon("k").unwrap();
        // Lock was held, but had no owner tag.
        assert_eq!(r.release_owned("k"), None);
        assert!(!r.is_locked("k"));
    }

    #[test]
    fn conflict_is_std_error() {
        // Compiles only if LockConflict: std::error::Error, and exercises
        // boxing the way real callers propagate it.
        let mut r = LockRegistry::new();
        r.try_acquire("k", "a").unwrap();
        let err = r.try_acquire("k", "b").unwrap_err();
        let boxed: Box<dyn std::error::Error> = Box::new(err);
        assert!(boxed.to_string().contains("'k'"));
    }

    #[test]
    fn anon_lock_has_no_owner_reported() {
        let mut r = LockRegistry::new();
        r.try_acquire_anon("k").unwrap();
        assert!(r.is_locked("k"));
        assert_eq!(r.owner("k"), None);
        let err = r.try_acquire("k", "later").unwrap_err();
        assert_eq!(err.held_by, None);
    }
}
