// SPDX-License-Identifier: GPL-3.0-or-later

//! Read-only device details for the sidebar (DESIGN S2).
//!
//! Every value comes from a small `adb shell` call with an argument vector.
//! The calls run in parallel on the worker thread that [`load`] is invoked on.
//! Parsing is separate from running so the formats can be unit-tested. A field
//! that a phone does not answer stays `None`; the UI shows "Unavailable".
//!
//! This module has no GTK imports.

use std::collections::HashMap;
use std::process::{Command, Stdio};

use crate::core::toolchain::Toolchain;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FormFactor {
    #[default]
    Phone,
    Tablet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatteryStatus {
    Charging,
    Discharging,
    NotCharging,
    Full,
    Unknown,
}

impl BatteryStatus {
    fn from_adb(raw: u8) -> Self {
        match raw {
            2 => Self::Charging,
            3 => Self::Discharging,
            4 => Self::NotCharging,
            5 => Self::Full,
            _ => Self::Unknown,
        }
    }
}

/// Plain device details; every field is optional because vendors differ.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeviceInfo {
    pub form_factor: FormFactor,
    pub model: Option<String>,
    pub manufacturer: Option<String>,
    pub android_version: Option<String>,
    pub api_level: Option<String>,
    pub build: Option<String>,
    pub security_patch: Option<String>,
    pub resolution: Option<(u32, u32)>,
    pub density_dpi: Option<u32>,
    pub refresh_hz: Option<f32>,
    pub abi: Option<String>,
    pub ram_kib: Option<u64>,
    pub battery_level: Option<u8>,
    pub battery_status: Option<BatteryStatus>,
    pub battery_temperature_c: Option<f32>,
    /// Total and used space on `/data`, in 1 KiB blocks as `df` reports them.
    pub storage: Option<(u64, u64)>,
    pub ip_address: Option<String>,
    /// Active notification records reported by `cmd notification list`.
    pub notification_count: Option<u32>,
    /// Cellular signal bars, 0 (none) to 4 (excellent).
    pub signal_level: Option<u8>,
    /// Coarse cellular generation: "5G", "4G", "3G" or "2G".
    pub network_type: Option<String>,
    /// `settings get global bluetooth_on` (`null` when unknown).
    pub bluetooth_on: Option<bool>,
    /// `settings get global wifi_on` (`null` when unknown).
    pub wifi_on: Option<bool>,
    /// Wi-Fi RSSI in dBm from `dumpsys wifi` (`null` when unknown or off).
    pub wifi_rssi: Option<i32>,
}

