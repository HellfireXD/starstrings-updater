//! USER.cfg handling: only the `g_language` line is ever touched.

use crate::util::io_err;
use std::fs;
use std::path::{Path, PathBuf};

const LANGUAGE_LINE: &str = "g_language = english";

/// For a `g_language = <value>` line, whether the value is already `english`;
/// `None` if the line is not a `g_language` setting (comments don't match).
fn language_line_is_english(line: &[u8]) -> Option<bool> {
    let line = line.trim_ascii_start();
    let name = b"g_language";
    if line.len() < name.len() || !line[..name.len()].eq_ignore_ascii_case(name) {
        return None;
    }
    let rest = line[name.len()..].trim_ascii_start();
    let value = rest.strip_prefix(b"=")?;
    Some(value.trim_ascii().eq_ignore_ascii_case(b"english"))
}

/// Return the new contents of USER.cfg, or `None` if it needs no change.
/// Only `g_language` lines are touched; every other byte is preserved,
/// including line endings, encoding and any other customizations.
pub fn apply_language_setting(data: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(data.len() + 32);
    let mut found = false;
    let mut changed = false;
    for raw in data.split_inclusive(|&b| b == b'\n') {
        let body_len = raw.trim_ascii_end().len();
        let (body, eol) = raw.split_at(body_len);
        match language_line_is_english(body) {
            Some(false) => {
                found = true;
                changed = true;
                out.extend_from_slice(LANGUAGE_LINE.as_bytes());
                out.extend_from_slice(eol);
            }
            Some(true) => {
                found = true;
                out.extend_from_slice(raw);
            }
            None => out.extend_from_slice(raw),
        }
    }
    if !found {
        let eol: &[u8] = if data.is_empty() || data.windows(2).any(|w| w == b"\r\n") {
            b"\r\n"
        } else if data.contains(&b'\n') {
            b"\n"
        } else {
            b"\r\n"
        };
        if !data.is_empty() && !data.ends_with(b"\n") {
            out.extend_from_slice(eol);
        }
        out.extend_from_slice(LANGUAGE_LINE.as_bytes());
        out.extend_from_slice(eol);
        changed = true;
    }
    changed.then_some(out)
}

/// True if the two files differ in anything other than `g_language` lines.
fn differs_beyond_language(a: &[u8], b: &[u8]) -> bool {
    let strip = |d: &[u8]| -> Vec<u8> {
        d.split_inclusive(|&c| c == b'\n')
            .filter(|raw| language_line_is_english(raw.trim_ascii_end()).is_none())
            .flatten()
            .copied()
            .collect()
    };
    strip(a) != strip(b)
}

/// All `user.backup-YYYYMMDD.cfg` files in the folder, oldest first (dates sort as text).
fn list_backups(live: &Path) -> Vec<std::path::PathBuf> {
    let mut found: Vec<(String, std::path::PathBuf)> = fs::read_dir(live)
        .map(|rd| rd.flatten().collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|e| {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            let ok = n.len() == "user.backup-YYYYMMDD.cfg".len()
                && n.starts_with("user.backup-")
                && n.ends_with(".cfg")
                && n["user.backup-".len()..n.len() - ".cfg".len()].bytes().all(|c| c.is_ascii_digit());
            ok.then(|| (n, e.path()))
        })
        .collect();
    found.sort();
    found.into_iter().map(|(_, p)| p).collect()
}

/// Where older backups are archived for an environment (`LIVE`, `HOTFIX`,
/// `PTU`, `EPTU`):
/// `%APPDATA%\Code\User\StarStringsUpdater\<ENV>`.
pub fn archive_dir(env: &str) -> Option<PathBuf> {
    std::env::var_os("APPDATA")
        .map(|a| PathBuf::from(a).join("Code").join("User").join("StarStringsUpdater").join(env))
}

/// Delete the oldest backups in `dir` so that at most `max` remain.
fn prune_dir(dir: &Path, max: usize) {
    let backups = list_backups(dir);
    let excess = backups.len().saturating_sub(max);
    for old in backups.into_iter().take(excess) {
        let _ = fs::remove_file(old);
    }
}

fn move_file(from: &Path, to: &Path) -> std::io::Result<()> {
    if fs::rename(from, to).is_ok() {
        return Ok(());
    }
    // e.g. the game is on a different drive than %APPDATA%
    fs::copy(from, to)?;
    fs::remove_file(from)
}

/// Keep only the newest backup next to USER.cfg and move the older ones into
/// `archive`, then delete the oldest so at most `keep` backups exist in total.
/// A backup that can't be moved is left where it is; nothing is deleted unless
/// it falls outside the limit.
fn rotate_backups(live: &Path, archive: Option<&Path>, keep: usize) {
    let keep = keep.max(1);
    let Some(archive) = archive else {
        prune_dir(live, keep);
        return;
    };
    let in_folder = list_backups(live);
    if in_folder.len() > 1 && fs::create_dir_all(archive).is_ok() {
        for old in &in_folder[..in_folder.len() - 1] {
            if let Some(name) = old.file_name() {
                let _ = move_file(old, &archive.join(name));
            }
        }
    }
    let still_in_folder = list_backups(live).len();
    prune_dir(archive, keep.saturating_sub(still_in_folder));
}

