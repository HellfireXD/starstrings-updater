//! The background workflow: locate environments, update each enabled one,
//! then launch the RSI Launcher. Failures never block the launcher.

use crate::config::Config;
use crate::detect;
use crate::env::{migrate_legacy, Env};
use crate::ffi::*;
use crate::github::{self, Asset, Release};
use crate::log::{log, parse_utc, unix_now};
use crate::prompt::decide_user_cfg;
use crate::sha256::sha256_file;
use crate::ui::{set_status, Ui};
use crate::usercfg::{self, manage_user_cfg};
use crate::util::{io_err, short_err};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread;
use std::time::Duration;

/// What happened to one environment. `Updated` and `UpToDate` carry the name
/// of the release, for the summary.
enum Outcome {
    UpToDate(String),
    Updated(String),
    Failed(String),
}

/// The release and package chosen for one environment.
struct Pick<'a> {
    rel: &'a Release,
    asset: &'a Asset,
    /// Shown in the summary: the release name, plus "(LIVE build)" if the
    /// LIVE package is being used in another environment's folder.
    label: String,
}

fn pause(ms: u64) {
    thread::sleep(Duration::from_millis(ms));
}

fn hidden(program: &str) -> Command {
    let mut c = Command::new(program);
    c.creation_flags(CREATE_NO_WINDOW);
    c
}

fn copy_tree(src: &Path, dst: &Path, rel: &str, files: &mut Vec<String>) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| io_err(&format!("create {}", dst.display()), &e))?;
    for entry in fs::read_dir(src).map_err(|e| io_err(&format!("read {}", src.display()), &e))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name();
        let rel_child = format!("{rel}\\{}", name.to_string_lossy());
        let to = dst.join(&name);
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &to, &rel_child, files)?;
        } else {
            fs::copy(entry.path(), &to).map_err(|e| io_err(&format!("copy {}", to.display()), &e))?;
            files.push(rel_child);
        }
    }
    Ok(())
}

/// Find the directory that contains `Data`, at most two levels deep.
fn find_root(dir: &Path, depth: u32) -> Option<PathBuf> {
    if dir.join("Data").is_dir() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    for e in fs::read_dir(dir).ok()?.flatten() {
        if e.path().is_dir() {
            if let Some(r) = find_root(&e.path(), depth - 1) {
                return Some(r);
            }
        }
    }
    None
}

fn is_up_to_date(env: &Env, dir: &Path, asset: &Asset) -> bool {
    if !dir.join("Data").join("Localization").join("english").join("global.ini").is_file() {
        return false;
    }
    if !asset.digest.is_empty() {
        return asset.digest.eq_ignore_ascii_case(env.s("installed_sha256").trim());
    }
    let installed = env.s("installed_uploaded_at");
    !installed.is_empty() && installed == asset.updated_at
}

