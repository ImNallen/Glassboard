<img src="assets/brand/app-icon.png" alt="Glassboard logo" width="96" height="96" />

# Glassboard

**Draw on your screen, then get back to work.**

Glassboard is a small annotation tool for macOS and Windows, with experimental
support for Linux X11 desktops. Press a shortcut to draw arrows, shapes,
and text over anything on screen. Press it again and the drawings are
cleared. You can also capture part of the screen, mark it up, and copy it to the
clipboard, ready to paste into a chat or a coding agent.

Everything runs on your machine. There's no account, no server, and no video
recording, and your drawings and captures never leave your computer. Glassboard goes
online only to check [GitHub releases](https://github.com/ImNallen/Glassboard/releases)
for updates once a day and to download them. Updates are signature-checked and
install only when you choose to restart.

[glassboard.dev](https://glassboard.dev) has a live demo you can draw on in the browser.

## Download and install

Download Glassboard for **macOS**, **Windows**, or **Linux** at [glassboard.dev](https://glassboard.dev).
The macOS download needs macOS 14 or newer and supports Apple silicon and Intel. The Windows installer and the
Linux AppImage are for 64-bit Intel and AMD PCs.

- **macOS:** open the DMG, drag Glassboard into Applications, then open it from Applications.
- **Windows:** run the setup EXE, finish installation, then launch Glassboard.
- **Linux:** make the AppImage executable, then open it from an X11 session.

The macOS app is signed and notarized. The Windows installer is currently unsigned,
so Windows may show an **Unknown publisher** or SmartScreen warning. Download only
from the Glassboard release linked on the site. Follow your organization's policy
if installation is blocked.

Linux support is experimental. Use an X11 desktop session with a compositor and a
system tray host. Wayland and XWayland sessions are not supported. The AppImage
updates itself. A Debian package is also on the
[GitHub releases](https://github.com/ImNallen/Glassboard/releases), but it doesn't
update itself, so install newer packages manually. Keep Glassboard running until
you paste a copied capture. Linux autostart writes to `~/.config/autostart`, even
when `XDG_CONFIG_HOME` points elsewhere. Custom configuration paths need a manual
desktop entry.

On first launch, the tutorial walks you through drawing and switching back to work.
Press **Cmd+Shift+A** on macOS or **Ctrl+Shift+A** on Windows or Linux to start drawing.
While drawing, use **Cmd+S** or **Ctrl+S** to capture a region, then **Cmd+C** or
**Ctrl+C** to copy it.

The first time you capture a screenshot, macOS asks for Screen Recording permission.
Allow Glassboard in **System Settings → Privacy & Security → Screen Recording**, which
some macOS versions call **Screen & System Audio Recording**, and restart Glassboard if
macOS asks you to. Captures stay on your computer, and no video or audio is recorded.

## Features

- **Draw over anything:** arrow, pen, square, circle, numbered step, text, highlighter, and eraser, with undo and redo.
- **Three sizes:** the Size button on the toolbar switches new marks between Small, Medium,
  and Large. Lines, arrowheads, the highlighter, text, and step badges all scale. Marks
  already on screen keep their size.
- **Starts clean every time:** leaving annotation mode clears every display. You can also
  set drawings to fade out after 3, 5, or 10 seconds.
- **Screenshot and annotate:** freeze the screen, select a region, draw on it, and copy
  the result. Nothing is saved to disk.
- **Out of the way:** the toolbar shrinks to a small pill on the left, right, or bottom
  edge of the screen and follows your system's light or dark mode.
- **Multiple displays:** each display gets its own drawing surface.
- **Keyboard-friendly:** every tool, color, and size has a shortcut.

## Shortcuts

On Windows and Linux, use **Ctrl** wherever **Cmd** appears. Linux calls the Windows key **Super**.

| Action | Shortcut |
| --- | --- |
| Turn annotation mode on or off (global, configurable) | Cmd+Shift+A |
| Open the screenshot tool from anywhere (global, configurable) | Cmd+Ctrl+Shift+S (Super+Ctrl+Shift+S on Linux, Win+Ctrl+Shift+S on Windows) |
| Capture a screenshot region | Cmd+S |
| Copy the capture and close | Cmd+C |
| Arrow / Pen / Square / Circle / Step | Cmd+1 / 2 / 3 / 4 / 5 |
| Eraser / Text / Highlighter | Cmd+E / T / H |
| Choose a color | 1–8 |
| Smaller / larger size | [ / ] |
| Undo / Redo | Cmd+Z / Cmd+Shift+Z |
| Hide the overlay or cancel a capture | Esc |

Hold **Shift** while dragging to snap arrows to 45° or draw perfect squares and circles.
Click with the Step tool to drop numbered badges in order: 1, 2, 3.
To open settings, click the menu bar or system tray icon. On Linux, select **Settings** from the tray menu.

## Build from source

For development or a local build, you'll need:

- Node.js 22.12 or newer
- [rustup](https://rustup.rs). It installs the Rust version pinned in `rust-toolchain.toml` on first use.
- The [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your OS

The locked Rust dependencies require PipeWire 0.3.65 or newer. Ubuntu 22.04's
stock PipeWire is too old. On Ubuntu 24.04 or Debian 12, install the native build
dependencies:

```sh
sudo apt-get update
sudo apt-get install -y build-essential pkg-config libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf libclang-dev libxcb1-dev libxrandr-dev libdbus-1-dev libpipewire-0.3-dev libwayland-dev libegl-dev libgbm-dev libssl-dev
```

Run it in development mode:

```sh
npm ci
npm run desktop tauri dev
```

Or build the app and its installer:

```sh
npm run desktop tauri build
```

On macOS this creates `Glassboard.app` and a `.dmg`. Windows creates a setup `.exe`.
Linux creates a `.deb` and an `.AppImage` through `tauri.linux.conf.json`. Find the
installers in `apps/desktop/src-tauri/target/release/bundle/`.

Linux release packages build on Ubuntu 24.04. Compatibility of those binaries
with older distributions, including Debian 12, is unverified.

On Linux, make the AppImage executable and open it, or install the Debian package
with `sudo apt install ./Glassboard_<version>_amd64.deb`. AppImage launching needs
FUSE 2 support, or use `./Glassboard_<version>_amd64.AppImage --appimage-extract-and-run`.
Sign in to an X11 session before launching either package.

> **macOS screenshot permission:** screen capture needs the **Screen Recording**
> permission, which Glassboard requests the first time you take a screenshot. If you
> rebuild the app and it stops working, remove Glassboard from the list in System
> Settings, add the new `.app` again, and restart it.

## Known limitations

- Display changes, such as a new resolution or a connected display, take effect the
  next time you turn drawing on. Changes made while you're drawing wait until then.
- Drawings stay at a fixed spot on screen. They don't move with windows or scroll with content.
- To show your drawings in a video call, share your whole screen. Sharing a single window may leave them out.
- Linux support is experimental and limited to X11. Compositors, tray hosts, real GPUs, and physical display layouts vary between desktops.
- Windows support, fullscreen apps, Stage Manager, and mixed-DPI setups still need more testing.
- The macOS build uses private APIs for transparency, so it can't be distributed through the Mac App Store.

## Troubleshooting

Glassboard keeps a log of errors, which is helpful to attach when you
[report an issue](https://github.com/ImNallen/Glassboard/issues):

- macOS: `~/Library/Logs/dev.glassboard.desktop/`
- Windows: `%LOCALAPPDATA%\dev.glassboard.desktop\logs\`
- Linux: `$XDG_DATA_HOME/dev.glassboard.desktop/logs/`, normally `~/.local/share/dev.glassboard.desktop/logs/`

If your settings can't be read, Glassboard keeps the ones it can, resets the rest, and
saves the original file as `preferences.json.bak` next to `preferences.json`.

## Development

The repository is an npm workspace:

| Path | Contents |
| --- | --- |
| `apps/desktop` | The desktop app (Tauri 2, Rust, Svelte 5) |
| `apps/web` | The [glassboard.dev](https://glassboard.dev) landing page (Astro) |
| `packages/ui` | The drawing engine, toolbar, overlay, and capture editor, shared by both apps |
| `assets/brand` | Logo and icons ([guidelines](assets/brand/README.md)) |

Common commands:

```sh
npm run desktop dev   # browser preview of the UI at http://127.0.0.1:1420
npm run web dev       # landing page
npm run check         # type checks
npm test              # unit tests
npm run build         # build everything

cargo test   --locked --manifest-path apps/desktop/src-tauri/Cargo.toml
cargo clippy --locked --all-targets --manifest-path apps/desktop/src-tauri/Cargo.toml -- -D warnings
```

The browser preview is good for UI work, but the overlay, global shortcut, and native
screenshots only work in the Tauri app. Check native changes on macOS, Windows, and Linux X11.

Run the native Linux checks from any Docker host, including macOS:

```sh
bash scripts/linux/verify.sh
```

The **Windows smoke** workflow installs the NSIS build on `windows-latest` and drives it
with real input. It runs on pull requests that touch the app and uploads its screenshots
and results as an artifact. To run it elsewhere, use a signed-in Windows desktop and pass
it a setup EXE:

```sh
pip install pillow
python scripts/windows/smoke.py Glassboard_x64-setup.exe evidence
```

It installs, uninstalls, and force-quits Glassboard and overwrites its settings, so use a
disposable machine.

The runner builds the app in Ubuntu 24.04 and drives it on a virtual X11 desktop at
normal and double display scales. It checks drawing, undo, clear, window ordering,
capture, clipboard ownership, tray Settings, autostart registration, and display
resizing. Evidence is saved in `.audit/linux-x11`. It uses the Docker host's native
CPU architecture.
Physical displays, GPUs, login autostart, and signed updates need separate checks.

## License

Glassboard is free and open source under the [MIT License](LICENSE). Use it, fork it,
and change it however you like.
