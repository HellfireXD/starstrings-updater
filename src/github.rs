//! GitHub release lookup and download via the `curl.exe` that ships with Windows.

use crate::config::Config;
use crate::ffi::CREATE_NO_WINDOW;
use crate::json::{arr_items, json_string, obj_get};
use crate::ui::{set_status, Ui};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

pub const USER_AGENT: &str = concat!("StarStringsUpdater/", env!("CARGO_PKG_VERSION"));

pub struct Asset {
    pub name: String,
    pub url: String,
    pub updated_at: String,
    pub digest: String, // lowercase hex, without the "sha256:" prefix
    pub size: u64,
}

pub struct Release {
    /// The git tag the release is published under, e.g. `latest-ptu`.
    pub tag: String,
    pub name: String,
    /// When the release was published (ISO 8601, UTC), e.g. `2026-12-19T01:05:40Z`.
    pub published: String,
    pub assets: Vec<Asset>,
}

fn hidden(program: &str) -> Command {
    let mut c = Command::new(program);
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

/// Translate curl's stderr into something a player can act on.
fn explain_curl(stderr: &str) -> String {
    let s = stderr.trim();
    let l = s.to_ascii_lowercase();
    if l.contains("error: 403") || l.contains("error: 429") {
        "GitHub rate limit reached - try again in a little while".into()
    } else if l.contains("error: 404") {
        "the release or file was not found on GitHub".into()
    } else if ["could not resolve host", "couldn't connect", "failed to connect", "timed out", "timeout", "ssl connect"]
        .iter()
        .any(|m| l.contains(m))
    {
        "cannot reach GitHub - check your internet connection".into()
    } else {
        format!("GitHub request failed: {s}")
    }
}

fn curl_text(url: &str) -> Result<String, String> {
    let out = hidden("curl.exe")
        .args(["-sS", "-L", "--fail", "--connect-timeout", "15", "--max-time", "45"])
        .args(["-H", &format!("User-Agent: {USER_AGENT}")])
        .args(["-H", "Accept: application/vnd.github+json"])
        .arg(url)
        .output()
        .map_err(|e| format!("curl.exe failed to start: {e}"))?;
    if !out.status.success() {
        return Err(explain_curl(&String::from_utf8_lossy(&out.stderr)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn parse_release(item: &str) -> Release {
    let get = |o: &str, k: &str| obj_get(o, k).map(json_string).unwrap_or_default();
    let tag = get(item, "tag_name");
    let mut name = get(item, "name");
    if name.trim().is_empty() {
        name = tag.clone();
    }
    let mut assets = Vec::new();
    for a in obj_get(item, "assets").map(arr_items).unwrap_or_default() {
        let asset_name = get(a, "name");
        let url = get(a, "browser_download_url");
        if asset_name.is_empty() || url.is_empty() {
            continue;
        }
        let digest = get(a, "digest");
        let digest = digest.strip_prefix("sha256:").unwrap_or(&digest).trim().to_ascii_lowercase();
        assets.push(Asset {
            name: asset_name,
            url,
            updated_at: get(a, "updated_at"),
            digest,
            size: obj_get(a, "size").and_then(|s| s.trim().parse().ok()).unwrap_or(0),
        });
    }
    Release { tag, name, published: get(item, "published_at"), assets }
}

/// Every release of the StarStrings repository, in one request. StarStrings
/// keeps one release per build under a fixed tag (`latest` for LIVE,
/// `latest-ptu` for PTU), so the tags found here say which builds exist.
/// HOTFIX has no release of its own: it uses the LIVE one, because the game
/// data is normally the same.
/// (`/releases/latest` would only ever return LIVE: PTU is flagged as a
/// pre-release.)
pub fn fetch_releases(root: &Config) -> Result<Vec<Release>, String> {
    let owner = root.str_or("repo_owner", "MrKraken");
    let repo = root.str_or("repo_name", "StarStrings");
    let body = curl_text(&format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=30"))?;
    Ok(arr_items(&body).into_iter().map(parse_release).collect())
}
/// Download `url` to `dest`, moving the progress bar from `lo` to `hi` percent.
pub fn download(ui: Ui, label: &str, url: &str, dest: &Path, expected: u64, lo: i32, hi: i32) -> Result<(), String> {
    let mut child = hidden("curl.exe")
        .args(["-sS", "-L", "--fail", "--connect-timeout", "15", "--speed-time", "30", "--speed-limit", "1"])
        .args(["-A", USER_AGENT, "-o"])
        .arg(dest)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("curl.exe failed to start: {e}"))?;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if expected > 0 {
                    let got = fs::metadata(dest).map(|m| m.len()).unwrap_or(0).min(expected);
                    let pct = lo + (got * (hi - lo) as u64 / expected) as i32;
                    set_status(ui, label, pct);
                }
                thread::sleep(Duration::from_millis(150));
            }
            Err(e) => return Err(format!("download: {e}")),
        }
    }
    let out = child.wait_with_output().map_err(|e| format!("download: {e}"))?;
    if !out.status.success() {
        return Err(explain_curl(&String::from_utf8_lossy(&out.stderr)));
    }
    Ok(())
}
