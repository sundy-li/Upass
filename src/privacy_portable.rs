//! Limit unlocked sessions to five minutes. App::lifecycle also locks on background.
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
thread_local! {static START: Cell<Instant> = Cell::new(Instant::now());}
pub fn start() {
    touch()
}
pub fn touch() {
    START.set(Instant::now())
}
pub fn expired() -> bool {
    START.get().elapsed() >= Duration::from_secs(300)
}
pub fn clear() {}
// Do not publish secrets to a clipboard we cannot reliably expire.
pub fn copy(_: &str) -> bool {
    false
}
