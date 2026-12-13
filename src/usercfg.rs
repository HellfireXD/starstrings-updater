//! USER.cfg handling: only the `g_language` line is ever touched.

use crate::util::io_err;
use std::fs;
use std::path::Path;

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

/// The newest `user.backup-YYYYMMDD.cfg` in the folder (dates sort as text).
fn latest_backup(live: &Path) -> Option<std::path::PathBuf> {
    fs::read_dir(live)
        .ok()?
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_ascii_lowercase();
            n.len() == "user.backup-YYYYMMDD.cfg".len()
                && n.starts_with("user.backup-")
                && n.ends_with(".cfg")
                && n["user.backup-".len()..n.len() - ".cfg".len()].bytes().all(|c| c.is_ascii_digit())
        })
        .max_by_key(|e| e.file_name().to_string_lossy().to_ascii_lowercase())
        .map(|e| e.path())
}

/// `user.backup-YYYYMMDD.cfg` (local date) next to USER.cfg.
fn backup_path(live: &Path) -> std::path::PathBuf {
    live.join(format!("user.backup-{}.cfg", crate::log::local_date_compact()))
}

/// Make sure USER.cfg sets `g_language = english`, touching nothing else.
pub fn manage_user_cfg(live: &Path) -> Result<(), String> {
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
        && match latest_backup(live).and_then(|p| fs::read(p).ok()) {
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

        manage_user_cfg(&dir).unwrap();

        let after = fs::read_to_string(dir.join("USER.cfg")).unwrap();
        assert_eq!(after, format!("{original}g_language = english\r\n"));
        let backup = backup_path(&dir);
        let name = backup.file_name().unwrap().to_string_lossy().to_string();
        assert!(name.starts_with("user.backup-") && name.ends_with(".cfg") && name.len() == "user.backup-YYYYMMDD.cfg".len(), "{name}");
        assert_eq!(fs::read_to_string(&backup).unwrap(), original);
        // already english: no rewrite, no change
        manage_user_cfg(&dir).unwrap();
        assert_eq!(fs::read_to_string(dir.join("USER.cfg")).unwrap(), after);

        // Only the language line differs from today's backup: the backup is left alone.
        let changed_lang = after.replace("g_language = english", "g_language = german");
        fs::write(dir.join("USER.cfg"), &changed_lang).unwrap();
        manage_user_cfg(&dir).unwrap();
        assert_eq!(fs::read_to_string(&backup).unwrap(), original);
        assert_eq!(fs::read_to_string(dir.join("USER.cfg")).unwrap(), after);

        // Another setting changed since the backup: a fresh backup of the current file is taken.
        let edited = changed_lang.replace("setting_5 = 5", "setting_5 = 500");
        fs::write(dir.join("USER.cfg"), &edited).unwrap();
        manage_user_cfg(&dir).unwrap();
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

        manage_user_cfg(&dir).unwrap();
        assert!(!backup_path(&dir).exists(), "no new backup when only our line differs");
        assert_eq!(fs::read_to_string(dir.join("USER.cfg")).unwrap(), format!("{base}g_language = english\r\n"));

        // Something else changes: now a new, dated backup is made and the old one is kept.
        let edited = format!("r_width = 2560\r\nr_height = 1080\r\ng_language = german\r\n");
        fs::write(dir.join("USER.cfg"), &edited).unwrap();
        manage_user_cfg(&dir).unwrap();
        assert_eq!(fs::read_to_string(backup_path(&dir)).unwrap(), edited);
        assert!(old.exists());
        let _ = fs::remove_dir_all(&dir);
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