/// Query one ready device. Runs blocking adb calls, so never call it on the
/// GTK main loop.
pub fn load(toolchain: &Toolchain, serial: &str) -> DeviceInfo {
    let (
        props,
        size,
        density,
        battery,
        storage,
        meminfo,
        ip,
        display,
        notifications,
        telephony,
        bluetooth,
        wifi,
        wifi_dump,
    ) = std::thread::scope(|scope| {
        let props = scope.spawn(|| shell(toolchain, serial, &["getprop"]));
        let size = scope.spawn(|| shell(toolchain, serial, &["wm", "size"]));
        let density = scope.spawn(|| shell(toolchain, serial, &["wm", "density"]));
        let battery = scope.spawn(|| shell(toolchain, serial, &["dumpsys", "battery"]));
        let storage = scope.spawn(|| shell(toolchain, serial, &["df", "/data"]));
        let meminfo = scope.spawn(|| shell(toolchain, serial, &["cat", "/proc/meminfo"]));
        let ip = scope.spawn(|| shell(toolchain, serial, &["ip", "-4", "addr"]));
        let display = scope.spawn(|| shell(toolchain, serial, &["dumpsys", "display"]));
        let notifications = scope.spawn(|| {
            let list = shell(toolchain, serial, &["cmd", "notification", "list"]);
            if list.contains('|') {
                list
            } else {
                shell(toolchain, serial, &["dumpsys", "notification"])
            }
        });
        let telephony =
            scope.spawn(|| shell(toolchain, serial, &["dumpsys", "telephony.registry"]));
        let bluetooth = scope.spawn(|| {
            shell(
                toolchain,
                serial,
                &["settings", "get", "global", "bluetooth_on"],
            )
        });
        let wifi =
            scope.spawn(|| shell(toolchain, serial, &["settings", "get", "global", "wifi_on"]));
        let wifi_dump = scope.spawn(|| shell(toolchain, serial, &["dumpsys", "wifi"]));

        (
            join(props),
            join(size),
            join(density),
            join(battery),
            join(storage),
            join(meminfo),
            join(ip),
            join(display),
            join(notifications),
            join(telephony),
            join(bluetooth),
            join(wifi),
            join(wifi_dump),
        )
    });

    let props = parse_getprop(&props);
    let resolution = parse_wm_size(&size);
    let density_dpi = parse_wm_density(&density);
    let (battery_level, battery_status, battery_temperature_c) = parse_battery(&battery);

    DeviceInfo {
        form_factor: detect_form_factor(&props, resolution, density_dpi),
        model: prop(&props, "ro.product.model"),
        manufacturer: prop(&props, "ro.product.manufacturer"),
        android_version: prop(&props, "ro.build.version.release"),
        api_level: prop(&props, "ro.build.version.sdk"),
        build: prop(&props, "ro.build.display.id"),
        security_patch: prop(&props, "ro.build.version.security_patch"),
        resolution,
        density_dpi,
        refresh_hz: parse_refresh_rate(&display),
        abi: prop(&props, "ro.product.cpu.abi"),
        ram_kib: parse_mem_total(&meminfo),
        battery_level,
        battery_status,
        battery_temperature_c,
        storage: parse_df(&storage),
        ip_address: parse_ip_address(&ip),
        notification_count: parse_notification_count(&notifications),
        signal_level: parse_signal_level(&props, &telephony),
        network_type: parse_network_type(&props, &telephony),
        bluetooth_on: parse_switch_setting(&bluetooth),
        wifi_on: parse_switch_setting(&wifi),
        wifi_rssi: parse_wifi_rssi(&wifi_dump),
    }
}

fn join(handle: std::thread::ScopedJoinHandle<'_, String>) -> String {
    handle.join().unwrap_or_default()
}

