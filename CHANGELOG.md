# Changelog

All notable changes to Media Key Funnel. Newest first.

## 0.99.9

### Changed
- **Hourly update check.** The program now asks GitHub for a newer release every hour (still one small request, and an unchanged answer costs nothing). A check that fails, for example because the network isn't up yet after sign-in, is retried after 15 minutes.
- **The Update button stays.** Once a newer version has been found, the button is saved with your settings, so it is still there, ready to press, after closing and reopening the program, even before the next check. Pressing it always fetches the very latest release (not the one that was announced earlier), and the button disappears if there turns out to be nothing newer.
- **A better Update tooltip,** on two lines, naming the version: "Version 0.99.9 is available / Click to download and start the update".

### Added
- **Right-click the name and version in Settings to check for a new version right now.** A short note replaces the author line for a moment ("Checking for updates…", "You are up to date", "Version x.y.z is available", or "Could not reach GitHub"). The tooltip of that link now reads "Click to visit Media Key Funnel on github / Right click to manually check for updates".

### Fixed
- The overlay's drop shadow no longer ends in a hard edge in the README screenshots.

## 0.99.8

### Changed
- **The funnel animation now keeps the same pace on every screen.** It used to advance one step per drawn frame, so it ran at the screen's refresh rate: fast on 144 Hz, slow on a laptop that was drawing fewer frames. Everything is now timed in real milliseconds, with 144 Hz as the reference pace. A 60 Hz screen or a late frame no longer changes how fast it moves, only how finely.
- **Three hidden pace presets.** Double-click the funnel (not the keys) to cycle 1x (the 144 Hz pace), 0.625x (what a 90 Hz screen used to show) and 0.417x (60 Hz). The choice is remembered, and a short message under the funnel confirms it.
- **Lighter drawing, same look.** The funnel body is drawn once and copied each frame (it only changes while the On/Off level moves), and gradients are reused instead of rebuilt. Glows, particles and the name effect are untouched.
- **GPU first.** The web view is asked to use GPU rasterization even where the driver is on Chromium's cautious list; it still falls back to software drawing by itself if the GPU can't be used.
- **A quality guard for struggling PCs.** If, and only if, drawing a frame keeps taking unusually long (measured over several seconds, never during the window's opening burst), the particles' blur is dropped first and the stream thinned second, and the full effect returns after a calm stretch. A normal machine never triggers it.
- The diagnostics log now notes, once per run, which graphics adapter the window uses and the typical frame time (a line starting "page: diag").

### Updated
- README and screenshots, now with the real app icons and the overlay showing Spotify.

## 0.99.7

### Fixed
- **Opening the window after a pause no longer flickers** (open, vanish, open again) - for real this time. After a minute closed the window is destroyed, and the next opening builds a new one; that new page's very first picture was the full, visible window, and only afterwards was it told to wait invisible, so it flashed before fading in. The page now starts invisible, and tells the app it is ready only after that empty first frame has been painted. (The earlier fixes only covered a window that was still alive.)

### Added
- **Update check.** About a minute after start, and then twice a day, the program asks GitHub whether a newer release exists (one small request; an unchanged answer costs nothing). If there is one, an **Update** button appears at the bottom of the settings page, next to the version. Clicking it downloads the right file in the background (no browser): the Setup file for an installed copy, which is then started, or the Portable file for a portable copy, which replaces the running program and restarts it. The download is checked (size, program header and, when GitHub provides it, SHA-256) before it is used.
- The program name and version at the bottom of the settings page open the project on GitHub.

## 0.99.6

### Fixed
- **Opening the window after a pause no longer flickers** (open, vanish, open again). The cause was a stale picture: a window put away at once keeps showing its last frame to the compositor, and that frame flashed on the next opening. The page is now given a moment (130 ms) to paint its empty "waiting" state before the window is hidden, so the next opening starts from nothing. (During that moment the invisible window ignores clicks.)
- **The window always opens in the same place**, whether it is opened by clicking the tray icon or from the tray menu: the bottom-right corner of the screen, as far from the taskbar as from the screen's edge. (It used to be centred on the tray icon, whose position differs between the two ways of opening.) If you drag the window somewhere else, that spot is remembered (`windowPos` in the settings) and used from then on; it is kept on screen if the monitors change.
- **Overlay text is sharper.** It is now drawn with DirectWrite, the engine a browser uses, with grey-scale anti-aliasing and fractional glyph positions; the previous GDI+ text remains as a fallback.

## 0.99.5

### Fixed
- **Tray menu text is crisp.** It was soft, light and slightly too large; it is now drawn with the system menu font in ClearType, like the Windows and Electron menus.
- **Opening the window from the tray no longer flickers** (open, vanish, open again). A window kept ready in the background still showed its last picture for an instant before the opening animation restarted from zero. The page now waits invisible while the window is away, so every opening fades in from nothing.
- **"Start with Windows" repairs itself.** If the settings remember it was on but Windows no longer has the sign-in task or entry (an update, a cleaner, a profile reset), it is switched back on at the next start, and the diagnostics log says what it found. The sign-in task also gets the program's folder as its working directory.

## 0.99.4

### Fixed
- **Tray menu looks like the original again** (and is no longer a plain Windows menu): dark rounded menu, the colourful funnel icon in front of "Media Key Funnel", every app with its own coloured icon next to a round selection mark, proper spacing and separators. The menu is drawn by the program itself, so it opens instantly and uses no memory while closed.
- **Tray menu and settings page now always agree.** The menu is built from the live settings every time it opens, and offers the same switches in the same order as the settings page: Funnel enabled, Show overlay, Sound cue, Speak app name, Start with Windows. (Only cycle between running apps and Hide to tray upon launch stay in the settings page.) "Media Key Funnel" at the top of the menu opens the window.
- **The overlay card is pixel-for-pixel the Electron one again**: smooth, un-snapped text; the countdown bar keeps its full aqua-violet-rose gradient while it shrinks; the real soft shadows and the violet glow under the app icon; a much fainter glow on the active position dot; the original, darker background gradient; clean anti-aliased rounded corners.
- **The window no longer behaves like a web page.** No right-click menu (Back, Reload, Inspect...), no browser shortcuts (F5, Ctrl+R, Ctrl+P, Ctrl+F, Ctrl+U, F12), no zoom by wheel or pinch, no swipe navigation, no autofill, no dragging of images.
- **Clicking the tray icon could open the window, close it and open it again.** One click is now one toggle (repeats within a moment are dropped); opening a window that is already open no longer replays the opening animation; and a "lost focus" that arrives while the taskbar is still handling the click no longer hides the window. The diagnostics log now says why the window opened or hid.

## 0.99.3

### Fixed
- **Stutter (and slower keys) after a few idle seconds.** The program pushed its own memory, and the web view's, out of RAM whenever a window or the overlay closed, so all of it had to be read back at the next use. That trimming is gone.

### Changed
- **The overlay is drawn natively** instead of in a web view that was destroyed after 20 seconds and had to start again. The card is complete before it starts moving, and moves once per screen refresh.
- The chime and the spoken name use Windows audio and speech directly (the spoken voice may differ from before).
- A closed window is kept, not painting, for one minute, then destroyed.
- The window is prepared when the pointer reaches the tray icon.
- Removed the web view's "low-end device" mode, which limits its graphics memory.
- The program opts out of Windows power throttling.

## 0.99.2

### Fixed
- **Media keys were not funneled while the Funnel window was in front.** The windowing library registered the program for raw keyboard input, and Windows then stops calling the same program's keyboard hook while one of its windows is focused. That registration is now switched off. (The cause given under 0.99.1 was wrong.)
- **`npm run dist` / `build.bat` stopped at the last step** because it looked for the program under its old file name, so the `dist` folder was never created.

### Changed
- **The installer says what it is about to do.** An installed copy (Tauri or Electron) gets "Update" (or "Reinstall" / "Downgrade") with the two version numbers, or "Fresh install", which erases all app data after a warning. A PC without a copy is told it is a new installation; leftover settings can be kept or erased.
- The installer asks before closing a running copy.
- The desktop shortcut box on the last page starts unticked.

### Added
- The diagnostics log records at start-up whether raw keyboard input is registered (it must say "no").

## 0.99.1

### Fixed
- **The installer now replaces the Electron-based version** instead of installing next to it. The old installation was not recognised (its entry in the list of installed programs carries the version number in its name); it is now found by its uninstaller, closed, and removed silently, and "Start with Windows" is switched back on if it was on. Your settings are kept.
- **"Another app already uses that shortcut"** no longer needs a manual reset: if another program (typically the old version still shutting down) holds the app-cycling shortcut at start-up, it is tried again quietly every few seconds until it is free.
- **Media keys could stop being funneled while the window was open.** The keyboard hook thread now runs at the highest priority (Windows lets a key through to other apps when the hook answers too slowly), and a key whose release was never seen can no longer block later presses. The window's size correction also gives up after a few tries instead of fighting Windows indefinitely.
- "Start with Windows" kept as a plain sign-in entry is upgraded to the faster sign-in task on the next start.

### Added
- The diagnostics log now records what the program's own window was doing (visible, minimized, hidden) when a media key arrived.

## 0.99.0

### Changed
- **Rebuilt on Tauri (Rust) instead of Electron.** The program is about 4 MB and the installer under 2 MB (the Electron build was far larger). Idle memory drops sharply because there is no bundled browser: the window uses the WebView2 runtime that ships with Windows.
- The Windows media session is now controlled directly through Windows' API. The PowerShell helper is gone, so there is no process to start and no start-up delay.
- Alerts use tray notifications in both the installed and the portable build.
- The portable build is now a single small exe.
- Tray menu: the chosen app is marked with a check mark (no per-app icons in the menu).

### Kept as is
- Every feature, the look of the window and overlay, the settings file and its location (your settings carry over), the keyboard-hook capture and its fallbacks, per-app routing, taskbar buttons, start with Windows, the safe-settings and self-repair behaviour.

### Added
- The installer removes an older Electron-based installation first, and "Start with Windows" is restored if it was on.
- A clear message if the WebView2 runtime is missing (portable build).

## 0.98.0

### Added
- **Hide to tray upon launch**: a setting that makes every start go straight to the tray, with no window.
- **Small-screen support**: on small displays (for example a 1366×768 laptop at 125–150% scaling) the window is scaled down so it always fits the screen.
- A clear message when the Windows media-session helper (PowerShell) can't start, instead of a silent failure.

### Improved
- **Safer settings**: the config is saved atomically with a backup copy and restored automatically if it is ever damaged.
- **Self-healing app icons**: icons live as small files next to the config, and any that go missing are fetched again.
- **"Start with Windows" repairs itself** if the app was moved or deleted since the task was created.
- The diagnostics log rotates instead of being wiped, and unexpected errors are logged instead of showing an error box.
- The window only refreshes when something actually changed.
- Updated to Electron 45.

## 0.97.1

### Fixed
- **Quiet start (with Windows):** the window now paints once before it minimizes, so the taskbar preview shows up and the window restores at the right size.
- The window keeps its fixed size and goes to a sensible spot even when Windows hasn't placed the tray icon yet.
- **Window disappearing after a display-driver reset** (Win+Ctrl+Shift+B): the graphics process is separate again, and the app reloads its windows if it dies.

### Changed
- **Faster "Start with Windows"**: a Task Scheduler sign-in task replaces the delayed "Run at sign-in" entry (with automatic fallback to the old method). Uninstalling removes it.
- Launching a second copy at sign-in no longer pops the window open.

## 0.97.0

### Added
- **Clickable media keys** in the window, with hover and press feedback.
- **Taskbar preview buttons** (previous, play/pause, next, stop) that work while the window is minimized.
- The window now opens with a taskbar button on a normal launch. Closing with X hides it to the tray.
- The "Ctrl + Alt + PgUp cycles" hint now sits centered between "Your apps" and "Add app".

### Improved
- Code cleanup: removed unused code, merged duplicate styles, and cheaper window lookups.
