<div align="center">

<img src="assets/icon.png" alt="Media Key Funnel" width="112" height="112">

# Media Key Funnel

**Your media keys, finally going where you want them.**

Windows sends Play, Next, Previous and Stop to whichever player it feels like.<br>
Media Key Funnel catches those keys and sends them to the **one app you choose**. Nothing else reacts.

[![Windows](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D6?logo=windows&logoColor=white)](#-install)
[![Version](https://img.shields.io/badge/version-0.98.0-8a7bff)](CHANGELOG.md)
[![License: MIT](https://img.shields.io/badge/license-MIT-3ee6d3)](LICENSE)
[![Ko-fi](https://img.shields.io/badge/support-Ko--fi-ff6fae?logo=kofi&logoColor=white)](https://ko-fi.com/cosmingurau)

[**⬇ Download the latest release**](https://github.com/cosmingurau/MediaKeyFunnel/releases/latest)

<br>

<img src="docs/images/hero.png" alt="Media Key Funnel: main window, settings and the switch overlay" width="900">

</div>

<br>

## 😤 The problem

You probably know the pain. You hit a media key wanting to play your music, and Windows sends it to whatever app you last used AND/OR to whatever app has global keys enabled, often starting ALL at the same time, or even worse... some starting and some stopping, alternatively. And there is no way to make it STOP but by using the app buttons manually, making the media keys completely useless. And this is particularly painful when you are already in another full screen app, and need to alt-tab. I was there. Searched the Internet for YEARS... no actual, proper fix. Gave up on using my beloved media keys. 😔

## 🎯 The fix

BUT IT DOESN'T HAVE TO BE THIS WAY ANYMORE. ✨ Now you can CHOOSE on the fly which app your Media Keys will be Funneled to. Media Key Funnel sits in your tray, catches the media keys system-wide, and delivers them *only* to the app you picked. Add however many target apps you want, and switch the target with one hotkey, from anywhere.

<br>

## ✨ Features

### Control
- **One app gets the keys.** Spotify, a browser, MusicBee, VLC, anything you add. Everything else stays quiet.
- **Right method for each app.** Browsers and Spotify get the Windows media session. MusicBee and foobar2000 get their own command line. Classic players get window messages. Electron players like Feishin, Cider and TIDAL get the hotkey they already listen for. [Details below](#-how-each-app-gets-its-keys).
- **Switch apps from anywhere.** **Ctrl + Alt + PgUp** cycles to the next app on your list. Change the shortcut to anything you like.
- **Only the apps that are open.** Optionally skip apps that aren't running, so one press always lands somewhere useful.

### Feedback you can see (and hear)
- **Overlay.** A small card in the corner shows where your keys went. It never steals focus, ignores clicks, and stays above most games. Disable it if you want.
- **Sound cue.** An optional soft tick on every switch.
- **Speak app name.** Optionally say the app's name out loud with Windows text to speech. Handy in fullscreen games, where no overlay can draw.
- **Honest errors.** If something can't work (nothing playing yet, app not running, app not listening), you get a short message that says why, not silence.

### Click, don't just press
- **Clickable media keys** right in the window, with hover and press feedback.
- **Taskbar preview buttons.** Previous, Play/Pause, Next and Stop appear on the taskbar thumbnail, so you can control your music while Media Key Funnel is minimized.

### Stays out of your way
- **Opens in the taskbar, hides in the tray.** A normal launch gives you a taskbar button and a window that stays put. The **X** hides it to the tray and frees its memory.
- **Start with Windows**, minimized to the taskbar, or straight to the tray with **Hide to tray upon launch**. Where Windows allows it, it starts as soon as you sign in instead of waiting in the startup queue.
- **Light on resources.** The window is created only when you need it, the media helper runs only when your chosen app needs it, and idle memory goes back to Windows.
- **No telemetry and no network access.** The only link in the app is the Ko-fi button, which opens in your browser.

### Built to last
- **Fits small screens.** On a small laptop display the window scales down so it always fits.
- **Safe settings.** Saved atomically with a backup copy that is restored automatically if the file is ever damaged.
- **Self-repairing.** Missing app icons are fetched again, and "Start with Windows" fixes itself if the app was moved.
- **Recovers from display resets.** Press Win+Ctrl+Shift+B and the window comes back.
- **Portable build included.** Run it from anywhere, no install needed.

<br>

## 🖼 Screenshots

<table>
  <tr>
    <td align="center" width="50%"><img src="docs/images/main.png" alt="Main window" width="360"><br><sub><b>The funnel:</b> pick an app, press your keys</sub></td>
    <td align="center" width="50%"><img src="docs/images/settings.png" alt="Settings" width="360"><br><sub><b>Settings:</b> hotkey, overlay, startup</sub></td>
  </tr>
</table>

<div align="center">
<img src="docs/images/overlay.png" alt="The switch overlay" width="460"><br>
<sub><b>The overlay:</b> shows up for about two seconds when you switch apps</sub>
</div>

<br>

## 📥 Install

1. Grab **`MediaKeyFunnel-Setup.exe`** from the [latest release](https://github.com/cosmingurau/MediaKeyFunnel/releases/latest). It installs just for you, with no admin prompt.
   Prefer no install? Use **`MediaKeyFunnel-Portable.exe`** instead.
2. Open it, click **Add app**, and pick your player from the list of open apps (or browse for its `.exe`).
3. Press your media keys. That's it.

> **Heads up:** the installer isn't code-signed, so Windows SmartScreen may show a warning the first time. Choose *More info → Run anyway*.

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

<details>
<summary><b>Under the hood</b></summary>

<br>

- Keys are captured with a low-level keyboard hook running on its own thread, so a busy UI can never make Windows drop the hook. There are two fallbacks if it ever fails.
- A key is delivered once, by one method. Apps that only listen to the media session never get window messages, which would leak to other players.
- The Windows media-session helper (PowerShell) starts only while the chosen app needs it and stops when it doesn't.
- The window and the overlay are destroyed when hidden, and idle memory is trimmed back to Windows.
- "Start with Windows" uses a Task Scheduler sign-in task, because Windows delays ordinary startup entries. If that isn't allowed, it falls back to the normal entry automatically.
- Settings and the diagnostics log live in `%APPDATA%\Media Key Funnel`.

</details>

<br>

## ❓ Good to know

- **Windows 10 (1809 or later) and 11**, x64. On Windows on ARM it runs through Windows' built-in x64 emulation.
- **One target app at a time**, and it can't pick a specific browser tab.
- **Handled keys:** Play/Pause, Next, Previous and Stop. Volume and seek keys aren't touched.
- The overlay can't draw over **exclusive-fullscreen** games, so a sound cue or spoken name is the way to go there.
- The **portable** build shows alerts as tray balloons, since it has no Start Menu identity for Windows toasts.
- Settings are in English only for now. There is no auto-update yet.

<br>

## 🛠 Build from source

You need [Node.js](https://nodejs.org) (LTS) on Windows.

```bash
git clone https://github.com/cosmingurau/MediaKeyFunnel.git
cd MediaKeyFunnel
npm install
npm start          # run from source
```

To build the installer and portable exe into `dist/`, run `npm run dist` (or double-click **`build.bat`**).

<details>
<summary><b>Project layout</b></summary>

<br>

| File | What it does |
|---|---|
| `main.js` | App lifecycle, tray, windows, hotkey, overlay, key routing |
| `native.js` | Windows calls (window scan, key messages, hook fallback) |
| `hookworker.js`, `capture.js` | The keyboard hook, on its own thread |
| `smtc.js` | Windows media-session control |
| `preload.js`, `overlay-preload.js` | Safe bridge between the pages and the app |
| `renderer/` | The window and overlay pages (HTML, CSS, canvas) |
| `build/` | Installer icon and NSIS customizations |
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