/// Run `adb -s <serial> shell <args…>` and return stdout. A failing command
/// yields an empty string so its fields fall back to "Unavailable".
pub(crate) fn shell(toolchain: &Toolchain, serial: &str, args: &[&str]) -> String {
    let mut command = Command::new(&toolchain.adb);
    command
        .arg("-s")
        .arg(serial)
        .arg("shell")
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    toolchain.configure(&mut command);

    let Ok(output) = command.output() else {
        return String::new();
    };

    if !output.status.success() {
        return String::new();
    }

    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn prop(props: &HashMap<String, String>, key: &str) -> Option<String> {
    props
        .get(key)
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Parse `getprop` output, which is a list of `[key]: [value]` lines.
fn parse_getprop(output: &str) -> HashMap<String, String> {
    output
        .lines()
        .filter_map(|line| {
            let line = line.trim_end_matches('\r');
            let rest = line.strip_prefix('[')?;
            let (key, rest) = rest.split_once("]: [")?;
            let value = rest.strip_suffix(']')?;
            Some((key.to_owned(), value.to_owned()))
        })
        .collect()
}

/// `wm size` prints `Physical size: 1080x2408` and, if changed, an
/// `Override size:` line that is the size apps actually see.
fn parse_wm_size(output: &str) -> Option<(u32, u32)> {
    let mut physical = None;
    let mut overridden = None;

    for line in output.lines() {
        let Some((label, value)) = line.trim().split_once(':') else {
            continue;
        };
        let Some(size) = parse_dimension(value.trim()) else {
            continue;
        };

        if label.contains("Override") {
            overridden = Some(size);
        } else if label.contains("Physical") {
            physical = Some(size);
        }
    }

    overridden.or(physical)
}

fn parse_dimension(text: &str) -> Option<(u32, u32)> {
    let (width, height) = text.split_once('x')?;
    Some((width.trim().parse().ok()?, height.trim().parse().ok()?))
}

/// `wm density` prints `Physical density: 480` and an optional
/// `Override density:` line.
fn parse_wm_density(output: &str) -> Option<u32> {
    let mut physical = None;
    let mut overridden = None;

    for line in output.lines() {
        let Some((label, value)) = line.trim().split_once(':') else {
            continue;
        };
        let Ok(value) = value.trim().parse::<u32>() else {
            continue;
        };

        if label.contains("Override") {
            overridden = Some(value);
        } else if label.contains("Physical") {
            physical = Some(value);
        }
    }

    overridden.or(physical)
}

/// Battery level (percent), status and temperature in °C. Android reports the
/// temperature in tenths of a degree.
pub(crate) fn parse_battery(output: &str) -> (Option<u8>, Option<BatteryStatus>, Option<f32>) {
    let mut level = None;
    let mut status = None;
    let mut temperature = None;

    for line in output.lines() {
        let Some((key, value)) = line.trim().split_once(':') else {
            continue;
        };
        let value = value.trim();

        match key.trim() {
            "level" => level = value.parse().ok(),
            "status" => status = value.parse::<u8>().ok().map(BatteryStatus::from_adb),
            "temperature" => {
                temperature = value.parse::<i32>().ok().map(|tenths| tenths as f32 / 10.0);
            }
            _ => {}
        }
    }

    (level, status, temperature)
}

/// `df /data` prints a header and one data line; the last non-empty line holds
/// 1 KiB blocks, used blocks, available blocks, use percent and mount point.
fn parse_df(output: &str) -> Option<(u64, u64)> {
    let line = output
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())?;
    let fields: Vec<&str> = line.split_whitespace().collect();

    if fields.len() < 6 {
        return None;
    }

    let total = fields[1].parse().ok()?;
    let used = fields[2].parse().ok()?;

    (total > 0 && used <= total).then_some((total, used))
}

fn parse_mem_total(output: &str) -> Option<u64> {
    output.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("MemTotal:")?;
        rest.split_whitespace().next()?.parse().ok()
    })
}

/// Refresh rate of the active display mode.
///
/// `dumpsys display` prints the built-in display as
/// `… modeId 2, defaultModeId 1, supportedModes [{id=1, …, fps=90.0},
/// {id=2, …, fps=60.0}]`. The active mode's `fps` is the current rate; if the
/// dump has no `modeId`, fall back to the highest `fps` it lists.
fn parse_refresh_rate(output: &str) -> Option<f32> {
    active_mode_refresh_rate(output).or_else(|| highest_fps(output))
}

fn active_mode_refresh_rate(output: &str) -> Option<f32> {
    const MARKER: &str = "modeId ";
    let start = output.find(MARKER)? + MARKER.len();
    let rest = &output[start..];
    let end = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let mode_id = rest.get(..end).filter(|id| !id.is_empty())?;

    let marker = format!("{{id={mode_id},");
    let mode = &output[output.find(&marker)?..];
    let fps = &mode[mode.find("fps=")? + "fps=".len()..];
    let end = fps
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(fps.len());

    fps[..end].parse().ok().filter(|hz: &f32| *hz > 0.0)
}

fn highest_fps(output: &str) -> Option<f32> {
    const MARKER: &str = "fps=";
    let mut best: Option<f32> = None;
    let mut rest = output;

    while let Some(index) = rest.find(MARKER) {
        rest = &rest[index + MARKER.len()..];
        let end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(rest.len());

        if let Ok(hz) = rest[..end].parse::<f32>()
            && hz > 0.0
            && best.is_none_or(|current| hz > current)
        {
            best = Some(hz);
        }
    }

    best
}

/// The first non-loopback IPv4 address in `ip -4 addr` output.
pub(crate) fn parse_ip_address(output: &str) -> Option<String> {
    for line in output.lines() {
        let Some((_, after)) = line.split_once(" inet ") else {
            continue;
        };
        let address = after.split_whitespace().next()?.split('/').next()?;

        if !address.starts_with("127.") {
            return Some(address.to_owned());
        }
    }

    None
}

