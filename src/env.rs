//! Star Citizen environments (LIVE / HOTFIX / PTU / EPTU) and their per-environment
//! settings, stored under `HKCU\Software\StarStringsUpdater\Environments\<NAME>`.

use crate::config::{Config, ROOT};
use crate::util::io_err;
use std::fs;
use std::path::{Path, PathBuf};

/// Lowest first: an environment never takes a build from a higher one, so
/// HOTFIX sits right after LIVE.
pub const ENVS: [&str; 4] = ["LIVE", "HOTFIX", "PTU", "EPTU"];

/// Relative path installed by v0.1, which did not record a file list.
const LEGACY_FILE: &str = "Data\\Localization\\english\\global.ini";
const DISABLED_SUFFIX: &str = ".disabled";

pub struct Env {
    pub name: &'static str,
    pub cfg: Config,
}

impl Env {
    pub fn open(name: &'static str) -> Env {
        Env { name, cfg: Config::open(&format!("{ROOT}\\Environments\\{name}")) }
    }

    pub fn all() -> Vec<Env> {
        ENVS.iter().map(|n| Env::open(n)).collect()
    }

    /// Create every value with its default. LIVE is on by default; the
    /// others are opt-in.
    pub fn init_defaults(&self) {
        self.cfg.bool_or("enabled", self.name == "LIVE");
        // The StarStrings release (git tag) and package that belong to this
        // environment. `use_live_build` always installs the LIVE build instead.
        self.cfg.str_or("release_tag", &self.default_tag());
        self.cfg.str_or("asset_name", &self.default_asset());
        if self.name != "LIVE" {
            self.cfg.bool_or("use_live_build", self.default_use_live_build());
        }
        for k in [
            "path",
            "installed_release",
            "installed_sha256",
            "installed_uploaded_at",
            "installed_on_unix",
            "installed_files",
        ] {
            self.cfg.str_or(k, "");
        }
    }

    pub fn s(&self, key: &str) -> String {
        self.cfg.get_str(key).unwrap_or_default()
    }

    /// StarStrings has no HOTFIX release: HOTFIX is LIVE's game data with
    /// client fixes, so it installs the LIVE build.
    fn default_use_live_build(&self) -> bool {
        self.name == "HOTFIX"
    }

    /// HOTFIX folders come and go with the hotfix, so a missing one is normal
    /// and is skipped instead of being reported as a failure.
    pub fn may_be_missing(&self) -> bool {
        self.name == "HOTFIX"
    }

    fn default_tag(&self) -> String {
        if self.name == "LIVE" { "latest".into() } else { format!("latest-{}", self.name.to_ascii_lowercase()) }
    }

    fn default_asset(&self) -> String {
        if self.name == "LIVE" {
            Config::root().get_str("asset_name").filter(|a| !a.trim().is_empty()).unwrap_or_else(|| "StarStrings-LIVE.zip".into())
        } else {
            format!("StarStrings-{}.zip", self.name)
        }
    }

    /// Tag of the StarStrings release built for this environment.
    pub fn release_tag(&self) -> String {
        let t = self.s("release_tag");
        if t.trim().is_empty() { self.default_tag() } else { t.trim().to_string() }
    }

    /// File name of this environment's package inside that release.
    pub fn asset_name(&self) -> String {
        let a = self.s("asset_name");
        if a.trim().is_empty() { self.default_asset() } else { a.trim().to_string() }
    }
    /// Install the LIVE build here even if this environment has its own.
    pub fn use_live_build(&self) -> bool {
        self.name != "LIVE" && self.cfg.get_dword("use_live_build").map_or(self.default_use_live_build(), |v| v != 0)
    }

    pub fn enabled(&self) -> bool {
        self.cfg.bool_or("enabled", self.name == "LIVE")
    }

    pub fn set_enabled(&self, on: bool) {
        self.cfg.set_dword("enabled", on as u32);
    }

    /// The saved folder, if it still exists.
    pub fn path(&self) -> Option<PathBuf> {
        let p = self.s("path");
        let p = p.trim();
        (!p.is_empty() && Path::new(p).is_dir()).then(|| PathBuf::from(p))
    }

    pub fn set_path(&self, p: &Path) {
        self.cfg.set_str("path", &p.to_string_lossy());
    }

    pub fn is_installed(&self) -> bool {
        !self.s("installed_sha256").is_empty() || !self.s("installed_files").is_empty()
    }

    pub fn set_manifest(&self, files: &[String]) {
        // '|' cannot appear in a Windows path, so it is a safe separator.
        self.cfg.set_str("installed_files", &files.join("|"));
    }

