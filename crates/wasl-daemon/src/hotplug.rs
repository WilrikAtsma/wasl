use tokio::sync::mpsc::UnboundedSender;

use crate::monitor::Event;

/// Listen for Linux kernel `NETLINK_KOBJECT_UEVENT` events on `hidraw` devices
/// and notify the daemon immediately on device plug/unplug.
pub fn spawn_hidraw_hotplug_monitor(events: UnboundedSender<Event>) {
    std::thread::spawn(move || unsafe {
        let fd = libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_DGRAM | libc::SOCK_CLOEXEC,
            libc::NETLINK_KOBJECT_UEVENT,
        );
        if fd < 0 {
            eprintln!("hotplug: no netlink socket, reconnects are noticed later");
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
            eprintln!("hotplug: cannot bind netlink socket, reconnects are noticed later");
            libc::close(fd);
            return;
        }

        let mut buf = [0u8; 8192];
        loop {
            let n = libc::recv(fd, buf.as_mut_ptr().cast::<libc::c_void>(), buf.len(), 0);
            let relevant = if n < 0 {
                match std::io::Error::last_os_error().raw_os_error() {
                    Some(libc::EINTR) => continue,
                    // Too many events at once (e.g. docking): we missed some, so look ourselves
                    Some(libc::ENOBUFS) => true,
                    _ => break,
                }
            } else {
                let msg = String::from_utf8_lossy(&buf[..n as usize]);
                msg.contains("SUBSYSTEM=hidraw") || msg.contains("/hidraw/")
            };
            if relevant && events.send(Event::Rescan).is_err() {
                break;
            }
        }
        libc::close(fd);
    });
}