/// Count active notifications. Prefers `cmd notification list`
/// (`user|package|id|tag|uid` per line, fast); falls back to counting
/// `NotificationRecord(...)` lines in `dumpsys notification`. A missing header
/// or no pipe-separated lines means the query failed (unknown).
pub(crate) fn parse_notification_count(output: &str) -> Option<u32> {
    if output.contains("Notification List:") {
        let count = output
            .lines()
            .filter(|line| line.trim_start().starts_with("NotificationRecord("))
            .count();
        return Some(count as u32);
    }

    if !output.contains('|') {
        return None;
    }

    let count = output
        .lines()
        .filter(|line| {
            let line = line.trim();
            let Some((user, rest)) = line.split_once('|') else {
                return false;
            };
            user.parse::<i32>().is_ok() && !rest.contains("::SUMMARY::")
        })
        .count();

    Some(count as u32)
}

/// Signal bars 0..4. `gsm.signal.strength` is not present on every vendor, so
/// fall back to the highest `level=` on the first `mSignalStrength` line of
/// `dumpsys telephony.registry` (the main phone).
pub(crate) fn parse_signal_level(props: &HashMap<String, String>, telephony: &str) -> Option<u8> {
    if let Some(level) = props
        .get("gsm.signal.strength")
        .and_then(|value| value.trim().parse::<u8>().ok())
    {
        return Some(level.min(4));
    }

    let line = telephony
        .lines()
        .find(|line| line.contains("mSignalStrength="))?;

    line.split("level=")
        .skip(1)
        .filter_map(|part| {
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u8>().ok()
        })
        .max()
        .map(|level| level.min(4))
}

/// Coarse mobile generation from `gsm.network.type` (first active SIM). A
/// connected NR state in the main service state upgrades LTE to 5G (NSA).
pub(crate) fn parse_network_type(
    props: &HashMap<String, String>,
    telephony: &str,
) -> Option<String> {
    let raw = props.get("gsm.network.type")?;
    let technology = raw
        .split(',')
        .map(str::trim)
        .find(|value| !value.is_empty() && !value.eq_ignore_ascii_case("unknown"))?
        .to_ascii_uppercase();

    let generation = match technology.as_str() {
        "NR" => "5G",
        "LTE" | "LTE_CA" => {
            let nr_connected = telephony
                .lines()
                .find(|line| line.contains("mServiceState="))
                .is_some_and(|line| line.contains("nrState=CONNECTED"));

            if nr_connected { "5G" } else { "4G" }
        }
        "HSPAP" | "HSPA" | "HSDPA" | "HSUPA" | "UMTS" | "TD_SCDMA" | "EVDO_0" | "EVDO_A"
        | "EVDO_B" | "EHRPD" => "3G",
        "EDGE" | "GPRS" | "GSM" | "CDMA" | "1XRTT" => "2G",
        _ => return None,
    };

    Some(generation.to_owned())
}

/// `settings get global <switch>` is `1`/`0`, or `null` when unknown.
pub(crate) fn parse_switch_setting(output: &str) -> Option<bool> {
    match output.trim() {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// First `RSSI` value in `dumpsys wifi` (`RSSI: -55`, `RSSI=-55`, ...).
pub(crate) fn parse_wifi_rssi(output: &str) -> Option<i32> {
    for line in output.lines() {
        if let Some(index) = line.find("RSSI") {
            let rest = line[index + 4..].trim_start_matches([':', '=', ' ']);
            let digits: String = rest
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '-')
                .collect();
            if let Ok(rssi) = digits.parse::<i32>() {
                return Some(rssi);
            }
        }
    }
    None
}

/// The current Wi-Fi network from `dumpsys wifi`. The `mWifiInfo` line names
/// the connected network; the `ID:` lines below it are only saved networks.
pub(crate) fn parse_wifi_ssid(output: &str) -> Option<String> {
    let line = output
        .lines()
        .find(|line| line.contains("mWifiInfo SSID:"))?;
    let rest = line.split("mWifiInfo SSID:").nth(1)?;
    let ssid = rest.split(',').next()?.trim().trim_matches('"').trim();
    if ssid.is_empty() || ssid.eq_ignore_ascii_case("<unknown ssid>") {
        return None;
    }
    Some(ssid.to_owned())
}

/// One active subscription: the carrier to show and the slot whose signal
/// belongs to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ActiveSim {
    pub name: String,
    pub slot: u8,
}

