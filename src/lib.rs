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
    pub fn new() -> Self { Self::default() }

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
        self.locks.insert(key, LockEntry { owner: Some(owner.into()), acquire_count: 1 });
        Ok(())
    }

    /// Try to acquire without an owner tag.
    pub fn try_acquire_anon(&mut self, key: impl Into<String>) -> Result<(), LockConflict> {
        let key = key.into();
        if self.locks.contains_key(&key) {
            let held_by = self.locks[&key].owner.clone();
            return Err(LockConflict { key, held_by });
        }
        self.locks.insert(key, LockEntry { owner: None, acquire_count: 1 });
        Ok(())
    }

    /// Release the lock for `key`. No-op if not held.
    pub fn release(&mut self, key: &str) {
        self.locks.remove(key);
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
    pub fn held_count(&self) -> usize { self.locks.len() }

    /// Release all locks.
    pub fn release_all(&mut self) { self.locks.clear(); }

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
        self.locks.insert(key, LockEntry { owner: Some(owner.into()), acquire_count: 1 });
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
        let c = LockConflict { key: "k".into(), held_by: Some("alice".into()) };
        assert!(c.to_string().contains("alice"));
    }
}
