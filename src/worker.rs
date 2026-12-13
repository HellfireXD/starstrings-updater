//! The background workflow: locate environments, update each enabled one,
//! then launch the RSI Launcher. Failures never block the launcher.

use crate::config::{Config, DEFAULT_LAUNCHER};
use crate::detect;
use crate::env::{migrate_legacy, Env};
use crate::ffi::*;
use crate::github::{self, Asset, Release};
use crate::log::{log, unix_now};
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

enum Outcome {
    UpToDate,
    Updated,
    Failed(String),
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
    root: &Config,
    env: &Env,
    dir: &Path,
    rel: &Release,
    manage: Option<usize>,
    tmp_base: &Path,
    lo: i32,
    hi: i32,
) -> Outcome {
    // StarStrings publishes a single package; every environment installs it.
    let want = root.str_or("asset_name", "StarStrings-LIVE.zip");
    let Some(asset) = rel.assets.iter().find(|a| a.name.eq_ignore_ascii_case(&want)) else {
        return Outcome::Failed(format!("release {} has no {want} package", rel.name));
    };
    if is_up_to_date(env, dir, asset) {
        if let Some(keep) = manage {
            if let Err(e) = manage_user_cfg(dir, usercfg::archive_dir(env.name).as_deref(), keep) {
                return Outcome::Failed(e);
            }
        }
        set_status(ui, &format!("{} is up to date.", env.name), hi);
        return Outcome::UpToDate;
    }
    let tmp = tmp_base.join(env.name);
    let result = install(ui, env, dir, &rel.name, asset, tmp_base, &tmp, manage, lo, hi);
    let _ = fs::remove_dir_all(&tmp);
    match result {
        Ok(()) => Outcome::Updated,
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
    let exe = root.str_or("rsi_launcher_exe", DEFAULT_LAUNCHER);
    let path = Path::new(&exe);
    if !path.is_file() {
        return Err(format!("RSI Launcher not found at {exe}"));
    }
    let mut cmd = Command::new(path);
    if let Some(dir) = path.parent() {
        cmd.current_dir(dir);
    }
    cmd.spawn().map(|_| ()).map_err(|e| format!("could not start RSI Launcher: {e}"))
}

fn summarize(results: &[(&str, Outcome)], release_name: &str) -> String {
    results
        .iter()
        .map(|(env, outcome)| match outcome {
            Outcome::Updated => format!("{env} updated to {release_name}"),
            Outcome::UpToDate => format!("{env} is up to date ({release_name})"),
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
    let mut release_name = String::new();

    if enabled.is_empty() {
        set_status(ui, "No environments are enabled. Hold Shift while starting to open settings.", -1);
        pause(2500);
    } else {
        let mut targets: Vec<(&Env, PathBuf)> = Vec::new();
        for e in &enabled {
            match locate_env(ui, e, &envs) {
                Some(p) => targets.push((e, p)),
                None => results.push((e.name, Outcome::Failed("folder not found - hold Shift while starting to choose it".into()))),
            }
        }
        if !targets.is_empty() {
            let manage = decide_user_cfg(ui, &root).then(|| root.max_backups());
            set_status(ui, "Checking GitHub for updates...", 15);
            match github::fetch_release(&root) {
                Err(e) => {
                    for (env, _) in &targets {
                        results.push((env.name, Outcome::Failed(e.clone())));
                    }
                }
                Ok(rel) => {
                    let tmp = std::env::temp_dir().join(format!("StarStringsUpdater-{}-{}", std::process::id(), unix_now()));
                    let n = targets.len() as i32;
                    for (i, (env, dir)) in targets.iter().enumerate() {
                        let (lo, hi) = (15 + 80 * i as i32 / n, 15 + 80 * (i as i32 + 1) / n);
                        results.push((env.name, process_env(ui, &root, env, dir, &rel, manage, &tmp, lo, hi)));
                    }
                    let _ = fs::remove_dir_all(&tmp);
                    release_name = rel.name;
                }
            }
        }
    }

    if !results.is_empty() {
        let summary = summarize(&results, &release_name);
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
