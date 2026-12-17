use std::time::Duration;

use clap::{Parser, Subcommand};
use serde::Serialize;

use logilinux_hidpp::{
    detect_conflicting_daemons, discover_hidraw_devices, HidppClient, HidppError, HidrawTransport,
    TransportInfo,
};

#[derive(Parser)]
#[command(
    name = "logilinux",
    version,
    about = "LogiLinux CLI — inspect Logitech HID++ 2.0 devices, features, and battery"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List connected Logitech HID++ devices and their battery status
    List {
        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,
    },
    /// Dump the HID++ 2.0 feature table for a device (or all devices)
    Features {
        /// Specific /dev/hidrawX path
        #[arg(long)]
        path: Option<String>,
        /// Device index (0xFF for direct USB/BT, 1..6 for receiver slots)
        #[arg(long, default_value_t = 0xFF)]
        device_idx: u8,
    },
    /// Read battery status for a device (or all devices)
    Battery {
        /// Specific /dev/hidrawX path
        #[arg(long)]
        path: Option<String>,
        /// Device index (0xFF for direct USB/BT, 1..6 for receiver slots)
        #[arg(long, default_value_t = 0xFF)]
        device_idx: u8,
    },
    /// List programmable controls (CIDs) for a device
    Controls {
        #[arg(long)]
        path: String,
        #[arg(long, default_value_t = 0xFF)]
        device_idx: u8,
    },
}

#[derive(Serialize)]
struct DeviceSummary {
    path: String,
    device_idx: u8,
    name: String,
    kind: String,
    bus: String,
    protocol: String,
    battery_percent: Option<u8>,
    battery_level: Option<String>,
    charging: Option<String>,
}

fn warn_conflicts() {
    let conflicts = detect_conflicting_daemons();
    if !conflicts.is_empty() {
        let list: Vec<String> = conflicts
            .iter()
            .map(|c| format!("{} (PID {})", c.name, c.pid))
            .collect();
        eprintln!(
            "WARNING: Conflicting Logitech/input daemon(s) detected: {}. \
             They may intercept HID++ reports or override device settings.",
            list.join(", ")
        );
    }
}

fn candidate_indices(info: &TransportInfo) -> Vec<u8> {
    if info.is_receiver {
        (1..=6).collect()
    } else {
        vec![0xFF]
    }
}

fn probe_endpoint<F>(info: &TransportInfo, indices: &[u8], mut f: F)
where
    F: FnMut(&HidppClient<'_, HidrawTransport>, u8),
{
    let transport = match HidrawTransport::open(info.clone()) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("Error opening {}: {e}", info.path);
            return;
        }
    };

    let client = HidppClient::new(&transport).with_timeout(Duration::from_millis(1500));
    for &idx in indices {
        f(&client, idx);
    }
}

fn cmd_list(as_json: bool) -> Result<(), Box<dyn std::error::Error>> {
    let endpoints = discover_hidraw_devices()?;
    if endpoints.is_empty() {
        if as_json {
            println!("[]");
        } else {
            println!("No Logitech HID++ devices found.");
        }
        return Ok(());
    }

    let mut summaries = Vec::new();
    for ep in &endpoints {
        let indices = candidate_indices(ep);
        probe_endpoint(ep, &indices, |client, idx| {
            let Ok((maj, min)) = client.ping(idx) else {
                return;
            };
            let features = client.enumerate_features(idx).unwrap_or_default();
            let name = client
                .get_device_name(idx, &features)
                .ok()
                .flatten()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| ep.hid_name.clone());
            let kind = client
                .get_device_type(idx, &features)
                .ok()
                .flatten()
                .map(|k| k.to_string())
                .unwrap_or_else(|| "Unknown".into());
            let bat = client.get_battery(idx, &features).ok().flatten();

            summaries.push(DeviceSummary {
                path: ep.path.clone(),
                device_idx: idx,
                name,
                kind,
                bus: ep.bus.to_string(),
                protocol: format!("{maj}.{min}"),
                battery_percent: bat.as_ref().and_then(|b| b.percentage),
                battery_level: bat.as_ref().and_then(|b| b.level_label.map(str::to_string)),
                charging: bat.as_ref().map(|b| b.charging.to_string()),
            });
        });
    }

    if as_json {
        println!("{}", serde_json::to_string_pretty(&summaries)?);
        return Ok(());
    }

    if summaries.is_empty() {
        println!(
            "Found {} Logitech hidraw endpoint(s), but no active HID++ 2.0+ devices responded.",
            endpoints.len()
        );
        return Ok(());
    }

    for dev in &summaries {
        let bat_str = match (dev.battery_percent, &dev.battery_level, &dev.charging) {
            (Some(pct), _, Some(chg)) => format!("{pct}% ({chg})"),
            (None, Some(lvl), Some(chg)) => format!("{lvl} ({chg})"),
            _ => "N/A".into(),
        };
        println!(
            "{} [{}] — {} (slot 0x{:02X}, HID++ {}, {}) | Battery: {}",
            dev.name, dev.kind, dev.path, dev.device_idx, dev.protocol, dev.bus, bat_str
        );
    }

    Ok(())
}

