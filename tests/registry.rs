//! Integration tests exercising the public `agent_lock` API end-to-end,
//! the way a downstream crate would use it.

use agent_lock::{LockConflict, LockRegistry};

#[test]
fn typical_worker_handoff() {
    let mut reg = LockRegistry::new();

    // First worker takes the job.
    assert!(reg.try_acquire("job-42", "worker-1").is_ok());
    assert!(reg.is_locked("job-42"));
    assert_eq!(reg.owner("job-42"), Some("worker-1"));

    // A second worker is refused and learns who holds it.
    let err = reg.try_acquire("job-42", "worker-2").unwrap_err();
    assert_eq!(err.key, "job-42");
    assert_eq!(err.held_by.as_deref(), Some("worker-1"));

    // After release, the next worker gets through.
    reg.release("job-42");
    assert!(!reg.is_locked("job-42"));
    assert!(reg.try_acquire("job-42", "worker-2").is_ok());
}

#[test]
fn distinct_keys_are_independent() {
    let mut reg = LockRegistry::new();
    reg.try_acquire("a", "x").unwrap();
    reg.try_acquire("b", "y").unwrap();
    reg.try_acquire("c", "z").unwrap();

    assert_eq!(reg.held_count(), 3);

    let mut keys = reg.held_keys();
    keys.sort_unstable();
    assert_eq!(keys, vec!["a", "b", "c"]);

    reg.release_all();
    assert_eq!(reg.held_count(), 0);
    assert!(reg.held_keys().is_empty());
}

#[test]
fn force_acquire_steals_and_reports_prev_owner() {
    let mut reg = LockRegistry::new();
    reg.try_acquire("k", "alice").unwrap();

    let prev = reg.force_acquire("k", "bob");
    assert_eq!(prev.as_deref(), Some("alice"));
    assert_eq!(reg.owner("k"), Some("bob"));

    // Force-acquiring a free key returns None for the previous owner.
    let prev_free = reg.force_acquire("fresh", "carol");
    assert_eq!(prev_free, None);
    assert_eq!(reg.owner("fresh"), Some("carol"));
}

#[test]
fn anon_locks_behave_like_owned_for_mutual_exclusion() {
    let mut reg = LockRegistry::new();
    assert!(reg.try_acquire_anon("k").is_ok());
    assert!(reg.is_locked("k"));
    assert_eq!(reg.owner("k"), None);

    // Still mutually exclusive, even without an owner tag.
    assert!(reg.try_acquire_anon("k").is_err());
    assert!(reg.try_acquire("k", "someone").is_err());
}

#[test]
fn try_release_distinguishes_held_from_free() {
    let mut reg = LockRegistry::new();
    reg.try_acquire("k", "a").unwrap();

    assert!(reg.try_release("k"));
    assert!(!reg.try_release("k"));
    assert!(!reg.is_locked("k"));
}

#[test]
fn release_owned_returns_previous_owner() {
    let mut reg = LockRegistry::new();
    reg.try_acquire("k", "alice").unwrap();
    assert_eq!(reg.release_owned("k").as_deref(), Some("alice"));
    assert_eq!(reg.release_owned("k"), None);
}

#[test]
fn lock_conflict_is_usable_as_std_error() {
    fn acquire_or_fail(
        reg: &mut LockRegistry,
        key: &str,
        owner: &str,
    ) -> Result<(), Box<dyn std::error::Error>> {
        reg.try_acquire(key, owner)?;
        Ok(())
    }

    let mut reg = LockRegistry::new();
    acquire_or_fail(&mut reg, "k", "first").unwrap();
    let err = acquire_or_fail(&mut reg, "k", "second").unwrap_err();
    assert!(err.to_string().contains("'k'"));
}

#[test]
fn conflict_display_formats() {
    let owned = LockConflict {
        key: "k".into(),
        held_by: Some("alice".into()),
    };
    assert_eq!(owned.to_string(), "lock 'k' held by 'alice'");

    let anon = LockConflict {
        key: "k".into(),
        held_by: None,
    };
    assert_eq!(anon.to_string(), "lock 'k' is held");
}
