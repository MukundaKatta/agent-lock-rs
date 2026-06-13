# agent-lock

A cooperative execution lock that prevents concurrent runs of the same agent (or job) on a shared key.

In systems where agent invocations can overlap — webhooks, scheduled triggers, queue workers — a shared lock prevents double-execution. `agent-lock` provides a lightweight, key-based, **in-process** lock registry with optional owner tracking.

## What it does

`LockRegistry` maps string keys to lock entries. Acquiring a key that is already held fails with a `LockConflict` that reports the current owner, so a caller can decide whether to skip, retry, or force its way in. There are no background threads, timers, or external dependencies — it is a plain `HashMap`-backed registry you hold and mutate yourself.

> Note: locking is **in-process only**. It coordinates work within a single running process; it is not a distributed lock and does not survive a restart.

## Installation

Add the crate to your `Cargo.toml`:

```toml
[dependencies]
agent-lock = "0.1"
```

Or from a Git checkout:

```toml
[dependencies]
agent-lock = { git = "https://github.com/MukundaKatta/agent-lock-rs" }
```

## Usage

```rust
use agent_lock::LockRegistry;

let mut reg = LockRegistry::new();

// First worker takes the lock for "job-42".
assert!(reg.try_acquire("job-42", "worker-1").is_ok());

// A second worker is refused while it is held.
let err = reg.try_acquire("job-42", "worker-2").unwrap_err();
assert_eq!(err.held_by.as_deref(), Some("worker-1"));

// Release lets the next worker through.
reg.release("job-42");
assert!(reg.try_acquire("job-42", "worker-2").is_ok());
```

### API overview

| Method | Description |
| --- | --- |
| `try_acquire(key, owner)` | Acquire `key`, tagging it with `owner`. Returns `Err(LockConflict)` if already held. |
| `try_acquire_anon(key)` | Acquire `key` without an owner tag. |
| `force_acquire(key, owner)` | Take the lock even if held; returns the previous owner, if any. |
| `release(key)` | Release the lock for `key`. No-op if not held. |
| `release_all()` | Release every held lock. |
| `is_locked(key)` | Whether the lock is currently held. |
| `owner(key)` | The current owner of `key`, if any. |
| `held_count()` | Number of locks currently held. |
| `held_keys()` | All currently held keys. |

On conflict, `try_acquire` returns a `LockConflict { key, held_by }`, which implements `Display` for human-readable messages such as `lock 'job-42' held by 'worker-1'`.

## Tech stack

- **Language:** Rust (edition 2021)
- **Dependencies:** none (standard library only)
- **License:** MIT

## Building and testing

```sh
cargo build
cargo test
```

## License

Licensed under the [MIT License](https://opensource.org/licenses/MIT).