/// The SIM carrying mobile data, from `dumpsys isub` plus the active data
/// subscription id in `dumpsys telephony.registry`. The first entry is only a
/// fallback when the id cannot be matched.
pub(crate) fn parse_active_sim(subs: &str, telephony: &str) -> Option<ActiveSim> {
    let block = subs.split("<carrier>:").nth(1)?;
    let block = block.split("AllSubInfoList:").next().unwrap_or(block);
    let active_id = telephony
        .lines()
        .find_map(|line| line.trim().strip_prefix("mActiveDataSubId="))
        .and_then(|value| value.trim().parse::<i64>().ok());

    let mut first = None;
    for entry in block.split('{').skip(1) {
        let id = entry.trim_start().strip_prefix("id=").and_then(|rest| {
            let digits: String = rest
                .chars()
                .take_while(|character| character.is_ascii_digit())
                .collect();
            digits.parse::<i64>().ok()
        });
        let slot = entry
            .find("simSlotIndex=")
            .and_then(|index| {
                let rest = &entry[index + "simSlotIndex=".len()..];
                let digits: String = rest
                    .chars()
                    .take_while(|character| character.is_ascii_digit())
                    .collect();
                digits.parse::<u8>().ok()
            })
            .unwrap_or(0);
        let carrier = field_until(entry, "carrierName=", &[" nameSource=", " iconTint="]);
        let display = field_until(entry, "displayName=", &[" carrierName="]);
        let name = carrier
            .filter(|name| useful_carrier(name))
            .or_else(|| display.filter(|name| useful_carrier(name)));
        let Some(name) = name else { continue };

        let parsed = ActiveSim { name, slot };
        if active_id.is_some() && active_id == id {
            return Some(parsed);
        }
        if first.is_none() {
            first = Some(parsed);
        }
    }
    first
}

fn useful_carrier(name: &str) -> bool {
    !name.is_empty()
        && !name.eq_ignore_ascii_case("null")
        && !name.eq_ignore_ascii_case("unknown")
        && !name.eq_ignore_ascii_case("no service name")
}

/// Read `key` up to the next known key or whitespace.
fn field_until(entry: &str, key: &str, stops: &[&str]) -> Option<String> {
    let start = entry.find(key)? + key.len();
    let rest = &entry[start..];
    let end = stops
        .iter()
        .filter_map(|stop| rest.find(stop))
        .min()
        .unwrap_or(rest.len());
    let value = rest[..end].trim();
    if value.is_empty() {
        None
    } else {
        Some(value.to_owned())
    }
}

/// Cellular dBm for one slot from its `mSignalStrength` line. LTE reports
/// RSSI; NR reports RSRP. The sentinel 2147483647 means "not available".
pub(crate) fn parse_cell_dbm(telephony: &str, slot: u8) -> Option<i32> {
    let lines: Vec<&str> = telephony
        .lines()
        .filter(|line| line.contains("mSignalStrength="))
        .collect();
    let marker = format!("phoneId={slot},");
    let block = lines
        .iter()
        .find(|line| line.contains(&marker))
        .or_else(|| lines.first())?;

    let primary = block
        .split("primary=")
        .nth(1)
        .map(|rest| rest.trim())
        .unwrap_or("");

    let prefer_nr = primary.starts_with("CellSignalStrengthNr");
    if prefer_nr {
        return numeric_after(block, "ssRsrp =")
            .or_else(|| numeric_after(block, "ssRsrp="))
            .or_else(|| numeric_after(block, "csiRsrp ="));
    }

    numeric_after(block, "mLte: CellSignalStrengthLte: rssi=")
        .or_else(|| numeric_after(block, "rsrp="))
        .or_else(|| numeric_after(block, "mWcdma: CellSignalStrengthWcdma: ss="))
        .or_else(|| numeric_after(block, "mGsm: CellSignalStrengthGsm: rssi="))
        .or_else(|| numeric_after(block, "ssRsrp ="))
}

