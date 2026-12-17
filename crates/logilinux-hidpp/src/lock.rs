use std::fs::File;
use std::os::unix::io::AsRawFd;
use std::time::{Duration, Instant};

/// Exclusive `flock` on an open file. It also excludes other threads and processes, as long as
/// each of them opened the file itself. Released on drop.
pub(crate) struct FileLock<'a> {
    file: &'a File,
}

impl<'a> FileLock<'a> {
    /// Wait up to `max_wait` for the lock. `None` when someone else still holds it by then.
    pub(crate) fn acquire(file: &'a File, max_wait: Duration) -> Option<Self> {
        let deadline = Instant::now() + max_wait;
        loop {
            let rc = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
            if rc == 0 {
                return Some(Self { file });
            }
            let err = std::io::Error::last_os_error().raw_os_error();
            if !matches!(err, Some(libc::EWOULDBLOCK | libc::EINTR)) || Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

impl Drop for FileLock<'_> {
    fn drop(&mut self) {
        unsafe {
            libc::flock(self.file.as_raw_fd(), libc::LOCK_UN);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn second_opener_waits_until_released() {
        let path = std::env::temp_dir().join(format!("logilinux-lock-{}", std::process::id()));
        let a = File::create(&path).unwrap();
        let b = File::open(&path).unwrap();

        let held = FileLock::acquire(&a, Duration::ZERO).unwrap();
        assert!(FileLock::acquire(&b, Duration::from_millis(10)).is_none());
        drop(held);
        assert!(FileLock::acquire(&b, Duration::from_millis(10)).is_some());
        let _ = std::fs::remove_file(path);
    }
}
