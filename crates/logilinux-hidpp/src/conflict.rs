use std::fs;
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictingProcess {
    pub pid: u32,
    pub name: String,
}

const CONFLICTING_NAMES: &[&str] = &["solaar", "logid", "ratbagd"];

/// Scan `/proc` for running Logitech/input daemons that may contend for `/dev/hidraw*`.
pub fn detect_conflicting_daemons() -> Vec<ConflictingProcess> {
    let Ok(entries) = fs::read_dir(Path::new("/proc")) else {
        return Vec::new();
    };

    let mut found = Vec::new();
    for entry in entries.flatten() {
        let fname = entry.file_name();
        let Ok(pid) = fname.to_string_lossy().parse::<u32>() else {
            continue;
        };

        let comm_path = entry.path().join("comm");
        if let Ok(comm) = fs::read_to_string(&comm_path) {
            let name = comm.trim();
            if CONFLICTING_NAMES.contains(&name) {
                found.push(ConflictingProcess {
                    pid,
                    name: name.to_string(),
                });
                continue;
            }
        }

        // Python scripts like Solaar often have `comm == "python3"` and `solaar` in cmdline.
        let cmdline_path = entry.path().join("cmdline");
        if let Ok(raw) = fs::read(&cmdline_path) {
            let cmd = String::from_utf8_lossy(&raw);
            for target in CONFLICTING_NAMES {
                if cmd.contains(target) {
                    found.push(ConflictingProcess {
                        pid,
                        name: (*target).to_string(),
                    });
                    break;
                }
            }
        }
    }

    found
}