/// Signal bars 0..4 for one slot; same rule as `parse_signal_level` but the
/// line is chosen by `phoneId`, so a dual-SIM phone reports the active one.
pub(crate) fn parse_cell_level(telephony: &str, slot: u8) -> Option<u8> {
    let marker = format!("phoneId={slot},");
    let line = telephony
        .lines()
        .filter(|line| line.contains("mSignalStrength="))
        .find(|line| line.contains(&marker))
        .or_else(|| {
            telephony
                .lines()
                .find(|line| line.contains("mSignalStrength="))
        })?;

    line.split("level=")
        .skip(1)
        .filter_map(|part| {
            let digits: String = part.chars().take_while(|c| c.is_ascii_digit()).collect();
            digits.parse::<u8>().ok()
        })
        .max()
        .map(|level| level.min(4))
}

/// A negative dBm value after `key`; positive sentinels are rejected.
fn numeric_after(block: &str, key: &str) -> Option<i32> {
    let rest = block.split(key).nth(1)?.trim_start();
    let digits: String = rest
        .chars()
        .take_while(|character| *character == '-' || character.is_ascii_digit())
        .collect();
    digits
        .parse::<i32>()
        .ok()
        .filter(|value| (-140..0).contains(value))
}

/// A tablet reports `tablet` in `ro.build.characteristics`, otherwise the
/// smallest width in dp decides: 600 dp and up is a tablet (DESIGN S2).
fn detect_form_factor(
    props: &HashMap<String, String>,
    resolution: Option<(u32, u32)>,
    density_dpi: Option<u32>,
) -> FormFactor {
    if let Some(characteristics) = props.get("ro.build.characteristics")
        && characteristics
            .split(',')
            .any(|value| value.trim().eq_ignore_ascii_case("tablet"))
    {
        return FormFactor::Tablet;
    }

    if let (Some((width, height)), Some(dpi)) = (resolution, density_dpi)
        && dpi > 0
    {
        let smallest_dp = u64::from(width.min(height)) * 160 / u64::from(dpi);
        if smallest_dp >= 600 {
            return FormFactor::Tablet;
        }
    }

    FormFactor::Phone
}

#[cfg(test)]
mod tests {
    use super::*;

    const GETPROP: &str = "\
[ro.build.characteristics]: [default]
[ro.build.display.id]: [EXAMPLE.220505.001]
[ro.build.version.release]: [11]
[ro.build.version.sdk]: [30]
[ro.build.version.security_patch]: [2022-05-05]
[ro.product.cpu.abi]: [arm64-v8a]
[ro.product.manufacturer]: [Example Corp]
[ro.product.model]: [Example Phone]
";

    #[test]
    fn parses_getprop_lines() {
        let props = parse_getprop(GETPROP);

        assert_eq!(
            prop(&props, "ro.product.model").as_deref(),
            Some("Example Phone")
        );
        assert_eq!(prop(&props, "ro.build.version.sdk").as_deref(), Some("30"));
        assert_eq!(prop(&props, "ro.missing"), None);
    }

    #[test]
    fn prefers_override_size_and_density() {
        let size = "Physical size: 1080x2408\nOverride size: 720x1600\n";
        let density = "Physical density: 480\nOverride density: 320\n";

        assert_eq!(parse_wm_size(size), Some((720, 1600)));
        assert_eq!(parse_wm_density(density), Some(320));
        assert_eq!(
            parse_wm_size("Physical size: 1080x2408\n"),
            Some((1080, 2408))
        );
        assert_eq!(parse_wm_size(""), None);
    }

