unsafe extern "C" {
    fn up_privacy_start();
    fn up_lock_generation() -> u64;
    fn up_touch();
    fn up_should_lock() -> bool;
    fn up_clear();
    fn up_copy(bytes: *const u8, length: usize) -> bool;
}
pub fn lock_generation() -> u64 {
    unsafe { up_lock_generation() }
}
pub fn start() {
    unsafe { up_privacy_start() }
}
pub fn touch() {
    unsafe { up_touch() }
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