fn cmd_features(
    path_filter: Option<&str>,
    device_idx: u8,
) -> Result<(), Box<dyn std::error::Error>> {
    let endpoints = discover_hidraw_devices()?;
    let filtered: Vec<_> = endpoints
        .into_iter()
        .filter(|e| path_filter.map_or(true, |p| e.path == p))
        .collect();

    for ep in &filtered {
        let indices = if path_filter.is_some() {
            vec![device_idx]
        } else {
            candidate_indices(ep)
        };

        probe_endpoint(ep, &indices, |client, idx| {
            let (maj, min) = match client.ping(idx) {
                Ok(v) => v,
                Err(HidppError::Timeout { .. }) => return,
                Err(e) => {
                    eprintln!("{} [slot 0x{:02X}]: {e}", ep.path, idx);
                    return;
                }
            };

            match client.enumerate_features(idx) {
                Ok(features) => {
                    let name = client
                        .get_device_name(idx, &features)
                        .ok()
                        .flatten()
                        .unwrap_or_else(|| ep.hid_name.clone());
                    println!(
                        "\n=== {name} ({}, slot 0x{idx:02X}, HID++ {maj}.{min}) ===",
                        ep.path
                    );
                    println!("{:<6} {:<8} {:<28} {:<5} {}", "Idx", "ID", "Name", "Ver", "Flags");
                    for f in &features {
                        let mut flags = Vec::new();
                        if f.flags.is_obsolete() {
                            flags.push("obsolete");
                        }
                        if f.flags.is_hidden() {
                            flags.push("hidden");
                        }
                        if f.flags.is_engineering() {
                            flags.push("eng");
                        }
                        let flag_str = if flags.is_empty() {
                            "-".into()
                        } else {
                            flags.join(",")
                        };
                        println!(
                            "0x{:02X}   0x{:04X}   {:<28} v{:<4} {}",
                            f.index,
                            f.id,
                            f.name(),
                            f.version,
                            flag_str
                        );
                    }
                }
                Err(e) => eprintln!("{} [slot 0x{:02X}] feature dump failed: {e}", ep.path, idx),
            }
        });
    }

    Ok(())
}

fn cmd_battery(
    path_filter: Option<&str>,
    device_idx: u8,
) -> Result<(), Box<dyn std::error::Error>> {
    let endpoints = discover_hidraw_devices()?;
    let filtered: Vec<_> = endpoints
        .into_iter()
        .filter(|e| path_filter.map_or(true, |p| e.path == p))
        .collect();

    for ep in &filtered {
        let indices = if path_filter.is_some() {
            vec![device_idx]
        } else {
            candidate_indices(ep)
        };

        probe_endpoint(ep, &indices, |client, idx| {
            let Ok(_) = client.ping(idx) else {
                return;
            };
            let Ok(features) = client.enumerate_features(idx) else {
                return;
            };
            let name = client
                .get_device_name(idx, &features)
                .ok()
                .flatten()
                .unwrap_or_else(|| ep.hid_name.clone());

            match client.get_battery(idx, &features) {
                Ok(Some(bat)) => {
                    println!("{name} ({}, slot 0x{idx:02X}):", ep.path);
                    if let Some(pct) = bat.percentage {
                        println!("  Charge:         {pct}%");
                    }
                    if let Some(lvl) = bat.level_label {
                        println!("  Level:          {lvl}");
                    }
                    if let Some(mv) = bat.voltage_mv {
                        println!("  Voltage:        {mv} mV");
                    }
                    println!("  Status:         {}", bat.charging);
                    if let Some(ext) = bat.external_power {
                        println!("  External Power: {}", if ext { "Yes" } else { "No" });
                    }
                    println!("  Source Feature: 0x{:04X}", bat.source_feature);
                }
                Ok(None) => println!("{name}: No supported battery feature reported."),
                Err(e) => eprintln!("{name}: Failed to read battery: {e}"),
            }
        });
    }

    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    warn_conflicts();
    let cli = Cli::parse();
    match cli.command {
        Command::List { json } => cmd_list(json),
        Command::Features { path, device_idx } => cmd_features(path.as_deref(), device_idx),
        Command::Battery { path, device_idx } => cmd_battery(path.as_deref(), device_idx),
        Command::Controls { path, device_idx } => {
            let eps = discover_hidraw_devices()?;
            let ep = eps
                .into_iter()
                .find(|e| e.path == path)
                .ok_or("device not found")?;
            let tr = HidrawTransport::open(ep)?;
            let client = HidppClient::new(&tr).with_timeout(Duration::from_millis(1500));
            if let Some(f) =
                client.get_feature(device_idx, logilinux_hidpp::features::id::REPROG_CONTROLS_V4)?
            {
                let ctrls = client.get_reprog_controls(device_idx, &[f])?;
                for c in ctrls {
                    println!(
                        "idx={} cid={} (0x{:04X}) task={} flags=0x{:02X} f_key={} diverted={}",
                        c.index, c.cid, c.cid, c.task_id, c.flags, c.f_key, c.diverted
                    );
                }
            }
            Ok(())
        }
    }
}