    #[test]
    fn parses_battery_state() {
        let output = "\
Current Battery Service state:
  AC powered: false
  USB powered: true
  status: 2
  level: 85
  temperature: 310
";
        let (level, status, temperature) = parse_battery(output);

        assert_eq!(level, Some(85));
        assert_eq!(status, Some(BatteryStatus::Charging));
        assert_eq!(temperature, Some(31.0));
    }

    #[test]
    fn parses_storage_and_memory() {
        let df = "\
Filesystem      1K-blocks     Used Available Use% Mounted on
/dev/block/dm-6  50864128 21525904  29338224  43% /data
";
        let meminfo = "MemTotal:        3821104 kB\nMemFree:          123456 kB\n";

        assert_eq!(parse_df(df), Some((50_864_128, 21_525_904)));
        assert_eq!(parse_mem_total(meminfo), Some(3_821_104));
        assert_eq!(
            parse_df("Filesystem 1K-blocks Used Available Use% Mounted on\n"),
            None
        );
    }

    #[test]
    fn parses_the_connected_ssid() {
        let wifi = "Wi-Fi is enabled\nmWifiInfo SSID: Example Wi-Fi 5G, BSSID: 00:11:22:33:44:55, RSSI: -58\nID: 0 SSID: \"Saved network\"\n";
        assert_eq!(parse_wifi_ssid(wifi).as_deref(), Some("Example Wi-Fi 5G"));
        assert_eq!(
            parse_wifi_ssid("mWifiInfo SSID: <unknown ssid>, BSSID: 00"),
            None
        );
        assert_eq!(parse_wifi_ssid("Wi-Fi is disabled"), None);
    }

    #[test]
    fn parses_the_active_data_sim() {
        let subs = "<carrier>:\n  {id=1 iccId=1 simSlotIndex=0 carrierId=1 displayName=Example Mobile carrierName=Example MVNO nameSource=0}\n  {id=2 iccId=2 simSlotIndex=1 carrierId=2 displayName=Example Telecom carrierName=Example Telecom nameSource=0}\n AllSubInfoList:\n  {id=3 iccId=3 simSlotIndex=-1 carrierName=No service name displayName=Unused}\n";
        let registry = "mSignalStrength=SignalStrength:{mGsm: CellSignalStrengthGsm: rssi=2147483647 mLevel=0,mLte: CellSignalStrengthLte: rssi=-99 rsrp=-111 level=2,primary=CellSignalStrengthLte},phoneId=0, mMtkLevel=-1\nmSignalStrength=SignalStrength:{mGsm: CellSignalStrengthGsm: rssi=2147483647 mLevel=0,mLte: CellSignalStrengthLte: rssi=-103 rsrp=-114 level=2,primary=CellSignalStrengthLte},phoneId=1, mMtkLevel=-1\nmActiveDataSubId=1";

        assert_eq!(
            parse_active_sim(subs, registry),
            Some(ActiveSim {
                name: "Example MVNO".to_owned(),
                slot: 0
            })
        );
        assert_eq!(parse_cell_dbm(registry, 0), Some(-99));
        assert_eq!(parse_cell_dbm(registry, 1), Some(-103));
        assert_eq!(parse_cell_level(registry, 0), Some(2));
    }

    #[test]
    fn parses_refresh_rate_and_ip() {
        let display = "  DisplayDeviceInfo{\"Built-in Screen\": uniqueId=\"local:0\", \
                       1080 x 2460, modeId 2, defaultModeId 1, supportedModes \
                       [{id=1, width=1080, height=2460, fps=90.0}, \
                       {id=2, width=1080, height=2460, fps=60.0}]}";
        let ip = "\
1: lo    inet 127.0.0.1/8 scope host lo\\       valid_lft forever preferred_lft forever
3: wlan0    inet 192.0.2.42/24 brd 192.0.2.255 scope global wlan0\\       valid_lft forever
";

        assert_eq!(
            parse_refresh_rate(display).map(|hz| hz.round() as u32),
            Some(60)
        );
        assert_eq!(
            parse_refresh_rate("supportedModes [{id=1, fps=90.0}, {id=2, fps=120.0}]")
                .map(|hz| hz.round() as u32),
            Some(120)
        );
        assert_eq!(parse_ip_address(ip).as_deref(), Some("192.0.2.42"));
        assert_eq!(
            parse_ip_address("1: lo inet 127.0.0.1/8 scope host lo\n"),
            None
        );
    }

