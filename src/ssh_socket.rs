//! Peer credentials and private Unix sockets for the native signing agent.
use std::{
    env, fs, io, mem,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt, PermissionsExt},
        io::AsRawFd,
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
};
fn root() -> io::Result<PathBuf> {
    let home = env::var_os("HOME").ok_or(io::ErrorKind::NotFound)?;
    Ok(PathBuf::from(home).join(".upass-ssh"))
}
fn bad() -> io::Error {
    io::ErrorKind::PermissionDenied.into()
}
pub(crate) fn bind_private(
    name: &str,
    lock: &str,
) -> io::Result<(UnixListener, PathBuf, fs::File)> {
    let dir = root()?;
    match fs::DirBuilder::new().mode(0o700).create(&dir) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e),
    }
    let m = dir.symlink_metadata()?;
    if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } || m.permissions().mode() & 0o077 != 0 {
        return Err(bad());
    }
    let socket = dir.join(name);
    // Serialize owners, reclaim only stale sockets in the verified private directory.
    let guard = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(dir.join(lock))?;
    fs2::FileExt::try_lock_exclusive(&guard)?;
    if let Ok(m) = socket.symlink_metadata() {
        if !m.file_type().is_socket() {
            return Err(bad());
        }
        fs::remove_file(&socket)?;
    }
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;
    Ok((listener, socket, guard))
}
pub(crate) fn peer(s: &UnixStream) -> io::Result<i32> {
    unsafe {
        let (mut uid, mut gid) = (0, 0);
        if libc::getpeereid(s.as_raw_fd(), &mut uid, &mut gid) != 0 || uid != libc::geteuid() {
            return Err(bad());
        }
        let mut pid = 0i32;
        let mut size = mem::size_of::<i32>() as libc::socklen_t;
        if libc::getsockopt(
            s.as_raw_fd(),
            0,
            libc::LOCAL_PEERPID,
            (&mut pid as *mut i32).cast(),
            &mut size,
        ) != 0
            || pid <= 0
        {
            return Err(bad());
        }
        Ok(pid)
    }
}
pub(crate) fn parent(pid: i32) -> io::Result<i32> {
    let mut info = mem::MaybeUninit::<libc::proc_bsdinfo>::uninit();
    let n = mem::size_of::<libc::proc_bsdinfo>() as i32;
    unsafe {
        if libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, info.as_mut_ptr().cast(), n) != n {
            return Err(bad());
        }
        Ok(info.assume_init().pbi_ppid as i32)
    }
}
pub(crate) fn process_path(pid: i32) -> io::Result<PathBuf> {
    let mut buf = [0u8; 4096];
    let n = unsafe { libc::proc_pidpath(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    if n <= 0 {
        return Err(bad());
    }
    use std::os::unix::ffi::OsStrExt;
    Path::new(std::ffi::OsStr::from_bytes(&buf[..n as usize])).canonicalize()
}
