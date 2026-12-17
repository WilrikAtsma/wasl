//! Battery history: written by the daemon, extended into the past with what UPower already stored.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::client::{BatteryInfo, ChargingStatus};
use crate::profiles::{file_slug, write_atomic};

const HOUR: u64 = 3600;
const DAY: u64 = 24 * HOUR;
/// About three years of points. Older ones are dropped beyond this.
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BatteryPoint {
    /// Seconds since 1970.
    pub time: u64,
    /// Unknown while some devices charge. For devices with steps, see `percent_of`.
    pub percent: Option<u8>,
    pub charging: bool,
    pub lux: Option<u16>,
}

/// How the battery is doing, from its history.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Trend {
    /// Percentage points per day, negative while it drains.
    pub per_day: f32,
    /// Days until it is full (when rising) or empty (when draining).
    pub days_left: f32,
}

/// A place on the 0-100 scale, also for devices with a few steps. Same values as UPower uses.
pub fn percent_of(battery: &BatteryInfo) -> Option<u8> {
    battery.percentage.or(match battery.level_label? {
        "Full" => Some(100),
        "Good" => Some(55),
        "Low" => Some(10),
        _ => Some(5),
    })
}

pub fn is_charging(battery: &BatteryInfo) -> bool {
    matches!(
        battery.charging,
        ChargingStatus::Charging | ChargingStatus::SlowCharging
    )
}

fn history_path(device_name: &str) -> Option<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
    Some(data.join(format!("logilinux/battery/{}.csv", file_slug(device_name))))
}

/// Add one measurement to a device's history.
pub fn append(device_name: &str, point: &BatteryPoint) -> std::io::Result<()> {
    let path = history_path(device_name).ok_or(std::io::ErrorKind::NotFound)?;
    append_to(&path, point, MAX_FILE_BYTES)
}

fn append_to(path: &Path, point: &BatteryPoint, max_bytes: u64) -> std::io::Result<()> {
    fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    if fs::metadata(path).is_ok_and(|m| m.len() > max_bytes) {
        let text = fs::read_to_string(path)?;
        let middle = text.len() / 2;
        let keep = text.as_bytes()[middle..].iter().position(|&b| b == b'\n');
        write_atomic(path, &text[keep.map_or(0, |i| middle + i + 1)..])?;
    }
    let cell = |v: Option<u16>| v.map_or(String::new(), |v| v.to_string());
    let line = format!(
        "{},{},{},{}\n",
        point.time,
        cell(point.percent.map(u16::from)),
        u8::from(point.charging),
        cell(point.lux)
    );
    OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?
        .write_all(line.as_bytes())
}

fn parse_own(text: &str) -> Vec<BatteryPoint> {
    text.lines()
        .filter_map(|line| {
            let mut cells = line.split(',');
            Some(BatteryPoint {
                time: cells.next()?.parse().ok()?,
                percent: cells.next()?.parse().ok(),
                charging: cells.next()? == "1",
                lux: cells.next()?.parse().ok(),
            })
        })
        .collect()
}

/// UPower writes `time value state`, with 0 for "unknown".
fn parse_upower(text: &str) -> Vec<BatteryPoint> {
    text.lines()
        .filter_map(|line| {
            let mut cells = line.split_whitespace();
            let time = cells.next()?.parse().ok()?;
            let percent: f32 = cells.next()?.parse().ok()?;
            let state = cells.next()?;
            (percent >= 1.0 && state != "unknown").then(|| BatteryPoint {
                time,
                percent: Some(percent.round().min(100.0) as u8),
                charging: state == "charging",
                lux: None,
            })
        })
        .collect()
}

/// `uniq` is the Bluetooth address, which UPower puts at the end of its file names.
fn read_upower(uniq: &str) -> Vec<BatteryPoint> {
    let suffix = format!("-{}.dat", uniq.to_lowercase());
    fs::read_dir("/var/lib/upower")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|file| {
            let name = file.file_name().to_string_lossy().to_lowercase();
            uniq.len() >= 12 && name.starts_with("history-charge-") && name.ends_with(&suffix)
        })
        .filter_map(|file| fs::read_to_string(file.path()).ok())
        .flat_map(|text| parse_upower(&text))
        .collect()
}