#[allow(clippy::too_many_arguments)]
fn install(
    ui: Ui,
    env: &Env,
    dir: &Path,
    rel_name: &str,
    asset: &Asset,
    shared: &Path, // holds the downloaded package, shared by all environments in this run
    tmp: &Path,    // this environment's scratch folder
    manage: Option<usize>, // Some(n) = manage USER.cfg, keeping n backups
    lo: i32,
    hi: i32,
) -> Result<(), String> {
    let at = |pct: i32| lo + (hi - lo) * pct / 100;
    let name = env.name;
    fs::create_dir_all(tmp).map_err(|e| io_err("create temp folder", &e))?;
    let zip = shared.join(&asset.name);

    // The same package serves every environment, so download it only once.
    if !zip.is_file() {
        let label = format!("Downloading StarStrings update ({name})...");
        set_status(ui, &label, at(0));
        github::download(ui, &label, &asset.url, &zip, asset.size, at(0), at(55))?;
    }

    set_status(ui, &format!("Verifying {name} download (SHA256)..."), at(60));
    let actual = sha256_file(&zip)?;
    if !asset.digest.is_empty() && !actual.eq_ignore_ascii_case(&asset.digest) {
        let _ = fs::remove_file(&zip);
        return Err("SHA256 mismatch - download rejected".into());
    }

    set_status(ui, &format!("Extracting {name} update..."), at(70));
    let extract = tmp.join("extracted");
    fs::create_dir_all(&extract).map_err(|e| io_err("create temp folder", &e))?;
    let out = hidden("tar.exe")
        .arg("-xf")
        .arg(&zip)
        .arg("-C")
        .arg(&extract)
        .output()
        .map_err(|e| format!("tar.exe failed to start: {e}"))?;
    if !out.status.success() {
        return Err(format!("extract failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    let root = find_root(&extract, 2).ok_or("the archive contains no Data folder")?;

    set_status(ui, &format!("Installing into {name}..."), at(85));
    let mut files = Vec::new();
    copy_tree(&root.join("Data"), &dir.join("Data"), "Data", &mut files)?;
    if let Some(keep) = manage {
        manage_user_cfg(dir, usercfg::archive_dir(env.name).as_deref(), keep)?;
    }

    env.cfg.set_str("installed_release", rel_name);
    env.cfg.set_str("installed_sha256", &actual);
    env.cfg.set_str("installed_uploaded_at", &asset.updated_at);
    env.cfg.set_str("installed_on_unix", &unix_now().to_string());
    env.set_manifest(&files);
    log(&format!("{name}: installed {} files from {}", files.len(), asset.name));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn process_env(
    ui: Ui,
    env: &Env,
    dir: &Path,
    pick: &Pick,
    manage: Option<usize>,
    tmp_base: &Path,
    lo: i32,
    hi: i32,
) -> Outcome {
    let (rel, asset) = (pick.rel, pick.asset);
    if is_up_to_date(env, dir, asset) {
        if let Some(keep) = manage {
            if let Err(e) = manage_user_cfg(dir, usercfg::archive_dir(env.name).as_deref(), keep) {
                return Outcome::Failed(e);
            }
        }
        set_status(ui, &format!("{} is up to date.", env.name), hi);
        return Outcome::UpToDate(pick.label.clone());
    }
    let tmp = tmp_base.join(env.name);
    let result = install(ui, env, dir, &rel.name, asset, tmp_base, &tmp, manage, lo, hi);
    let _ = fs::remove_dir_all(&tmp);
    match result {
        Ok(()) => Outcome::Updated(pick.label.clone()),
        Err(e) => Outcome::Failed(e),
    }
}

fn locate_env(ui: Ui, env: &Env, all: &[Env]) -> Option<PathBuf> {
    set_status(ui, &format!("Locating Star Citizen {}...", env.name), 5);
    if let Some(p) = detect::locate(env, all) {
        log(&format!("{}: {}", env.name, p.display()));
        return Some(p);
    }
    if env.name == "LIVE" {
        set_status(ui, "Star Citizen not found - please select its folder...", 5);
        let picked = detect::pick_folder(ui.main as Hwnd, "Select your Star Citizen folder (e.g. ...\\StarCitizen\\LIVE)")?;
        let p = detect::normalize(picked, "LIVE");
        env.set_path(&p);
        return Some(p);
    }
    None
}

fn launch(root: &Config) -> Result<(), String> {
    let exe = root.launcher();
    let path = Path::new(&exe);
    if !path.is_file() {
        log(&format!("RSI Launcher not found at {exe}"));
        return Err("RSI Launcher not found - hold Shift while starting to choose it".into());
    }
    let mut cmd = Command::new(path);
    if let Some(dir) = path.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("could not start RSI Launcher: {e}"))
}

fn find_asset<'a>(rel: &'a Release, name: &str) -> Option<&'a Asset> {
    rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case(name))
}

/// One environment's StarStrings build: does its release (tag) exist with the
/// package in it, and when was it published (unix time, 0 = unknown)?
#[derive(Clone, Copy)]
struct Cand {
    available: bool,
    published: i64,
}

/// A build more than this much older than the next lower environment's is
/// considered stale (that environment has moved on).
const STALE_SECS: i64 = 7 * 24 * 3600;

/// The most recently published available build. Ties go to the lower environment.
fn newest(c: &[Cand]) -> Option<usize> {
    (0..c.len()).filter(|&i| c[i].available).max_by_key(|&i| (c[i].published, std::cmp::Reverse(i)))
}

/// Which build environment `me` installs. `c` holds the builds in environment
/// order (see `ENVS`); an environment never takes a build from a higher one.
///
/// - `forced_live` (the `use_live_build` setting) always means the LIVE build.
/// - Otherwise the build with the environment's own tag is used...
/// - ...unless it is more than a week older than the newest lower environment's
///   build, or it does not exist; then the most recent build is used.
fn choose(me: usize, forced_live: bool, c: &[Cand]) -> Option<usize> {
    if forced_live {
        return c[0].available.then_some(0);
    }
    let own = c[me];
    if own.available {
        let stale = newest(&c[..me]).map(|l| c[l].published).is_some_and(|lower| own.published > 0 && lower > 0 && lower - own.published > STALE_SECS);
        if !stale {
            return Some(me);
        }
    }
    newest(&c[..=me])
}

