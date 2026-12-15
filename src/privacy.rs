unsafe extern "C" {
    fn up_privacy_start();
    fn up_lock_generation() -> u64;
    fn up_touch();
    fn up_set_lock_seconds(seconds: u64);
    fn up_should_lock() -> bool;
    fn up_ready_for_touch_id() -> bool;
    fn up_window_presentation() -> u64;
    fn up_clear();
    fn up_copy(bytes: *const u8, length: usize) -> bool;
}
pub fn lock_generation() -> u64 {
    unsafe { up_lock_generation() }
}
pub fn start() {
    unsafe { up_privacy_start() }
}
pub fn set_lock_seconds(seconds: u64) {
    unsafe { up_set_lock_seconds(seconds) }
}
pub fn touch() {
    unsafe { up_touch() }
}
pub fn window_presentation() -> u64 {
    unsafe { up_window_presentation() }
}
pub fn ready_for_touch_id() -> bool {
    unsafe { up_ready_for_touch_id() }
}
pub fn expired() -> bool {
    unsafe { up_should_lock() }
}
pub fn clear() {
    unsafe { up_clear() }
}
pub fn copy(text: &str) -> bool {
    unsafe { up_copy(text.as_ptr(), text.len()) }
}