    fn relative_files(&self) -> Vec<String> {
        let raw = self.s("installed_files");
        if !raw.is_empty() {
            return raw.split('|').map(str::to_string).collect();
        }
        if !self.s("installed_sha256").is_empty() {
            return vec![LEGACY_FILE.to_string()];
        }
        Vec::new()
    }

    fn files(&self, dir: &Path) -> Vec<PathBuf> {
        self.relative_files().iter().map(|r| dir.join(r)).collect()
    }

    fn dir_or_err(&self) -> Result<PathBuf, String> {
        self.path().ok_or_else(|| format!("the {} folder was not found", self.name))
    }

    /// Turn the localization off: installed files are renamed to `*.disabled`
    /// so the game falls back to its stock strings, and updates stop.
    pub fn disable(&self) -> Result<(), String> {
        if let Some(dir) = self.path() {
            for f in self.files(&dir) {
                if f.is_file() {
                    let off = disabled_name(&f);
                    let _ = fs::remove_file(&off);
                    fs::rename(&f, &off).map_err(|e| io_err(&format!("disable {}", f.display()), &e))?;
                }
            }
        }
        self.set_enabled(false);
        Ok(())
    }

    /// Reverse of [`disable`]; the next run updates the install if needed.
    pub fn enable(&self) -> Result<(), String> {
        let dir = self.dir_or_err()?;
        for f in self.files(&dir) {
            let off = disabled_name(&f);
            if off.is_file() {
                let _ = fs::remove_file(&f);
                fs::rename(&off, &f).map_err(|e| io_err(&format!("enable {}", f.display()), &e))?;
            }
        }
        self.set_enabled(true);
        Ok(())
    }

    /// Delete the files the updater installed (and folders left empty), forget
    /// the installed version and stop updating this environment. USER.cfg is
    /// not touched.
    pub fn uninstall(&self) -> Result<(), String> {
        if let Some(dir) = self.path() {
            let mut parents: Vec<PathBuf> = Vec::new();
            for f in self.files(&dir) {
                for p in [f.clone(), disabled_name(&f)] {
                    if p.is_file() {
                        fs::remove_file(&p).map_err(|e| io_err(&format!("remove {}", p.display()), &e))?;
                    }
                }
                let mut cur = f.parent().map(Path::to_path_buf);
                while let Some(d) = cur {
                    if d == dir || !d.starts_with(&dir) {
                        break;
                    }
                    parents.push(d.clone());
                    cur = d.parent().map(Path::to_path_buf);
                }
            }
            // Deepest first; remove_dir only succeeds on empty folders.
            parents.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
            parents.dedup();
            for d in parents {
                let _ = fs::remove_dir(&d);
            }
        }
        for k in ["installed_release", "installed_sha256", "installed_uploaded_at", "installed_on_unix", "installed_files"] {
            self.cfg.set_str(k, "");
        }
        self.set_enabled(false);
        Ok(())
    }
}

fn disabled_name(p: &Path) -> PathBuf {
    let mut name = p.file_name().map(|n| n.to_os_string()).unwrap_or_default();
    name.push(DISABLED_SUFFIX);
    p.with_file_name(name)
}

/// v0.1 stored a single LIVE install at the top level of the registry key.
/// Move it into the LIVE environment the first time we see it.
pub fn migrate_legacy(root: &Config, live: &Env) {
    if live.cfg.get_str("path").is_some() {
        return;
    }
    let Some(old) = root.get_str("sc_live_dir").filter(|p| !p.trim().is_empty()) else {
        return;
    };
    live.cfg.set_str("path", &old);
    for k in ["installed_release", "installed_sha256", "installed_uploaded_at", "installed_on_unix"] {
        if let Some(v) = root.get_str(k) {
            live.cfg.set_str(k, &v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An environment with nothing saved, so every setting is its default.
    fn unsaved(name: &'static str) -> Env {
        Env { name, cfg: Config::null() }
    }

    #[test]
    fn hotfix_sits_between_live_and_ptu() {
        assert_eq!(ENVS, ["LIVE", "HOTFIX", "PTU", "EPTU"]);
    }

    #[test]
    fn only_live_is_enabled_by_default() {
        let on: Vec<&str> = ENVS.into_iter().filter(|n| unsaved(n).enabled()).collect();
        assert_eq!(on, ["LIVE"]);
    }

    #[test]
    fn only_hotfix_uses_the_live_build_by_default() {
        let forced: Vec<&str> = ENVS.into_iter().filter(|n| unsaved(n).use_live_build()).collect();
        assert_eq!(forced, ["HOTFIX"]);
    }

    #[test]
    fn only_a_missing_hotfix_folder_is_expected() {
        let quiet: Vec<&str> = ENVS.into_iter().filter(|n| unsaved(n).may_be_missing()).collect();
        assert_eq!(quiet, ["HOTFIX"]);
    }
}