/// The newest backup, in the folder or the archive.
fn newest_backup(live: &Path, archive: Option<&Path>) -> Option<PathBuf> {
    let mut all = list_backups(live);
    if let Some(a) = archive {
        all.extend(list_backups(a));
    }
    all.into_iter().max_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()))
}

/// `user.backup-YYYYMMDD.cfg` (local date) next to USER.cfg.
fn backup_path(live: &Path) -> std::path::PathBuf {
    live.join(format!("user.backup-{}.cfg", crate::log::local_date_compact()))
}

/// Make sure USER.cfg sets `g_language = english`, touching nothing else.
/// The newest backup stays next to USER.cfg, older ones are archived in
/// `archive`, and at most `keep` backups are retained in total.
pub fn manage_user_cfg(live: &Path, archive: Option<&Path>, keep: usize) -> Result<(), String> {
    update_user_cfg(live, archive)?;
    rotate_backups(live, archive, keep);
    Ok(())
}

fn update_user_cfg(live: &Path, archive: Option<&Path>) -> Result<(), String> {
    let target = live.join("USER.cfg");
    let data = match fs::read(&target) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(io_err("read USER.cfg", &e)),
    };
    let Some(new) = apply_language_setting(&data) else {
        return Ok(());
    };
    // Keep a copy of the file exactly as it was, so the change can always be undone.
    // Compare with the most recent backup, whatever its age: a new backup is only
    // worth making if something other than our own g_language line has changed.
    let needs_backup = !data.is_empty()
        && match newest_backup(live, archive).and_then(|p| fs::read(p).ok()) {
            Some(existing) => differs_beyond_language(&existing, &data),
            None => true,
        };
    if needs_backup {
        fs::write(backup_path(live), &data).map_err(|e| io_err("back up USER.cfg", &e))?;
    }
    fs::write(&target, &new).map_err(|e| io_err("write USER.cfg", &e))?;
    // Read it back; if it isn't exactly what we meant to write, restore the original.
    if fs::read(&target).ok().as_deref() != Some(new.as_slice()) {
        let _ = fs::write(&target, &data);
        return Err("USER.cfg did not save correctly - the original was restored".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_file_is_preserved_and_backed_up() {
        let dir = std::env::temp_dir().join(format!("ss-usercfg-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut original = String::new();
        for i in 0..300 {
            original.push_str(&format!("; comment {i}\r\nsetting_{i} = {i}\r\n\r\n"));
        }
        fs::write(dir.join("USER.cfg"), &original).unwrap();

        manage_user_cfg(&dir, None, 3).unwrap();

        let after = fs::read_to_string(dir.join("USER.cfg")).unwrap();
        assert_eq!(after, format!("{original}g_language = english\r\n"));
        let backup = backup_path(&dir);
        let name = backup.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("user.backup-") && name.ends_with(".cfg") && name.len() == "user.backup-YYYYMMDD.cfg".len(), "{name}");
        assert_eq!(fs::read_to_string(&backup).unwrap(), original);
        // already english: no rewrite, no change
        manage_user_cfg(&dir, None, 3).unwrap();
        assert_eq!(fs::read_to_string(dir.join("USER.cfg")).unwrap(), after);

        // Only the language line differs from today's backup: the backup is left alone.
        let changed_lang = after.replace("g_language = english", "g_language = german");
        fs::write(dir.join("USER.cfg"), &changed_lang).unwrap();
        manage_user_cfg(&dir, None, 3).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), original);
        assert_eq!(fs::read_to_string(dir.join("USER.cfg")).unwrap(), after);

        // Another setting changed since the backup: a fresh backup of the current file is taken.
        let edited = changed_lang.replace("setting_5 = 5", "setting_5 = 500");
        fs::write(dir.join("USER.cfg"), &edited).unwrap();
        manage_user_cfg(&dir, None, 3).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), edited);
        assert!(fs::read_to_string(dir.join("USER.cfg")).unwrap().contains("setting_5 = 500"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_backup_is_compared_by_content_not_date() {
        let dir = std::env::temp_dir().join(format!("ss-usercfg-old-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let base = "r_width = 1920\r\nr_height = 1080\r\n";
        // A backup from long ago that matches the current file apart from the language line.
        let old = dir.join("user.backup-20200101.cfg");
        fs::write(&old, format!("{base}g_language = german\r\n")).unwrap();
        fs::write(dir.join("USER.cfg"), base).unwrap();

        manage_user_cfg(&dir, None, 3).unwrap();
        assert!(!backup_path(&dir).exists(), "no new backup when only our line differs");
        assert_eq!(fs::read_to_string(dir.join("USER.cfg")).unwrap(), format!("{base}g_language = english\r\n"));

        // Something else changes: now a new, dated backup is made and the old one is kept.
        let edited = format!("r_width = 2560\r\nr_height = 1080\r\ng_language = german\r\n");
        fs::write(dir.join("USER.cfg"), &edited).unwrap();
        manage_user_cfg(&dir, None, 3).unwrap();
        assert_eq!(fs::read_to_string(backup_path(&dir)).unwrap(), edited);
        assert!(old.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_newest_backups_are_kept() {
        let dir = std::env::temp_dir().join(format!("ss-usercfg-prune-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        for d in ["20200101", "20200202", "20200303", "20200404", "20200505"] {
            fs::write(dir.join(format!("user.backup-{d}.cfg")), format!("old {d}")).unwrap();
        }
        fs::write(dir.join("user.backup-notes.cfg"), "not a dated backup").unwrap(); // never touched
        fs::write(dir.join("USER.cfg"), "r_width = 1\r\n").unwrap(); // differs from the newest backup

        manage_user_cfg(&dir, None, 3).unwrap();

        let names: Vec<String> = list_backups(&dir).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(names.contains(&format!("user.backup-{}.cfg", crate::log::local_date_compact())), "{names:?}");
        assert!(names.contains(&"user.backup-20200505.cfg".to_string()), "{names:?}");
        assert!(!names.contains(&"user.backup-20200101.cfg".to_string()), "{names:?}");
        assert!(dir.join("user.backup-notes.cfg").exists());

        // A higher limit keeps more; limit 1 keeps only the newest.
        manage_user_cfg(&dir, None, 1).unwrap();
        assert_eq!(list_backups(&dir).len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn older_backups_move_to_the_archive() {
        let base = std::env::temp_dir().join(format!("ss-usercfg-archive-{}", std::process::id()));
        let (dir, archive) = (base.join("game"), base.join("appdata").join("PTU"));
        fs::create_dir_all(&dir).unwrap();
        for d in ["20200101", "20200202", "20200303"] {
            fs::write(dir.join(format!("user.backup-{d}.cfg")), format!("old {d}")).unwrap();
        }
        fs::write(dir.join("USER.cfg"), "r_width = 1\r\n").unwrap(); // differs, so today's backup is made
        let today = format!("user.backup-{}.cfg", crate::log::local_date_compact());
        let names = |d: &Path| -> Vec<String> {
            list_backups(d).iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
        };

        manage_user_cfg(&dir, Some(&archive), 3).unwrap();
        // Only the newest is left next to USER.cfg; the two before it are archived; the oldest is deleted.
        assert_eq!(names(&dir), vec![today.clone()]);
        assert_eq!(names(&archive), vec!["user.backup-20200202.cfg", "user.backup-20200303.cfg"]);
        assert_eq!(fs::read_to_string(archive.join("user.backup-20200303.cfg")).unwrap(), "old 20200303");

        // The archive counts when looking for the newest backup: unchanged apart from our line = no new backup.
        fs::write(dir.join("USER.cfg"), "r_width = 1\r\n").unwrap();
        fs::remove_file(dir.join(&today)).unwrap(); // pretend the folder copy was deleted
        fs::write(archive.join("user.backup-20200303.cfg"), "r_width = 1\r\ng_language = german\r\n").unwrap();
        manage_user_cfg(&dir, Some(&archive), 3).unwrap();
        assert!(names(&dir).is_empty(), "{:?}", names(&dir));

        // A lower limit trims the archive.
        fs::write(dir.join("USER.cfg"), "r_width = 2\r\n").unwrap();
        manage_user_cfg(&dir, Some(&archive), 1).unwrap();
        assert_eq!(names(&dir), vec![today]);
        assert!(names(&archive).is_empty(), "{:?}", names(&archive));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn user_cfg_only_touches_language_line() {
        let a = |s: &str| apply_language_setting(s.as_bytes()).map(|v| String::from_utf8(v).unwrap());
        // missing / empty file
        assert_eq!(a(""), Some("g_language = english\r\n".into()));
        // append, preserving everything and the file's line-ending style
        assert_eq!(a("r_width = 1\nr_height = 2"), Some("r_width = 1\nr_height = 2\ng_language = english\n".into()));
        assert_eq!(a("r_width = 1\r\n"), Some("r_width = 1\r\ng_language = english\r\n".into()));
        // commented-out setting is not a g_language setting
        assert_eq!(a("-- g_language = german\r\n"), Some("-- g_language = german\r\ng_language = english\r\n".into()));
        // already english (any spacing/case): untouched
        assert_eq!(a("x = 1\r\n  G_Language=English \r\ny = 2\r\n"), None);
        // other language: only that line changes
        assert_eq!(
            a("x = 1\r\ng_language = german\r\ny = 2\r\n"),
            Some("x = 1\r\ng_language = english\r\ny = 2\r\n".into())
        );
        // non-UTF-8 bytes elsewhere survive untouched
        let mut data = vec![0xEF, 0xBB, 0xBF, 0xE9, b'\n'];
        data.extend_from_slice(b"g_language = fr\n");
        let out = apply_language_setting(&data).unwrap();
        assert_eq!(&out[..5], &[0xEF, 0xBB, 0xBF, 0xE9, b'\n']);
        assert_eq!(&out[5..], b"g_language = english\n");
    }
}