    #[test]
    fn detects_tablets_by_characteristics_or_smallest_width() {
        let mut props = HashMap::new();
        props.insert("ro.build.characteristics".to_owned(), "tablet".to_owned());
        assert_eq!(detect_form_factor(&props, None, None), FormFactor::Tablet);

        let props = HashMap::new();
        assert_eq!(
            detect_form_factor(&props, Some((1600, 2560)), Some(320)),
            FormFactor::Tablet
        );
        assert_eq!(
            detect_form_factor(&props, Some((1080, 2408)), Some(480)),
            FormFactor::Phone
        );
    }

    #[test]
    fn counts_notifications_and_rejects_a_failed_dump() {
        let dump = "\
Current Notification Manager state:
  Notification List:
    NotificationRecord(0x1: pkg=a)
    NotificationRecord(0x2: pkg=b)
";
        let list = "\
0|com.whatsapp|1|tag|10184
0|com.whatsapp|1|tag::SUMMARY::wx|10184
|10184
-1|android|26|null|1000
";

        assert_eq!(parse_notification_count(dump), Some(2));
        assert_eq!(parse_notification_count(list), Some(2));
        assert_eq!(parse_notification_count("  Notification List:\n"), Some(0));
        assert_eq!(parse_notification_count(""), None);
        assert_eq!(
            parse_notification_count("Unknown command: notification"),
            None
        );
    }

    #[test]
    fn parses_signal_and_network_type() {
        let mut props = HashMap::new();
        props.insert("gsm.network.type".to_owned(), "LTE,LTE,Unknown".to_owned());
        let telephony = "\
    mServiceState={mVoiceRegState=0(IN_SERVICE), nrState=NONE}
    mSignalStrength=SignalStrength:{mCdma=... level=0,mGsm=... mLevel=0,mWcdma=... level=0,mLte=... level=2,primary=CellSignalStrengthLte}
";

        assert_eq!(parse_signal_level(&props, telephony), Some(2));
        assert_eq!(parse_network_type(&props, telephony).as_deref(), Some("4G"));

        props.insert("gsm.signal.strength".to_owned(), "3".to_owned());
        assert_eq!(parse_signal_level(&props, telephony), Some(3));

        props.insert("gsm.network.type".to_owned(), "NR".to_owned());
        assert_eq!(parse_network_type(&props, telephony).as_deref(), Some("5G"));

        props.insert("gsm.network.type".to_owned(), "LTE".to_owned());
        let nr = "mServiceState={mVoiceRegState=0(IN_SERVICE), nrState=CONNECTED}";
        assert_eq!(parse_network_type(&props, nr).as_deref(), Some("5G"));

        props.insert("gsm.network.type".to_owned(), "EDGE".to_owned());
        assert_eq!(parse_network_type(&props, telephony).as_deref(), Some("2G"));

        props.insert("gsm.network.type".to_owned(), "Unknown".to_owned());
        assert_eq!(parse_network_type(&props, telephony), None);
        assert_eq!(parse_signal_level(&HashMap::new(), ""), None);
    }

    #[test]
    fn parses_switch_settings() {
        assert_eq!(parse_switch_setting("1\n"), Some(true));
        assert_eq!(parse_switch_setting("0\n"), Some(false));
        assert_eq!(parse_switch_setting("null"), None);
        assert_eq!(parse_switch_setting(""), None);
    }
    #[test]
    fn parses_wifi_rssi() {
        assert_eq!(
            parse_wifi_rssi("mWifiInfo SSID: Home, RSSI: -55, Link speed: 433Mbps"),
            Some(-55)
        );
        assert_eq!(parse_wifi_rssi("RSSI=-72"), Some(-72));
        assert_eq!(parse_wifi_rssi("Wifi is disabled"), None);
    }
}
