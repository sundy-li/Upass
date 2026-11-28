use std::fs::{DirBuilder, OpenOptions};

// On Windows these inherit the user's application-data directory ACL.
pub fn dir() -> DirBuilder {
    #[allow(unused_mut)]
    let mut b = DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b
}
pub fn file() -> OpenOptions {
    #[allow(unused_mut)]
    let mut b = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        b.mode(0o600);
    }
    b
}
