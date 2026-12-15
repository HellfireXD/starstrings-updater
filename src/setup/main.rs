#![windows_subsystem = "windows"]
#![allow(dead_code)] // the shared modules below are only partly used here
//! StarStrings Updater Setup: installs, updates and uninstalls the updater.
//! It embeds `starstrings-updater.exe`, copies it to its own folder, adds Start
//! Menu shortcuts and an "Apps & features" entry, and removes all of that (and
//! the updater's settings) again on uninstall.
//!
//! Besides the window it understands a few internal arguments, used when it
//! starts a copy of itself; they are not meant to be typed:
//!   /install-elevated <machine|user> "<dir>" <desktop 0|1>
//!   /uninstall-run    <machine|user> "<dir>" <game files 0|1> <backups 0|1>
//!   /uninstall-elevated  (same arguments)

#[path = "../config.rs"]
mod config;
#[path = "../detect.rs"]
mod detect;
#[path = "../env.rs"]
mod env;
#[path = "../ffi.rs"]
mod ffi;
#[path = "../log.rs"]
mod log;
#[path = "../ui.rs"]
mod ui;
#[path = "../usercfg.rs"]
mod usercfg;
#[path = "../util.rs"]
mod util;

mod install;
mod process;
mod shortcut;
mod window;

use install::Scope;
use std::path::PathBuf;

fn parse_scope(s: &str) -> Scope {
    if s == "machine" {
        Scope::Machine
    } else {
        Scope::User
    }
}

fn flag(args: &[String], i: usize) -> bool {
    args.get(i).map(|a| a == "1").unwrap_or(false)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(|a| a.to_ascii_lowercase()).unwrap_or_default();
    let code = match cmd.as_str() {
        // Elevated helper: do the work, report problems, exit with a status.
        "/install-elevated" if args.len() >= 4 => {
            let dir = PathBuf::from(&args[2]);
            match install::perform_install(parse_scope(&args[1]), &dir, flag(&args, 3)) {
                Ok(()) => 0,
                Err(e) => {
                    ui::message_box(std::ptr::null_mut(), &format!("Setup could not finish:\n\n{e}"), ffi::MB_OK | ffi::MB_ICONWARNING);
                    1
                }
            }
        }
        "/uninstall-elevated" if args.len() >= 5 => {
            let dir = PathBuf::from(&args[2]);
            match install::perform_uninstall(parse_scope(&args[1]), &dir, flag(&args, 3), flag(&args, 4)) {
                Ok(w) => {
                    if !w.is_empty() {
                        ui::message_box(std::ptr::null_mut(), &format!("Some parts could not be removed:\n- {}", w.join("\n- ")), ffi::MB_OK | ffi::MB_ICONWARNING);
                    }
                    0
                }
                Err(e) => {
                    ui::message_box(std::ptr::null_mut(), &format!("Uninstall could not finish:\n\n{e}"), ffi::MB_OK | ffi::MB_ICONWARNING);
                    1
                }
            }
        }
        // Runs from a temporary copy of the setup, so the install folder (which
        // holds the setup the user started) can be deleted.
        "/uninstall-run" if args.len() >= 5 => {
            process::uninstall_run(parse_scope(&args[1]), PathBuf::from(&args[2]), flag(&args, 3), flag(&args, 4));
            0
        }
        _ => {
            ui::init();
            window::run();
            0
        }
    };
    std::process::exit(code);
}
