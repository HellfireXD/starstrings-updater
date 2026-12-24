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

## Download and use

1. Download `StarStrings-Updater-Setup.exe` (recommended) or the portable `starstrings-updater.exe` (or the `.zip`) from the [latest release](https://github.com/HellfireXD/starstrings-updater/releases/latest). Each file has a matching `.sha256` you can check it against. From v0.2.3 onward, releases also carry a signed [build attestation](https://docs.github.com/en/actions/security-for-github-actions/using-artifact-attestations/using-artifact-attestations-to-establish-provenance-for-builds) proving the file was built by this repository's workflow; check it with `gh attestation verify StarStrings-Updater-Setup.exe --repo HellfireXD/starstrings-updater`. The exe itself is not code-signed yet, so Windows SmartScreen may warn on first run. Code signing is planned for a future release; until then, the checksums and attestation above are the way to confirm a download is genuine.
2. Run the setup. It installs for you only by default (no administrator permission), or for all users if you choose that. It adds two Start Menu shortcuts, **StarStrings Updater** and **StarStrings Updater Settings**, and an entry in Windows **Apps & features**. Or skip the setup: the portable exe runs from anywhere.
3. Start **StarStrings Updater** from the Start Menu instead of starting the RSI Launcher directly: it updates StarStrings first, then opens the launcher for you.
4. The first time, it may ask for your Star Citizen folder and whether it may set `g_language = english` in `USER.cfg`.

Requires Windows 10 (version 1607) or newer. It uses the `curl.exe` and `tar.exe` that come with Windows. The exe is not code-signed, so Windows SmartScreen may warn the first time you run it.

## Credits

All of the localization work is **[MrKraken](https://github.com/MrKraken)**'s. This updater only downloads and installs the releases of **[MrKraken/StarStrings](https://github.com/MrKraken/StarStrings)** and ships none of its content. Thank you, MrKraken, for all your hard work on StarStrings and for keeping it going for the community.

Please direct feedback about the translation itself to the StarStrings repository, not here.

## AI Acceptable Usage

This project uses AI tools, and says so openly.

**Where AI was used**

- The logo and application icon were generated with Google Gemini's Nano Banana 3 image model.
- Much of the code, and some of the documentation, was written with the help of [Claude Code](https://claude.com/claude-code) (Anthropic).

**What counts as acceptable use here**

- **A human is accountable.** AI-assisted changes are reviewed, built and tested by a person before they are merged. The maintainer is responsible for everything in this repository, whoever or whatever drafted it.
- **Disclosure.** AI use is disclosed in this README, and commits made with Claude Code carry a `Co-Authored-By` line. Contributors should mention in their pull request if AI wrote a substantial part of it.
- **No StarStrings content.** AI is never used to generate, alter or redistribute StarStrings translations. That work belongs to [MrKraken](https://github.com/MrKraken). The updater only downloads the official releases.
- **No secrets or private data.** Credentials, tokens and personal information are never given to AI tools.
- **No unvetted code.** Generated code must be understood by whoever submits it. Do not submit output you could not explain or maintain.
- **Respect others' rights.** AI output must not knowingly copy code, art or text that is incompatible with this project's GPL-2.0 license or that belongs to someone else, including Cloud Imperium's assets.
- **Art is limited to branding.** Generated images are used only for the logo and icon, not to imitate official Star Citizen artwork.

## What it does

1. For each enabled environment (**LIVE** by default; **HOTFIX**, **PTU** and **EPTU** are opt-in), finds the Star Citizen folder: saved setting, then sibling environment folders, then a scan of drives `C:` to `Z:`, then (for LIVE) a folder picker.
2. Asks GitHub which StarStrings releases exist (one request) and shows which release each environment gets.
3. For each environment where a new release is available, installs the matching build. StarStrings keeps one release per build under a fixed tag: `latest` (LIVE, `StarStrings-LIVE.zip`) and `latest-ptu` (PTU, `StarStrings-PTU.zip`); an EPTU build (`latest-eptu`, `StarStrings-EPTU.zip`) would be used too if StarStrings ever publishes one. HOTFIX has no build of its own and uses the LIVE one (see [HOTFIX](#hotfix)). Each other environment uses the build with its own tag, unless that build is missing or more than a week older than the next lower environment's (so a LIVE hotfix a few days after a PTU build does not push PTU off its own file, but a PTU build left behind for weeks does). In those cases it uses the most recent build instead, and the summary says which one it used, for example "- LIVE build". An environment never takes a build from a higher one, so with no EPTU build, EPTU gets whichever of LIVE and PTU is newer. Each package is downloaded once per run, its SHA-256 is checked against the digest GitHub publishes, and `Data` is copied into each environment's folder.4. If you agree, creates or updates `USER.cfg` so it contains `g_language = english`. The updater asks the first time, with a **Remember this choice** checkbox. It only ever touches the `g_language` line: it appends `g_language = english` if there isn't one, or changes just that line if it's set to another language. The rest of an existing `USER.cfg` (your other settings, comments, line endings) is left byte-for-byte as it was, and the file is only written if something actually needs to change. A missing `USER.cfg` is created containing just that one line. Whenever it changes an existing `USER.cfg` it first saves the previous contents next to it as `user.backup-YYYYMMDD.cfg` (today's date). It compares with your most recent backup, however old, and only makes a new one if something other than the `g_language` line has changed since. Only the newest backup stays next to `USER.cfg`; older ones are moved to `%APPDATA%\Code\User\StarStringsUpdater\<ENV>` (`LIVE`, `HOTFIX`, `PTU` or `EPTU`). In total only the newest 6 are kept (the one next to `USER.cfg` plus 5 archived) (change this in the settings window, 1 to 99), and the oldest are deleted, and checks the saved file afterwards (restoring the original if anything looks wrong).
5. Launches the RSI Launcher (can be turned off).

If anything fails, it shows a short message and still launches the RSI Launcher. Problems it can recognise get a plain explanation: GitHub rate limit, no internet connection, or files locked by the game or launcher. A log of the last run is written to `%LOCALAPPDATA%\StarStringsUpdater\last-run.log`.

The windows follow your Windows light/dark setting and are DPI aware.

## Installing, updating and uninstalling

`StarStrings-Updater-Setup.exe` does all three. It opens with an **Install / Update** or **Uninstall** choice.

- **Install** goes to `%LOCALAPPDATA%\Programs\StarStrings Updater` for just you, or `C:\Program Files\StarStrings Updater` for all users (Windows asks for administrator permission). You can pick another folder, and tick **Create a desktop shortcut** if you want one (off by default).
- **Update**: run a newer setup over an existing install. It finds the existing install, keeps its folder and who it is installed for, replaces the program and updates the version shown in Apps & features. If the updater is running it asks you to close it first.
- **Uninstall** (from the setup, or from Apps & features) removes the program, the Start Menu shortcuts, the updater's settings in the registry and its log. Two extra choices are **off by default** and so are left alone: removing the StarStrings files from your Star Citizen folders, and deleting your archived `USER.cfg` backups.

Settings are stored per Windows user, so an all-users install keeps each person's own settings; an all-users uninstall can only remove the settings of the user who runs it.

## Settings window

Hold **Shift** while starting the updater, or use the **StarStrings Updater Settings** Start Menu shortcut (it starts the exe with `/settings`), to open the settings window instead of running straight away. Nothing changes until you click **Save** or **Update & Launch**. For each of LIVE, HOTFIX, PTU and EPTU it shows the folder and what is installed, and offers:

- **Browse...** to choose the folder yourself.
- **Enable / Disable.** Disable turns the localization off for that environment: the installed files are renamed to `*.disabled` so the game uses its stock strings, and the updater skips it. Enable puts them back.
- **Uninstall** deletes the files the updater installed (and any folders it leaves empty) and stops updating that environment. It asks first and then happens right away, without **Save**. Your `USER.cfg` is never changed by this.

It also has the **Launch the RSI Launcher after updating** option (turn it off for update-only runs), the launcher's location (**Browse...** to pick `RSI Launcher.exe` if you installed it somewhere else, **Use default** to go back), the `USER.cfg` option, and how many `USER.cfg` backups to keep.

The buttons at the bottom:

- **Update & Launch** (**Update** when the launch option is off) saves your changes and runs the updater straight away.
- **Save** saves your changes and keeps the window open. It is greyed out when there is nothing to save.
- **Close** closes the window without saving.

## Settings (registry)

Settings are stored in the Windows registry under `HKEY_CURRENT_USER\Software\StarStringsUpdater` and are created with defaults on first run. General values:

| Value | Default | Purpose |
|---|---|---|
| `repo_owner` | `MrKraken` | GitHub owner |
| `repo_name` | `StarStrings` | GitHub repository |
| `asset_name` | `StarStrings-LIVE.zip` | The LIVE package name (the default for the LIVE environment) |
| `rsi_launcher_exe` | `C:\Program Files\Roberts Space Industries\RSI Launcher\RSI Launcher.exe` | Launcher to start. Set it here or with **Browse...** in the settings window |
| `manage_user_cfg` | *(not set - you are asked)* | Manage `USER.cfg` (DWORD, `1` or `0`); written when you tick "Remember this choice" |
| `launch_after_run` | `1` | Start the launcher when done (DWORD) |
| `max_user_cfg_backups` | `6` | How many `user.backup-YYYYMMDD.cfg` files to keep per environment in total (the newest in the game folder, the rest archived), 1 to 99 (DWORD) |
| `theme` | `auto` | `auto` (follow Windows), `light` or `dark` |

Per-environment values live under `Environments\LIVE`, `Environments\HOTFIX`, `Environments\PTU` and `Environments\EPTU`:

| Value | Default | Purpose |
|---|---|---|
| `enabled` | `1` for LIVE, `0` for HOTFIX, PTU and EPTU | Update this environment (DWORD) |
| `path` | *(auto-detected)* | The environment's folder |
| `release_tag` | `latest` for LIVE, `latest-hotfix` for HOTFIX, `latest-ptu` for PTU, `latest-eptu` for EPTU | The tag of the StarStrings release built for this environment |
| `asset_name` | `StarStrings-LIVE.zip`, `StarStrings-HOTFIX.zip`, `StarStrings-PTU.zip`, `StarStrings-EPTU.zip` | The package inside that release |
| `use_live_build` | `1` for HOTFIX, `0` for PTU and EPTU (not used for LIVE) | Always install the LIVE build here, whatever this environment's own `release_tag` and `asset_name` say (DWORD) |
| `installed_release`, `installed_sha256`, `installed_uploaded_at`, `installed_on_unix`, `installed_files` | empty | Version tracking and the list of installed files |

To reset everything, delete the registry key. To be asked about `USER.cfg` again, delete just the `manage_user_cfg` value. Settings from v0.1 (a single LIVE install) are migrated automatically.

### HOTFIX

HOTFIX is optional and off by default. It is the `HOTFIX` folder next to `LIVE`, which Star Citizen uses for client-side bug fixes. StarStrings does not publish a separate HOTFIX release, so the updater installs the **LIVE** release there. This works because a hotfix normally changes the game client and not the game data, so the text is the same as in LIVE.

If a HOTFIX build ever does contain different game text, some strings could be wrong or missing until StarStrings updates. If that bothers you, disable HOTFIX in the settings window to go back to the stock text.

The summary shows that the LIVE build was used, for example `HOTFIX updated to SC LIVE Build (...) - LIVE build`. If HOTFIX is enabled but its folder does not exist, the updater skips it and only notes that in the log.

The choice of build is controlled by HOTFIX's `use_live_build` setting, which is `1` by default. Its own `release_tag` and `asset_name` only matter if you set that to `0`, and it still gets the LIVE build if no such release exists.

### PTU and EPTU

These are optional. Which StarStrings build each environment gets:

| Environment | Uses | Falls back to the most recent build when |
|---|---|---|
| LIVE | `latest` (`StarStrings-LIVE.zip`) | never (it is the lowest environment) |
| HOTFIX | the LIVE build, `latest` (`StarStrings-LIVE.zip`) | not applicable (it always uses the LIVE build by default) |
| PTU | `latest-ptu` (`StarStrings-PTU.zip`, which StarStrings flags as a pre-release on GitHub) | the PTU build is missing, or is **more than 7 days older** than the LIVE build |
| EPTU | `latest-eptu` (`StarStrings-EPTU.zip`) if StarStrings publishes one | there is no EPTU build (there is none at the moment), or it is more than 7 days older than the newer of the PTU and LIVE builds |

The one-week gap is there because LIVE can get a hotfix while a PTU build is out: a LIVE build that is only a few days newer does not replace the PTU build, since PTU still has its own file. A PTU build that has been left behind for more than a week does. A build is never taken from a higher environment, so with no EPTU build, EPTU installs whichever of the LIVE and PTU builds is newer; its strings may not match the EPTU build of the game exactly. If an EPTU build is published, it is picked up automatically. The release summary shows which build each environment got, for example `PTU updated to SC LIVE Build (...) - LIVE build`.

To always use the LIVE build in PTU or EPTU, set that environment's `use_live_build` to `1`.
## Building

Requires a Rust toolchain with the MSVC target on Windows. There are no crate dependencies; the app uses only `std`, Win32 FFI, and the `curl.exe` and `tar.exe` that ship with Windows.

```
cargo build --release
cargo test
cargo build --release --features installer --bin starstrings-setup
```

The updater is `target\release\starstrings-updater.exe`. The setup program embeds that exe, so build the updater first, then the setup (`target\release\starstrings-setup.exe`); a plain `cargo build --release` builds only the updater. `build.rs` embeds the icon, version information and application manifest (visual styles, DPI awareness) into it using only `std`, so no resource compiler is needed.

## Releases

GitHub Actions builds and tests every push and pull request (with warnings treated as errors). Pushing a tag that starts with `v` builds a release package and attaches it to that tag's GitHub release:

```
git tag v0.2.0
git push origin v0.2.0
```

The version shown in the exe's Properties comes from `Cargo.toml`, so bump it before tagging. Any version below 1.0 (tags starting with `v0.`) is published as a **pre-release**.

## License

Licensed under the [GNU General Public License, version 2](LICENSE).
