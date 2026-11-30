// SPDX-License-Identifier: GPL-3.0-or-later

//! Official scrcpy/adb updates into the app data dir (CR-14).
//!
//! The release tarball is downloaded with `curl` from the official GitHub
//! release, checked against the release `SHA256SUMS.txt`, extracted with `tar`
//! and exposed through `tools/current`, which `Toolchain::locate` prefers.
//! No shell is involved.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::config;
use crate::core::toolchain::Toolchain;

const RELEASES: &str = "https://github.com/Genymobile/scrcpy/releases/download";
const API: &str = "https://api.github.com/repos/Genymobile/scrcpy/releases/latest";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub tarball_url: String,
    pub sha256: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Check {
    UpToDate { current: String },
    Available(Release),
}

pub fn check(toolchain: &Toolchain) -> Result<Check, String> {
    let current = current_version(toolchain)?;
    let json = curl(&["-fsSL", API])?;
    let tag = parse_tag(&json).ok_or_else(|| "the latest scrcpy release has no tag".to_owned())?;
    let latest = tag.trim_start_matches('v').to_owned();

    if !is_newer(&latest, &current) {
        return Ok(Check::UpToDate { current });
    }

    let filename = tarball_name(&latest);
    let sums = curl(&["-fsSL", &format!("{RELEASES}/v{latest}/SHA256SUMS.txt")])?;
    let sha256 = expected_sha(&sums, &filename)
        .ok_or_else(|| format!("no checksum for {filename} in SHA256SUMS.txt"))?;

    Ok(Check::Available(Release {
        version: latest.clone(),
        tarball_url: format!("{RELEASES}/v{latest}/{filename}"),
        sha256,
    }))
}

/// Download, verify, extract into `<data>/<app>/tools/<version>`, then point
/// `tools/current` at it. The running app keeps its toolchain until restart.
pub fn install(release: &Release) -> Result<PathBuf, String> {
    let tools = tools_dir();
    fs::create_dir_all(&tools).map_err(|err| format!("{}: {err}", tools.display()))?;

    let filename = tarball_name(&release.version);
    let download = tools.join(format!(".download-{filename}"));
    let extract = tools.join(format!(".extract-{}", release.version));
    let final_dir = tools.join(&release.version);

    let _ = fs::remove_file(&download);
    let _ = fs::remove_dir_all(&extract);

    let result = (|| {
        run(
            "curl",
            &[
                "-fL",
                "--retry",
                "2",
                "-o",
                &download.to_string_lossy(),
                &release.tarball_url,
            ],
        )?;

        let actual = sha256_of(&download)?;
        if !actual.eq_ignore_ascii_case(&release.sha256) {
            return Err(format!(
                "checksum mismatch: expected {}, got {actual}",
                release.sha256
            ));
        }

        fs::create_dir_all(&extract).map_err(|err| format!("{}: {err}", extract.display()))?;
        run(
            "tar",
            &[
                "-xzf",
                &download.to_string_lossy(),
                "--strip-components=1",
                "-C",
                &extract.to_string_lossy(),
            ],
        )?;

        for name in ["scrcpy", "adb", "scrcpy-server"] {
            if !extract.join(name).is_file() {
                return Err(format!("the release tarball has no {name}"));
            }
        }

        if final_dir.exists() {
            fs::remove_dir_all(&final_dir)
                .map_err(|err| format!("{}: {err}", final_dir.display()))?;
        }
        fs::rename(&extract, &final_dir)
            .map_err(|err| format!("{}: {err}", final_dir.display()))?;

        let current = tools.join("current");
        if current.is_symlink() || current.is_file() {
            let _ = fs::remove_file(&current);
        } else if current.exists() {
            let _ = fs::remove_dir_all(&current);
        }
        std::os::unix::fs::symlink(&final_dir, &current)
            .map_err(|err| format!("{}: {err}", current.display()))?;

        Ok(final_dir.clone())
    })();

    let _ = fs::remove_file(&download);
    let _ = fs::remove_dir_all(&extract);
    result
}

pub fn current_version(toolchain: &Toolchain) -> Result<String, String> {
    let versions = toolchain.versions().map_err(|err| err.to_string())?;
    let raw = versions
        .scrcpy
        .strip_prefix("scrcpy ")
        .unwrap_or(&versions.scrcpy);
    Ok(raw.split_whitespace().next().unwrap_or(raw).to_owned())
}

pub fn parse_tag(json: &str) -> Option<String> {
    let key = "\"tag_name\"";
    let start = json.find(key)? + key.len();
    let rest = json[start..].trim_start().strip_prefix(':')?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_owned())
}

pub fn expected_sha(sums: &str, filename: &str) -> Option<String> {
    sums.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let hash = fields.next()?;
        let name = fields.next()?;
        (name.trim_start_matches('*') == filename).then(|| hash.to_ascii_lowercase())
    })
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    let parse = |value: &str| -> Vec<u32> {
        value
            .split('.')
            .map(|part| part.parse::<u32>().unwrap_or(0))
            .collect()
    };
    let mut latest = parse(latest);
    let mut current = parse(current);
    let len = latest.len().max(current.len());
    latest.resize(len, 0);
    current.resize(len, 0);
    latest > current
}

fn tarball_name(version: &str) -> String {
    format!("scrcpy-linux-x86_64-v{version}.tar.gz")
}

fn tools_dir() -> PathBuf {
    glib::user_data_dir().join(config::APP_ID).join("tools")
}

fn curl(args: &[&str]) -> Result<String, String> {
    let output = Command::new("curl")
        .args(args)
        .output()
        .map_err(|err| format!("curl: {err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(if stderr.is_empty() {
            format!("curl exited with {}", output.status)
        } else {
            stderr
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run(program: &str, args: &[&str]) -> Result<(), String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|err| format!("{program}: {err}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(if stderr.is_empty() {
            format!("{program} exited with {}", output.status)
        } else {
            stderr
        })
    }
}

fn sha256_of(path: &Path) -> Result<String, String> {
    let output = Command::new("sha256sum")
        .arg(path)
        .output()
        .map_err(|err| format!("sha256sum: {err}"))?;
    if !output.status.success() {
        return Err("sha256sum failed".to_owned());
    }
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .map(|hash| hash.to_ascii_lowercase())
        .ok_or_else(|| "sha256sum produced no hash".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_release_tag() {
        let json = r#"{
  "url": "https://api.github.com/repos/Genymobile/scrcpy/releases/123",
  "tag_name": "v5.0.1",
  "name": "scrcpy 5.0.1"
}"#;
        assert_eq!(parse_tag(json).as_deref(), Some("v5.0.1"));
    }

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("5.0.1", "5.0"));
        assert!(is_newer("5.10", "5.9"));
        assert!(!is_newer("5.0", "5.0"));
        assert!(!is_newer("4.9", "5.0"));
    }

    #[test]
    fn finds_the_checksum_for_the_linux_tarball() {
        let sums = "\
1111111111111111111111111111111111111111111111111111111111111111  scrcpy-linux-x86_64-v5.0.1.tar.gz
2222222222222222222222222222222222222222222222222222222222222222  scrcpy-server-v5.0.1
";
        assert_eq!(
            expected_sha(sums, "scrcpy-linux-x86_64-v5.0.1.tar.gz").as_deref(),
            Some("1111111111111111111111111111111111111111111111111111111111111111")
        );
        assert_eq!(expected_sha(sums, "missing.tar.gz"), None);
    }

    #[test]
    fn builds_the_official_tarball_name() {
        assert_eq!(tarball_name("5.0.1"), "scrcpy-linux-x86_64-v5.0.1.tar.gz");
    }
}
