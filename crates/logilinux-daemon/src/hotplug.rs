use std::sync::Arc;
use tokio::sync::Notify;

/// Listen for Linux kernel `NETLINK_KOBJECT_UEVENT` events on `hidraw` devices
/// and notify the daemon immediately on device plug/unplug.
pub fn spawn_hidraw_hotplug_monitor(notify: Arc<Notify>) {
    std::thread::spawn(move || unsafe {
        let fd = libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
            libc::NETLINK_KOBJECT_UEVENT,
        );
        if fd < 0 {
            return;
        }

        let mut addr: libc::sockaddr_nl = std::mem::zeroed();
        addr.nl_family = libc::AF_NETLINK as libc::sa_family_t;
        addr.nl_pid = 0;
        addr.nl_groups = 1; // kernel uevents

        if libc::bind(
            fd,
            (&addr as *const libc::sockaddr_nl).cast::<libc::sockaddr>(),
            std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        ) < 0
        {
            libc::close(fd);
            return;
        }

        let mut buf = [0u8; 4096];
        loop {
            let n = libc::recv(fd, buf.as_mut_ptr().cast::<libc::c_void>(), buf.len(), 0);
            if n <= 0 {
                break;
            }
            let msg = String::from_utf8_lossy(&buf[..n as usize]);
            if msg.contains("SUBSYSTEM=hidraw") || msg.contains("/hidraw/") {
                // Brief settle delay for sysfs/udev permissions to finish applying
                std::thread::sleep(std::time::Duration::from_millis(250));
                notify.notify_one();
            }
        }
        libc::close(fd);
    });
}
