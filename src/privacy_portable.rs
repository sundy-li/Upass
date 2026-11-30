//! Timed mode caps the unlocked session; UntilQuit disables this deadline.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
thread_local! {static START: Cell<Instant> = Cell::new(Instant::now());}
thread_local! {static SECONDS: Cell<u64> = const { Cell::new(300) };}
pub fn set_lock_seconds(seconds: u64) {
    SECONDS.set(seconds);
}
pub fn start() {
    touch()
}
pub fn touch() {
    START.set(Instant::now())
}
pub fn expired() -> bool {
    let limit = SECONDS.get();
    limit != 0 && START.get().elapsed() >= Duration::from_secs(limit)
}
pub fn clear() {}
// Do not publish secrets to a clipboard we cannot reliably expire.
pub fn copy(_: &str) -> bool {
    false
}