/// The last light measurement in a device's history: lux, and when it was written (seconds since 1970).
pub fn last_light(device_name: &str) -> Option<(u16, u64)> {
    last_light_in(&parse_own(&fs::read_to_string(history_path(device_name)?).ok()?))
}

fn last_light_in(points: &[BatteryPoint]) -> Option<(u16, u64)> {
    points.iter().rev().find_map(|p| Some((p.lux?, p.time)))
}

/// Everything known about a device's battery, oldest first.
pub fn read(device_name: &str, uniq: &str) -> Vec<BatteryPoint> {
    let own = history_path(device_name)
        .and_then(|path| fs::read_to_string(path).ok())
        .map(|text| parse_own(&text))
        .unwrap_or_default();
    merge(own, read_upower(uniq))
}

fn merge(own: Vec<BatteryPoint>, upower: Vec<BatteryPoint>) -> Vec<BatteryPoint> {
    let own_start = own.first().map_or(u64::MAX, |p| p.time);
    let mut all: Vec<BatteryPoint> = upower.into_iter().filter(|p| p.time < own_start).collect();
    all.extend(own);
    all.sort_by_key(|p| p.time);
    // One device has several UPower files, under different names
    all.dedup();
    without_spikes(&all)
}

/// Drop single readings that are far off from the ones just before and after, which agree.
fn without_spikes(points: &[BatteryPoint]) -> Vec<BatteryPoint> {
    let far = |a: Option<u8>, b: Option<u8>| matches!((a, b), (Some(a), Some(b)) if a.abs_diff(b) >= 20);
    let mut kept: Vec<BatteryPoint> = Vec::with_capacity(points.len());
    for (i, point) in points.iter().enumerate() {
        if let (Some(before), Some(after)) = (kept.last(), points.get(i + 1)) {
            let close_in_time = after.time - before.time < HOUR;
            if close_in_time
                && far(point.percent, before.percent)
                && far(point.percent, after.percent)
                && !far(before.percent, after.percent)
            {
                continue;
            }
        }
        kept.push(*point);
    }
    kept
}

fn median(mut values: Vec<u16>) -> Option<u16> {
    values.sort_unstable();
    values.get(values.len().checked_sub(1)? / 2).copied()
}

/// One point per `size` seconds. The median also hides the flipping between two 5% steps.
fn buckets(points: &[BatteryPoint], size: u64) -> Vec<BatteryPoint> {
    points
        .chunk_by(|a, b| a.time / size == b.time / size)
        .map(|bucket| BatteryPoint {
            time: bucket[bucket.len() / 2].time,
            percent: median(bucket.iter().filter_map(|p| p.percent.map(u16::from)).collect())
                .map(|p| p as u8),
            charging: bucket.iter().filter(|p| p.charging).count() * 2 > bucket.len(),
            lux: median(bucket.iter().filter_map(|p| p.lux).collect()),
        })
        .collect()
}

/// The last `days` days, thinned out to what fits in a graph.
pub fn for_graph(points: &[BatteryPoint], now: u64, days: u64) -> Vec<BatteryPoint> {
    let start = points.partition_point(|p| p.time + days * DAY < now);
    buckets(&points[start..], (days * DAY / 144).max(60))
}