/// Decide, for each environment, which StarStrings release and package it
/// installs (see [`choose`]). StarStrings keeps one release per build under a
/// fixed tag: `latest` (LIVE) and `latest-ptu` (PTU); no HOTFIX or EPTU build exists
/// today, and HOTFIX uses the LIVE one unless its `use_live_build` is turned off.
fn plan<'a>(envs: &[Env], targets: &[(&Env, PathBuf)], releases: &'a [Release]) -> Vec<Result<Pick<'a>, String>> {
    let found: Vec<Option<(&Release, &Asset)>> = envs
        .iter()
        .map(|e| {
            let rel = releases.iter().find(|r| r.tag.eq_ignore_ascii_case(&e.release_tag()))?;
            Some((rel, find_asset(rel, &e.asset_name())?))
        })
        .collect();
    let cands: Vec<Cand> = found
        .iter()
        .map(|f| Cand { available: f.is_some(), published: f.and_then(|(r, _)| parse_utc(&r.published)).unwrap_or(0) })
        .collect();

    targets
        .iter()
        .map(|(env, _)| {
            let me = envs.iter().position(|e| e.name == env.name).unwrap_or(0);
            let j = choose(me, env.use_live_build(), &cands).ok_or_else(|| {
                let wanted = if env.use_live_build() { &envs[0] } else { *env };
                format!("no StarStrings release with a {} package was found (tag {})", wanted.asset_name(), wanted.release_tag())
            })?;
            let (rel, asset) = found[j].expect("a chosen build is available");
            let label = if j == me { rel.name.clone() } else { format!("{} - {} build", rel.name, envs[j].name) };
            Ok(Pick { rel, asset, label })
        })
        .collect()
}
fn summarize(results: &[(&str, Outcome)]) -> String {
    results
        .iter()
        .map(|(env, outcome)| match outcome {
            Outcome::Updated(name) => format!("{env} updated to {name}"),
            Outcome::UpToDate(name) => format!("{env} is up to date ({name})"),
            Outcome::Failed(e) => format!("{env}: {}", short_err(e)),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn run(ui: Ui) {
    let root = Config::root();
    root.init_defaults();
    let envs = Env::all();
    migrate_legacy(&root, &envs[0]);
    for e in &envs {
        e.init_defaults();
    }

    let enabled: Vec<&Env> = envs.iter().filter(|e| e.enabled()).collect();
    let mut results: Vec<(&str, Outcome)> = Vec::new();

    if enabled.is_empty() {
        set_status(ui, "No environments are enabled. Hold Shift while starting to open settings.", -1);
        pause(2500);
    } else {
        let mut targets: Vec<(&Env, PathBuf)> = Vec::new();
        for e in &enabled {
            match locate_env(ui, e, &envs) {
                Some(p) => targets.push((e, p)),
                None if e.may_be_missing() => log(&format!("{}: folder not found, skipped", e.name)),
                None => results.push((e.name, Outcome::Failed("folder not found - hold Shift while starting to choose it".into()))),
            }
        }
        if !targets.is_empty() {
            let manage = decide_user_cfg(ui, &root).then(|| root.max_backups());
            set_status(ui, "Checking GitHub for updates...", 15);
            let fetched = github::fetch_releases(&root);
            let picks = match &fetched {
                Ok(list) => plan(&envs, &targets, list),
                Err(e) => targets.iter().map(|_| Err(e.clone())).collect(),
            };
            let tmp = std::env::temp_dir().join(format!("StarStringsUpdater-{}-{}", std::process::id(), unix_now()));
            let n = targets.len() as i32;
            for (i, ((env, dir), pick)) in targets.iter().zip(&picks).enumerate() {
                let (lo, hi) = (15 + 80 * i as i32 / n, 15 + 80 * (i as i32 + 1) / n);
                let outcome = match pick {
                    Ok(p) => process_env(ui, env, dir, p, manage, &tmp, lo, hi),
                    Err(e) => Outcome::Failed(e.clone()),
                };
                results.push((env.name, outcome));
            }
            let _ = fs::remove_dir_all(&tmp);
        }
    }

    if !results.is_empty() {
        let summary = summarize(&results);
        let failed = results.iter().any(|(_, o)| matches!(o, Outcome::Failed(_)));
        set_status(ui, &summary, 95);
        pause(if failed { 3500 } else { 1500 });
    }

    if root.bool_or("launch_after_run", true) {
        set_status(ui, "Launching RSI Launcher...", 100);
        match launch(&root) {
            Ok(()) => pause(500),
            Err(e) => {
                set_status(ui, &short_err(&e), 100);
                pause(3000);
            }
        }
    } else {
        set_status(ui, "Done.", 100);
        pause(600);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::env::ENVS;

    /// The default environments, with nothing saved.
    fn envs() -> Vec<Env> {
        ENVS.iter().map(|name| Env { name, cfg: Config::null() }).collect()
    }

    fn release(env: &Env, name: &str, published: &str) -> Release {
        let asset = Asset { name: env.asset_name(), url: String::new(), updated_at: String::new(), digest: String::new(), size: 0 };
        Release { tag: env.release_tag(), name: name.into(), published: published.into(), assets: vec![asset] }
    }

    #[test]
    fn hotfix_installs_live_even_when_ptu_is_newer() {
        let envs = envs();
        let releases = [
            release(&envs[0], "Live release", "2026-12-01T00:00:00Z"),
            release(&envs[2], "Ptu release", "2026-12-20T00:00:00Z"),
        ];
        let targets: Vec<(&Env, PathBuf)> = envs.iter().map(|e| (e, PathBuf::new())).collect();
        let labels: Vec<String> = plan(&envs, &targets, &releases).into_iter().map(|p| p.map(|p| p.label).unwrap_or_else(|e| e)).collect();
        assert_eq!(labels, ["Live release", "Live release - LIVE build", "Ptu release", "Ptu release - PTU build"]);
    }

    #[test]
    fn hotfix_never_falls_back_to_ptu() {
        let envs = envs();
        let releases = [release(&envs[2], "Ptu release", "2026-12-20T00:00:00Z")];
        let picks = plan(&envs, &[(&envs[1], PathBuf::new())], &releases);
        let err = picks[0].as_ref().err().expect("there is no LIVE release to install");
        assert!(err.contains(&envs[0].asset_name()), "{err}"); // names the package that is really missing
    }

    const DAY: i64 = 24 * 3600;
    // The choose() tests below use three environments: LIVE, PTU, EPTU.
    fn c(available: bool, days_ago: i64) -> Cand {
        Cand { available, published: 100 * DAY - days_ago * DAY }
    }

    #[test]
    fn live_and_ptu_use_their_own_tag() {
        let all = [c(true, 0), c(true, 1), c(false, 0)];
        assert_eq!(choose(0, false, &all), Some(0));
        assert_eq!(choose(1, false, &all), Some(1));
    }

    #[test]
    fn eptu_without_its_own_tag_takes_the_most_recent() {
        assert_eq!(choose(2, false, &[c(true, 0), c(true, 1), c(false, 0)]), Some(0)); // LIVE is newer
        assert_eq!(choose(2, false, &[c(true, 3), c(true, 1), c(false, 0)]), Some(1)); // PTU is newer
        assert_eq!(choose(2, false, &[c(true, 3), c(false, 0), c(false, 0)]), Some(0)); // only LIVE exists
    }

    #[test]
    fn a_tag_more_than_a_week_behind_the_lower_one_falls_back() {
        // PTU is 8 days older than LIVE: use the most recent (LIVE).
        assert_eq!(choose(1, false, &[c(true, 0), c(true, 8), c(false, 0)]), Some(0));
        // exactly 7 days older is still fine
        assert_eq!(choose(1, false, &[c(true, 0), c(true, 7), c(false, 0)]), Some(1));
        // an EPTU tag compares against the newest lower tag (PTU here)
        assert_eq!(choose(2, false, &[c(true, 0), c(true, 1), c(true, 20)]), Some(0));
        assert_eq!(choose(2, false, &[c(true, 5), c(true, 1), c(true, 4)]), Some(2)); // 3 days behind PTU: fine
        // an own tag that is NEWER than the lower one is never stale
        assert_eq!(choose(1, false, &[c(true, 30), c(true, 0), c(false, 0)]), Some(1));
    }

    #[test]
    fn missing_or_unknown_cases() {
        // own tag missing: most recent of LIVE and PTU
        assert_eq!(choose(1, false, &[c(true, 0), c(false, 0), c(false, 0)]), Some(0));
        // nothing at all
        assert_eq!(choose(1, false, &[c(false, 0), c(false, 0), c(false, 0)]), None);
        // unknown dates are never "stale"
        let unknown = Cand { available: true, published: 0 };
        assert_eq!(choose(1, false, &[c(true, 0), unknown, c(false, 0)]), Some(1));
        // a PTU environment never takes an EPTU build
        assert_eq!(choose(1, false, &[c(false, 0), c(false, 0), c(true, 0)]), None);
    }

    #[test]
    fn use_live_build_forces_live() {
        assert_eq!(choose(1, true, &[c(true, 30), c(true, 0), c(true, 0)]), Some(0));
        assert_eq!(choose(2, true, &[c(true, 30), c(true, 0), c(true, 0)]), Some(0));
        assert_eq!(choose(1, true, &[c(false, 0), c(true, 0), c(true, 0)]), None);
    }
}