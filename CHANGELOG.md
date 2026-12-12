# Changelog

All notable changes to Media Key Funnel. Newest first.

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