pub fn trend(points: &[BatteryPoint], now: u64) -> Option<Trend> {
    let change = |days: u64, least_hours: u64| {
        let recent: Vec<(u64, f32)> = buckets(
            &points[points.partition_point(|p| p.time + days * DAY < now)..],
            HOUR,
        )
        .iter()
        .filter_map(|p| Some((p.time, f32::from(p.percent?))))
        .collect();
        let (first, last) = (recent.first()?, recent.last()?);
        let span = last.0 - first.0;
        (span >= least_hours * HOUR).then(|| (last.1, (last.1 - first.1) / span as f32 * DAY as f32, last.1 - first.1))
    };
    // Charging is short and shows in a day; draining is slow and needs a week to see it well
    if let Some((level, per_day, _)) = change(1, 2).filter(|(.., moved)| *moved >= 5.0) {
        return Some(Trend {
            per_day,
            days_left: (100.0 - level) / per_day,
        });
    }
    change(7, 24)
        .filter(|(.., moved)| *moved <= -5.0)
        .map(|(level, per_day, _)| Trend {
            per_day,
            days_left: level / -per_day,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hours: f32, percent: u8) -> BatteryPoint {
        BatteryPoint {
            time: NOW.saturating_add_signed((f64::from(hours) * HOUR as f64) as i64),
            percent: Some(percent),
            charging: false,
            lux: None,
        }
    }
    const NOW: u64 = 1_000_000 * HOUR;

    #[test]
    fn writes_reads_and_shortens_its_own_file() {
        let path = std::env::temp_dir().join(format!("logilinux-history-{}.csv", std::process::id()));
        let _ = fs::remove_file(&path);
        let points = [
            BatteryPoint { lux: Some(906), ..at(0.0, 10) },
            BatteryPoint { percent: None, charging: true, ..at(1.0, 0) },
        ];
        for p in &points {
            append_to(&path, p, 1000).unwrap();
        }
        assert_eq!(parse_own(&fs::read_to_string(&path).unwrap()), points);

        for hour in 2..100 {
            append_to(&path, &at(hour as f32, 50), 400).unwrap();
        }
        let kept = parse_own(&fs::read_to_string(&path).unwrap());
        assert!(kept.len() < 40);
        assert_eq!(kept.last(), Some(&at(99.0, 50)));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn finds_the_last_light_measurement() {
        let points = parse_own("100,10,0,238\n200,10,0,337\n300,10,0,\n");
        assert_eq!(last_light_in(&points), Some((337, 200)));
        assert_eq!(last_light_in(&points[2..]), None);
    }

    #[test]
    fn upower_fills_the_time_before_our_own_history() {
        let upower = parse_upower("3600 40.000 discharging\n3600 0.000 unknown\n7200 35.000 charging\n");
        assert_eq!(upower.len(), 2);
        assert!(upower[1].charging);
        let own = vec![BatteryPoint { time: 7000, percent: Some(36), charging: false, lux: None }];
        let times: Vec<u64> = merge(own, upower).iter().map(|p| p.time).collect();
        assert_eq!(times, [3600, 7000]);
    }

    #[test]
    fn a_single_odd_reading_is_dropped_but_real_charging_is_not() {
        let odd = [at(0.0, 10), at(0.2, 58), at(0.25, 10)];
        assert_eq!(without_spikes(&odd), [odd[0], odd[2]]);
        let charged_elsewhere = [at(0.0, 10), at(30.0, 80), at(31.0, 80)];
        assert_eq!(without_spikes(&charged_elsewhere), charged_elsewhere);
    }

    #[test]
    fn estimates_time_until_empty_and_full() {
        // The K980 this was made with: 40% to 10% in five days
        let drain = [at(-120.0, 40), at(-72.0, 30), at(-48.0, 15), at(-24.0, 10), at(-1.0, 10)];
        let t = trend(&drain, NOW).unwrap();
        assert!((t.per_day + 6.05).abs() < 0.1, "{t:?}");
        assert!((t.days_left - 1.65).abs() < 0.1, "{t:?}");

        let mut sunny = drain.to_vec();
        sunny.extend([at(-0.5, 10), at(3.5, 20)]);
        let t = trend(&sunny, NOW + 4 * HOUR).unwrap();
        assert!(t.per_day > 5.0 && t.days_left > 0.0, "{t:?}");
    }

    #[test]
    fn makes_no_estimate_from_too_little() {
        assert_eq!(trend(&[], NOW), None);
        assert_eq!(trend(&[at(-3.0, 15), at(-1.0, 10)], NOW), None);
        // Flipping between two steps is not a trend
        let flips: Vec<_> = (0..96).map(|h| at(h as f32 - 96.0, 10 + 5 * (h % 2) as u8)).collect();
        let t = trend(&flips, NOW);
        assert!(t.is_none_or(|t| t.per_day.abs() < 6.0), "{t:?}");
    }

    #[test]
    fn graph_has_a_limited_number_of_points() {
        let year: Vec<_> = (0..8760).map(|h| at(h as f32 - 8760.0, 50)).collect();
        assert!(for_graph(&year, NOW, 30).len() <= 146);
        assert!(for_graph(&year, NOW, 1).len() <= 25);
    }
}
