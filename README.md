<p align="center">
  <img src="assets/logo.png" width="256" alt="StarStrings Updater logo">
</p>

# StarStrings Updater

A small, standalone Windows tool that keeps the [StarStrings](https://github.com/MrKraken/StarStrings) Star Citizen localization mod up to date and then launches the RSI Launcher.

> [!IMPORTANT]
> **Made by the Community** - This is an unofficial Star Citizen fan project, not affiliated with the Cloud Imperium group of companies. All content in this repository not authored by its host or users are property of their respective owners.
- The ability to customise your localisation using the extracted global.ini file is intended/authorised by CIG to support community made translations until it is officially integrated. *As this is adding information to an existing, official language, they can ask me to cease distributing it at any time.*
    - *[Star Citizen: Community Localization Update](https://robertsspaceindustries.com/spectrum/community/SC/forum/1/thread/star-citizen-community-localization-update) 2023-10-11*
- Considered as third-party contributions, use at your own discretion
- [RSI Terms of Service](https://robertsspaceindustries.com/en/tos)
- [Translation & Fan Localization Statement](https://support.robertsspaceindustries.com/hc/en-us/articles/360006895793-Star-Citizen-Fankit-and-Fandom-FAQ#h_01JNKSPM7MRSB1WNBW6FGD2H98)

## Credits

All of the localization work is **[MrKraken](https://github.com/MrKraken)**'s. This updater only downloads and installs the releases of **[MrKraken/StarStrings](https://github.com/MrKraken/StarStrings)** and ships none of its content. Thank you, MrKraken, for all your hard work on StarStrings and for keeping it going for the community.

Please direct feedback about the translation itself to the StarStrings repository, not here.

The logo and application icon were generated with Google Gemini's Nano Banana 3 image model.

## What it does

1. Finds your Star Citizen `LIVE` folder (saved setting, then a scan of drives `C:` to `Z:`, then a folder picker).
2. Asks GitHub for the latest StarStrings release.
3. If a new release is available, downloads `StarStrings-LIVE.zip`, verifies its SHA-256 against the digest GitHub publishes, extracts it and copies `Data` into `LIVE`.
4. If you agree, creates or updates `USER.cfg` so it contains `g_language = english`. The updater asks the first time, with a **Remember this choice** checkbox. It only ever touches the `g_language` line: it appends `g_language = english` if there isn't one, or changes just that line if it's set to another language. The rest of an existing `USER.cfg` (your other settings, comments, line endings) is left byte-for-byte as it was, and the file is only written if something actually needs to change. A missing `USER.cfg` is created containing just that one line.
5. Launches the RSI Launcher.

If anything fails, it shows a short message and still launches the RSI Launcher.

## Settings

Settings are stored in the Windows registry under `HKEY_CURRENT_USER\Software\StarStringsUpdater` and are created with defaults on first run:

| Value | Default | Purpose |
|---|---|---|
| `repo_owner` | `MrKraken` | GitHub owner |
| `repo_name` | `StarStrings` | GitHub repository |
| `asset_name` | `StarStrings-LIVE.zip` | Release asset to install |
| `sc_live_dir` | *(auto-detected)* | Star Citizen `LIVE` folder |
| `rsi_launcher_exe` | `C:\Program Files\Roberts Space Industries\RSI Launcher\RSI Launcher.exe` | Launcher to start |
| `manage_user_cfg` | *(not set - you are asked)* | Manage `USER.cfg` (DWORD, `1` or `0`); written when you tick "Remember this choice" |
| `launch_after_run` | `1` | Start the launcher when done (DWORD) |
| `installed_release`, `installed_sha256`, `installed_uploaded_at`, `installed_on_unix` | empty | Version tracking |

To reset everything, delete that registry key. To be asked about `USER.cfg` again, delete just the `manage_user_cfg` value.

## Building

Requires a Rust toolchain with the MSVC target on Windows. There are no crate dependencies; the app uses only `std`, Win32 FFI, and the `curl.exe` and `tar.exe` that ship with Windows.

```
cargo build --release
```

The executable is `target\release\starstrings-updater.exe`.

## License

Licensed under the [GNU General Public License, version 2](LICENSE).
