<div align="center">

<img src="assets/icon.png" alt="Media Key Funnel" width="112" height="112">

# Media Key Funnel

**Your media keys, finally going where you want them.**

Windows sends Play, Next, Previous and Stop to whichever player it feels like.<br>
Media Key Funnel catches those keys and sends them to the **one app you choose**. Nothing else reacts.

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?logo=windows&logoColor=white)](#-install)
[![Version](https://img.shields.io/badge/version-0.99.9-8a7bff)](CHANGELOG.md)
[![Built with Tauri](https://img.shields.io/badge/built%20with-Tauri%20%2B%20Rust-ffc131?logo=tauri&logoColor=white)](https://tauri.app)
[![License: MIT](https://img.shields.io/badge/license-MIT-3ee6d3)](LICENSE)
[![Ko-fi](https://img.shields.io/badge/support-Ko--fi-ff6fae?logo=kofi&logoColor=white)](https://ko-fi.com/cosmingurau)

[**⬇ Download the latest release**](https://github.com/cosmingurau/MediaKeyFunnel/releases/latest)

<br>

<img src="docs/images/hero.png" alt="Media Key Funnel: main window, settings and the switch overlay" width="900">

</div>

<br>

<table>
  <tr>
    <td align="center" width="25%"><b>🎯 One target</b><br><sub>Only the app you pick gets Play, Next, Previous and Stop</sub></td>
    <td align="center" width="25%"><b>⚡ Tiny and fast</b><br><sub>About 6 MB, installer under 2 MB, opens instantly</sub></td>
    <td align="center" width="25%"><b>🔄 Updates itself</b><br><sub>One click in Settings, no browser involved</sub></td>
    <td align="center" width="25%"><b>🔒 Private</b><br><sub>No telemetry, no account, nothing uploaded</sub></td>
  </tr>
</table>

<br>

## 😤 The problem

You probably know the pain. You hit a media key wanting to play your music, and Windows sends it to whatever app you last used AND/OR to whatever app has global keys enabled, often starting ALL at the same time, or even worse... some starting and some stopping, alternatively. And there is no way to make it STOP but by using the app buttons manually, making the media keys completely useless. And this is particularly painful when you are already in another full screen app, and need to alt-tab. I was there. Searched the Internet for YEARS... no actual, proper fix. Gave up on using my beloved media keys. 😔

## 🎯 The fix

BUT IT DOESN'T HAVE TO BE THIS WAY ANYMORE. ✨ Now you can CHOOSE on the fly which app your Media Keys will be Funneled to. Media Key Funnel sits in your tray, catches the media keys system-wide, and delivers them only to the app you picked. Add however many target apps you want, and switch the target with one hotkey, from anywhere.

<br>

## ✨ Features

### Control
- **Only one app gets the media keys.** Spotify, a browser, MusicBee, VLC, heck... Winamp, anything you add. Everything else stays quiet.
- **Right method for each app.** Browsers and Spotify get the Windows media session. MusicBee and foobar2000 get their own command line. Classic players get window messages. Electron players like Feishin, Cider and TIDAL get the hotkey they already listen for. [Details below](#-how-each-app-gets-its-keys).
- **Switch apps from anywhere.** **Ctrl + Alt + PgUp** jumps to the next app on your list. Change the shortcut to anything you like.
- **Only the apps that are open.** Optionally skip apps that aren't running, so one press always lands somewhere useful.

### Feedback you can see (and hear)
- **Overlay.** A small card overlay in the corner shows where your keys went. It never steals focus, ignores clicks, and stays above most games.
- **Sound cue.** An optional soft chime on every target app switch.
- **Speak app name.** Optionally say the app's name out loud with Windows text to speech. Handy in fullscreen games, where overlays can't be drawn.
- **Honest errors.** If something can't work (nothing playing yet, app not running, app not listening), you get a short message that says why, not silence.

### Click, don't just press
- **Clickable media keys** right in the window, with hover and press feedback.
- **Taskbar preview buttons.** Previous, Play/Pause, Next and Stop appear on the taskbar thumbnail, so you can control your music while Media Key Funnel is minimized.
- **A real tray menu.** Dark, rounded, with every app shown by its own coloured icon and a round selection mark. It offers the same switches as Settings (Funnel enabled, Show overlay, Sound cue, Speak app name, Start with Windows). It is drawn by the program itself, so it opens at once and uses no memory while closed.

### Updates that stay out of your way
- **Knows when there's a new version.** It checks GitHub for a newer release by itself, in the background.
- **One small button.** When there is a new version, an **Update** button appears at the bottom of Settings, right next to the version. It stays there, even after you close and reopen the program, until you have updated. Hover it to see which version is waiting. Nothing pops up, nothing nags.
- **Silent download, no browser.** Click it and the newest release is fetched in the background: the **Setup** file for an installed copy, the **Portable** file for a portable one.
- **Installed copy:** the installer starts with its normal *Update* screen, and your settings are kept.
- **Portable copy:** the running exe is replaced in place and the program restarts by itself.
- **Checked before it runs.** The download's size, program header and (when GitHub provides it) SHA-256 are verified, and it only comes from this project's own GitHub releases.
- **Stable releases only.** Pre-releases are never offered.
- **Quick links.** Click the program name and version at the bottom of Settings to open the project on GitHub, or **right-click** them to check for a new version right now.

### Stays out of your way
- **Opens in the taskbar, hides in the tray.** A normal launch gives you a taskbar button and a window that stays put. The **X** hides it to the tray, and its memory is freed.
- **Always in the same place.** The window opens in the bottom-right corner, clear of the taskbar. Drag it somewhere else and that spot is remembered (and kept on screen if your monitors change).
- **Same smooth motion on every screen.** The funnel animation runs on real time, not on the screen's refresh rate, so it moves at the same pace on a 60, 120 or 144 Hz display. It is drawn with your graphics card wherever Windows allows it, and falls back to software drawing on its own if not.
- **Start with Windows**, minimized to the taskbar, or straight to the tray with **Hide to tray upon launch**. Where Windows allows it, it starts as soon as you sign in instead of waiting in the startup queue.
- **Tiny and light.** The whole program is about **6 MB** and the installer under **2 MB**. The media session is only watched while your chosen app needs it, and there is no bundled browser: the window uses the WebView2 runtime that ships with Windows.
- **No telemetry, no account.** The only things the app ever contacts are GitHub (the update check and download) and, if you click the Ko-fi button, your browser.

### Built to last and to be depended upon
- **Fits small screens.** On a small laptop display the window scales down so it always fits.
- **Safe settings.** Saved atomically with a backup copy that is restored automatically if the file is ever damaged.
- **Self-repairing.** Missing app icons are fetched again, and "Start with Windows" fixes itself if the app was moved or Windows lost the entry.
- **Recovers from display resets.** Press Win+Ctrl+Shift+B and the window comes back.
- **Portable build included.** One small exe: run it from anywhere, no install needed.

<br>

## 🖼 Screenshots

<table>
  <tr>
    <td align="center" width="50%"><img src="docs/images/main.png" alt="Main window" width="360"><br><sub><b>The funnel:</b> pick an app, press your keys</sub></td>
    <td align="center" width="50%"><img src="docs/images/settings.png" alt="Settings" width="360"><br><sub><b>Settings:</b> hotkey, overlay, startup, updates</sub></td>
  </tr>
</table>

<div align="center">
<img src="docs/images/overlay.png" alt="The switch overlay" width="460"><br>
<sub><b>The overlay:</b> shows up for about two seconds when you switch apps</sub>
</div>

<br>

## 📥 Install

1. Grab **`MediaKeyFunnel-<version>-Setup.exe`** from the [latest release](https://github.com/cosmingurau/MediaKeyFunnel/releases/latest). It installs just for you, with no admin prompt.
   Prefer no install? Use **`MediaKeyFunnel-<version>-Portable.exe`** instead.
2. Open it, click **Add app**, and pick your player from the list of open apps (or browse for its `.exe`).
3. Press your media keys. That's it.

From then on, new versions are one click away in **Settings**.

> **Heads up:** the installer isn't code-signed, so Windows SmartScreen may show a warning the first time. Choose *More info → Run anyway*. Updates started from inside the app don't show it again.

### Coming from the Electron version?

Just run the new installer. It finds the old installation, closes it (after asking), removes it quietly, and switches "Start with Windows" back on if it was on. **Your settings carry over.** The installer also tells you exactly what it is about to do: *Update*, *Reinstall*, *Downgrade* or *Fresh install* (which erases all app data, after a warning).

<br>

## 🕹 Using it

| You want to… | Do this |
|---|---|
| Send the keys to another app | Click it in the list, press your hotkey, or pick it from the tray menu |
| Pause the funnel | Flip the **On/Off** switch. Your keys go back to normal until you turn it on |
| Keep it handy | **Minimize** puts it in the taskbar. **X** hides it to the tray |
| Control playback with the mouse | Click the keys in the window or the buttons on the taskbar preview |
| Change the switch hotkey | **Settings → Change**, then press the new shortcut |
| Start it with Windows | **Settings → Start with Windows** |
| Check for updates right now | **Right-click** the name and version at the bottom of **Settings** |
| Update to a new version | Click the **Update** button at the bottom of **Settings** (it only appears when there is one) |
| Open the project page | Click the name and version at the bottom of **Settings** |
| See what happened | Right-click the tray icon → **Open diagnostics log** |

<br>

## 🔧 How each app gets its keys

Different apps listen in different ways, so Media Key Funnel picks the method each one actually responds to:

| App type | Examples | How it's controlled |
|---|---|---|
| Browsers and streaming apps | Chrome, Edge, Firefox, Brave, Vivaldi, Opera, Spotify | Windows media session |
| Players with a command line | MusicBee, foobar2000 | Their own command-line controls |
| Classic desktop players | VLC, MPC-HC / MPC-BE, AIMP, Winamp | Window messages |
| Electron / Chromium players | Feishin, Cider, TIDAL | The app's own global media hotkeys |

Apps that run as **administrator** can only be controlled if Media Key Funnel runs as administrator too (it warns you).

<br>

## 🦀 Rebuilt on Tauri

Version 0.99 moved Media Key Funnel from Electron to **Tauri (Rust)**. Same look, same features, a very different footprint:

| | Before (Electron) | Now (Tauri) |
|---|---|---|
| Program size | Far larger (it carried its own browser) | About **6 MB** |
| Installer | Far larger | Under **2 MB** |
| Idle memory | A whole bundled browser | Sharply lower: uses the WebView2 that ships with Windows |
| Media session | PowerShell helper process | Windows' own API, directly (no process to start, no delay) |
| Overlay | A web view that had to restart | Native window, ready before it moves |
| Updates | Manual | Built in |

<details>
<summary><b>Under the hood</b></summary>

<br>

- Keys are captured with a low-level keyboard hook running on its own thread, so a busy UI can never make Windows drop the hook. There are two fallbacks if it ever fails.
- A key is delivered once, by one method. Apps that only listen to the media session never get window messages, which would leak to other players.
- The Windows media session is controlled directly through Windows' own API, and only kept ready while the chosen app needs it.
- A hidden window stops painting at once and is destroyed after a minute. The next opening builds a fresh page that starts invisible and reports ready only after its empty first frame has been painted, so it can never flash. The overlay is a native layered window on a sleeping thread.
- The update check uses the GitHub releases API with an ETag, so a repeated check with nothing new is a tiny "not modified" answer. TLS is Windows' own (schannel), so no extra crypto library is shipped. A failed check (for example, no network right after sign-in) is simply tried again a little later. The newest version found is saved in the settings file, so the Update button survives a restart, and clicking it asks GitHub for the very latest release again instead of trusting the saved one.
- A portable update downloads the new exe next to the running one, renames the running one out of the way (Windows allows that, not overwriting), moves the new one into place, and starts it from a hidden helper once the old process has ended. If the folder isn't writable, it opens the release page instead.
- The funnel animation advances by real elapsed milliseconds, with 144 Hz as the reference pace, so a slower screen or a late frame changes how finely it moves, never how fast. The funnel body is drawn once and copied each frame, and the web view is asked for GPU rasterization even on drivers Chromium treats cautiously (it still falls back to software by itself).
- A quality guard watches only how long our own drawing takes per frame, over several seconds. If a PC really can't keep up, it drops the particles' blur first and thins the stream second, and restores the full effect after a calm stretch. On a normal machine it never acts.
- "Start with Windows" uses a Task Scheduler sign-in task, because Windows delays ordinary startup entries. If that isn't allowed, it falls back to the normal entry automatically.
- Settings and the diagnostics log live in `%APPDATA%\Media Key Funnel`. Versions before 0.99 used the same place, so your settings carry over.
- Built with [Tauri](https://tauri.app): a native Rust program that uses the WebView2 runtime already built into Windows 11 and current Windows 10, instead of shipping its own browser.

</details>

<br>

## ❓ Good to know

- **Windows 10 (1809 or later) and 11**, x64. On Windows on ARM it runs through Windows' built-in x64 emulation.
- It needs the **Microsoft Edge WebView2 Runtime**. Windows 11 and up-to-date Windows 10 already have it; the installer fetches it if missing, and the portable exe tells you where to get it.
- **One target app at a time**, and it can't pick a specific browser tab.
- **Handled keys:** Play/Pause, Next, Previous and Stop. Volume and seek keys aren't touched.
- The overlay can't draw over **exclusive-fullscreen** games, so a sound cue or spoken name is the way to go there.
- Alerts appear next to the tray icon (Windows shows them as normal notifications), in both the installed and the portable build.
- **Updates need internet access** to GitHub, and there is currently no setting to turn the check off. A portable copy in a protected folder (for example, Program Files) can't replace itself and opens the release page instead.
- The diagnostics log notes once per run which graphics adapter the window is using and its typical frame time, which helps when something looks slow.
- Settings are in English only for now.

<br>

## 🛠 Build from source

You need [Rust](https://rustup.rs) (with the MSVC build tools) and [Node.js](https://nodejs.org) (LTS) on Windows.

```bash
git clone https://github.com/cosmingurau/MediaKeyFunnel.git
cd MediaKeyFunnel
npm install
npm start          # run from source (the first build takes a few minutes)
```

To build the installer and portable exe into `dist/`, run `npm run dist` (or double-click **`build.bat`**). Both files get the version in their name (`MediaKeyFunnel-<version>-Setup.exe`, `MediaKeyFunnel-<version>-Portable.exe`), and the build fails if either is over 15 MB.

### Releasing a new version

1. `npm run bump 1.0.0` sets the version in `package.json`, `tauri.conf.json`, `Cargo.toml` and the lock files.
2. Add a `## 1.0.0` section to `CHANGELOG.md` (it becomes the release notes).
3. Commit, then `git tag v1.0.0` and `git push --tags`.

GitHub Actions then builds on Windows and publishes a release with the two files attached. It refuses to build if the tag and the app version disagree. Pushes and pull requests get a plain build check (`build.yml`) that keeps the two files as a downloadable artifact.

> **Keep the file names.** The in-app updater finds the right download by its ending: `…-Setup.exe` for installed copies and `…-Portable.exe` for portable ones. The release pipeline already names them this way, so just don't rename the assets by hand. Mark test releases as **pre-release** if you don't want users to be offered them.

<details>
<summary><b>Project layout</b></summary>

<br>

| Path | What it does |
|---|---|
| `src-tauri/src/main.rs` | Start-up, single instance, page icon protocol |
| `src-tauri/src/app.rs` | Shared state, key routing, app cycling |
| `src-tauri/src/wm.rs` | Main window lifetime (create, prepare, place, show, hide, destroy) |
| `src-tauri/src/tray.rs` | Tray icon, menu and notifications |
| `src-tauri/src/hook.rs`, `hotkeys.rs` | The keyboard hook and global hotkeys, each on its own thread |
| `src-tauri/src/smtc.rs` | Windows media-session control |
| `src-tauri/src/native.rs` | Windows calls (window scan, key messages, icons, monitors) |
| `src-tauri/src/taskbar.rs` | Taskbar preview buttons and window messages |
| `src-tauri/src/update.rs` | Update check on GitHub, download and verification, installer start / portable swap |
| `src-tauri/src/autostart.rs`, `config.rs`, `commands.rs` | Start with Windows, settings file, calls from the pages |
| `src-tauri/src/overlay.rs` | The switch overlay: drawing, animation and chime |
| `ui/` | The window page (HTML, CSS, canvas) |
| `src-tauri/windows/hooks.nsh` | Installer customizations |
| `src-tauri/windows/installer.nsi` | Installer template (Tauri's own, with the update / fresh-install screen wired in) |
| `scripts/` | `collect` (versioned names + 15 MB limit), `bump`, `check-version`, `release-notes` |
| `.github/workflows/` | `release.yml` (tag → release), `build.yml` (push/PR build check) |
| `make_icons.py`, `make_thumb_icons.py` | Regenerate the app, tray and taskbar-button icons |

</details>

<br>

## 🤝 Contributing

Bug reports and ideas are welcome. Please use the [issue templates](https://github.com/cosmingurau/MediaKeyFunnel/issues/new/choose). For bugs, the diagnostics log (tray menu → **Open diagnostics log**) helps a lot.

## ☕ Support

If this fixed your media key headaches, you can [buy me a coffee on Ko-fi](https://ko-fi.com/cosmingurau).

## 📜 License

[MIT](LICENSE) © Cosmin Gurău

<div align="center"><sub>Made with 🎵 by Cosmin Gurău</sub></div>
