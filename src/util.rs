/// Turn an I/O error into a message a player can act on.
pub fn io_err(what: &str, e: &std::io::Error) -> String {
    match e.raw_os_error() {
        // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION
        Some(5) | Some(32) | Some(33) => format!(
            "{what}: a file is in use or access was denied - close Star Citizen and the RSI Launcher, then try again"
        ),
        _ => format!("{what}: {e}"),
    }
}

/// First line of an error, shortened to fit the status label.
pub fn short_err(e: &str) -> String {
    let line = e.lines().next().unwrap_or("unknown error").trim();
    if line.chars().count() > 90 {
        let cut: String = line.chars().take(87).collect();
        format!("{cut}...")
    } else {
        line.to_string()
    }
}
