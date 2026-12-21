# Changelog

All notable changes to DropBridge will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.7.0] - 2026-12-21

### Security
* Prevented PowerShell injection in Windows toast notifications by passing titles and messages through environment variables to a static script instead of interpolating strings into `-Command` (`src/notification.rs`).
* Added strict `http://`/`https://` URL validation and safe opening via Win32 `ShellExecuteW` on Windows (`NotificationManager::open_url`) instead of passing URLs to `explorer` (`src/notification.rs`, `src/main.rs`, `src/ui.rs`).
* Scoped pairing redemption and API Bearer authentication rate limits per client IP with bounded memory tracking and warning logs for failed API attempts without logging token values (`src/auth.rs`, `src/server/mod.rs`, `src/server/middleware.rs`, `src/server/routes_setup.rs`).
* Stored newly issued device tokens hashed with SHA-256 (`token_hash`) in `config.json` while remaining backwards-compatible with legacy plaintext device tokens (`src/config.rs`).
* Hardened the auto-updater by removing the `gh` CLI fallback, restricting download URLs to `https://github.com/jorjanion/DropBridge/releases/download/`, verifying `SHA256SUMS.txt` digests in constant time before installing, and adding `SHA256SUMS.txt` generation plus tests to the release workflow (`src/updater.rs`, `.github/workflows/release.yml`, `scripts/build-appimage.sh`).
* Validated `?host=` and `Host` headers in `/setup` against detected local endpoints or `custom_host`, restricted `shortcut_url` to `https://`, and tightened `/setup` CSP to `script-src 'self'` without `'unsafe-inline'` (`src/server/routes_setup.rs`, `src/server/mod.rs`).

### Fixed
* Enabled `arboard`'s `wayland-data-control` feature, persisted the `Clipboard` instance across calls with automatic reset on compositor errors, moved PNG encoding outside the mutex, offloaded clipboard operations to `tokio::task::spawn_blocking`, and translated disabled-sync API error messages to English (`Cargo.toml`, `src/clipboard.rs`, `src/server/routes_clipboard.rs`).
* Fixed the duplicate `data:image/png;base64,` prefix in the `/setup` web clipboard image preview (`assets/web/setup.js`).
* Fixed Linux non-AppImage auto-updates by extracting the `drop-bridge` binary from `.tar.gz` archives instead of overwriting the executable with compressed bytes (`src/updater.rs`).
* Added an RAII `TempFileGuard` to clean up `.part_*` files on aborted or cancelled uploads, atomic unique destination reservation to prevent concurrent overwrites, a 10 GiB max upload size (`413`), and a 60-second chunk read timeout (`408`) (`src/server/routes_upload.rs`).
* Made `config.json` saves atomic via sibling temp file, `sync_all()`, and rename, and backed up unreadable or invalid configs to `config.json.bak` before regenerating defaults (`src/config.rs`).
* Fixed Win32 GDI button font leak on `WM_DESTROY`, unified window class background brush color (`0x002a170f`), cached the BGRA QR buffer instead of converting on every `WM_PAINT`, and resolved all Clippy warnings across targets (`src/ui.rs`, `src/updater.rs`, `src/main.rs`).
* Fixed the duplicate Win32 `repaint` function in the Linux GTK UI module (`src/ui.rs`).

### Changed
* Extracted the inline `/setup` HTML, CSS, and JavaScript into `assets/web/setup.html`, `assets/web/setup.css`, and `assets/web/setup.js` (served at `/setup.css` and `/setup.js`) and removed `user-scalable=no` from the viewport meta tag (`src/server/routes_setup.rs`, `src/server/mod.rs`).
* Unified system tray command handling through `TrayCommand`, localized the network interface submenu and Linux autostart label across all 8 languages, and wired mDNS `refresh()` on network changes and `stop()` on clean shutdown (`src/tray.rs`, `src/i18n.rs`, `src/mdns.rs`, `src/main.rs`).
* Pinned `appimagetool` to release `1.9.0` with optional `APPIMAGETOOL_SHA256` verification (`scripts/build-appimage.sh`).

### Removed
* Removed the unused legacy `/shortcut/Drop_Bridge.shortcut` endpoint and file, duplicate `resources/linux/drop-bridge.png`, `scripts/make_tiktok.py`, stale `X-AppImage-Version=1.1.0` metadata, unused `QrManager::render_terminal`, unused `NotificationManager` helpers (`open_file`, `open_folder_and_select`), and 4 unused `i18n` keys.

## [1.6.0] - 2026-12-18

### Fixed
* Eliminated the silent crash every ~10 minutes caused by calling `tokio::sync::RwLock::blocking_read()` from Tokio worker threads during automatic QR/pairing refresh; migrated `AppConfig` to `std::sync::RwLock` (`SharedConfig`) across the codebase.
* Hardened Windows UI thread safety by dispatching window actions (`show`, `hide`, `close`, `repaint`, `update_language`) via `PostMessageW` (`WM_APP`), handled broadcast lag in the event consumer, switched the tray command channel to unbounded, removed `panic = "abort"` from release builds, and added lightweight file logging (`dropbridge.log`) plus a panic hook.
* Added a Windows single-instance named mutex guard so launching the executable again focuses the existing window instead of failing on port bind, and added HTTP status and non-empty payload checks in the auto-updater before replacing executables.

### Added
* Automatic system language detection on first launch (`GetUserDefaultUILanguage` on Windows and locale environment variables on Linux/macOS).
* Autostart enabled by default for new installations, plus a direct **Start with Windows** toggle button in the desktop window.
* Automatic dual binding for both local LAN and Tailscale (`100.64.0.0/10`) in `Auto (LAN + Tailscale)` mode, with live interface reconciliation every 15 seconds so connecting or disconnecting Wi-Fi or Tailscale updates listeners without interrupting active transfers.
* Local mDNS peer discovery (`GET /api/v1/peers`) and a **Nearby Computers** section in the `/setup` web portal for one-click switching between Drop Bridge PCs on the same network.

### Changed
* Redesigned the desktop window for non-technical users: replaced raw IP/port and token actions with device name, friendly network status, **Send Files...**, and **Start with Windows**, while keeping advanced token options tucked inside the tray Settings menu.
* Simplified the top-level system tray menu and updated `/setup` so already-paired iPhones open directly in the bidirectional Web Transfer tab on return visits.
* Trimmed unused Cargo dependency features (`tower-http` `cors`, `reqwest` `stream`), moved `tower` to `[dev-dependencies]`, and capped Tokio worker threads to 2.

### Removed
* Removed the native Android Quick Share backend (`crates/rqs_lib`, `crates/sys_metrics`, `src/quickshare`, `protoc` build requirement, port `53318`, and related UI/config/firewall entries), returning Drop Bridge to a lightweight, pure MIT / Apache-2.0 binary (existing `config.json` files remain backwards-compatible).
* Removed the obsolete shortcut generator script (`resources/shortcut/create_shortcut.py`) and `resources/shortcut/README.md`.

## [1.5.0] - 2026-12-09

### Added
* Added bidirectional PC-to-phone file sharing via `/api/v1/shared` with short-lived, single-use download tickets and O(1) file streaming (`src/server/routes_share.rs`).
* Added a **Files from PC** download section to the `/setup` Android / Web portal, native multi-file picker actions in the system tray (**Send Files to Phone...**, **Send via Quick Share (Android)...**, and **Clear Shared Files**), a repeatable `--send <PATH>` CLI flag, and translations across all 8 languages.
* Added outbound PC-to-Android Quick Share peer discovery and file sending support (`src/quickshare/mod.rs`).
* Added a **Regenerate Token** action in the desktop window (Windows and Linux) and system tray menu to rotate the master token, revoke all paired devices, and automatically refresh the pairing QR code (resolves GitHub Issue #14).

### Security
* Replaced static pairing links with ephemeral, single-use in-memory pairing tokens (`/setup?pair=...`, 10-minute TTL) exchanged via `POST /api/v1/pair/redeem` for per-device API tokens (resolves GitHub Issue #14).
* Removed unauthenticated `/setup/pair-url` and `/setup/qr.png` endpoints, tightened CORS, added security response headers (`Referrer-Policy`, `Cache-Control`, `X-Frame-Options`, `X-Content-Type-Options`, and CSP on `/setup`), constant-time token comparison, pairing redemption rate limiting, and `0600` config file permissions on Unix (resolves GitHub Issue #14).

### Fixed
* Kept Quick Share `send_tx` and `ble_rx` channels alive, defaulted Quick Share TCP listening to predictable port `53318` (with automatic ephemeral fallback and configurable `quickshare_port`), enabled `rqs_lib=info` logging by default, and updated `resources/linux/drop-bridge.xml` to include ports `53318/tcp` and `5353/udp`.

## [1.4.0] - 2026-12-02

### Added
* Added an **Android / Web** tab to the `/setup` web portal with direct multi-file upload (with live upload progress) and bidirectional clipboard sync over HTTP, enabling file and text transfers from Android Chrome/Brave over both LAN and Tailscale/VPN without installing an app (GitHub Issues #1, #2).
* Added automatic platform detection on `/setup` so iOS devices open the Apple Shortcuts setup tab by default while Android and desktop browsers open the Android / Web transfer tab, along with in-page guidance for native Android Quick Share on local Wi-Fi.
* Added translations for the new Android / Web setup portal strings across all 8 supported languages (`src/i18n.rs`).

### Security
* Prevented `/setup` from embedding the server authentication token in page payloads when accessed without a valid `token` query parameter.

### Fixed
* Defined the missing `--surface` CSS variable on `/setup` for the network endpoint selector card.

## [1.3.0] - 2026-12-02

### Added
* Added CLI argument parser (`src/cli.rs`) supporting `--tray`, `--minimized`, `--bind <ADDR|IFACE>` (repeatable or comma-separated), `-h` / `--help`, `-V` / `--version`, and unknown flag validation (GitHub Issues #10, #12, #13).
* Added multi-interface simultaneous HTTP listening via `bind_addresses` in `config.json`, `--bind` CLI flags, and multi-select checkboxes in the system tray Network Interface menu (GitHub Issue #12).

### Fixed
* Linux now opens the native GTK pairing window by default when launched without `--tray` or `--minimized`, matching Windows behavior (GitHub Issue #10).
* Replaced the hardcoded `0.0.0.0` wildcard bind with selective LAN interface binding in `Auto (LAN)` mode using `/sys/class/net/<iface>` physical NIC detection on Linux plus cross-platform VPN/virtual adapter filtering, with live HTTP listener rebinding via `HttpServerManager` when changing interfaces in the tray (GitHub Issue #11).

### Changed
* Updated `/setup` endpoint pills and the tray "Open in Browser" action to align with the active bound network interfaces.

## [1.2.7] - 2026-12-02

### Added
* Added `resources/linux/drop-bridge.xml` firewalld service definition for the default TCP port `53317` (resolves GitHub Issue #9).
* Documented Linux firewall setup (`firewalld` and `ufw`) in `README.md`.

## [1.2.6] - 2026-12-02

### Added
* Added `LICENSE-MIT` and `LICENSE-APACHE` license text files at the repository root (resolves GitHub Issue #8).

### Changed
* Updated license links in `README.md` and `docs/translations/README.*.md` to point directly to `LICENSE-MIT`, `LICENSE-APACHE`, and the `#license` section.

## [1.2.5] - 2026-11-30

### Fixed
* Auto-updater now restarts DropBridge automatically (minimized to the system tray) after a successful background update once the app has been idle for at least 5 minutes, preventing repeated hourly re-downloads (`src/updater.rs`, `src/server/mod.rs`, `src/main.rs`).

### Changed
* Added debug tracing for Quick Share transfer states and consent prompts (`src/quickshare/mod.rs`).

## [1.2.4] - 2026-11-30

### Fixed
* Disabled Axum's default 2 MB body size limit on `/api/v1/upload` (`src/server/mod.rs`) so photos and files larger than 2 MB can be uploaded without being rejected with `413 Payload Too Large`.

### Changed
* Autostart entries on Windows and Linux now launch DropBridge with `--minimized` (`src/autostart.rs`, `src/main.rs`, `src/ui.rs`), starting quietly in the system tray instead of opening the QR pairing window on system startup.

## [1.2.3] - 2026-11-29

### Fixed
* Updated the official iCloud Apple Shortcut link (`DEFAULT_SHORTCUT_ICLOUD_URL` in `src/server/routes_setup.rs` and `resources/shortcut/README.md`) to the updated **Drop Bridge** shortcut that guards the setup payload check against photo inputs, preventing the raw EXIF/TIFF metadata `"Choose Item"` picker from interrupting or blocking iOS Share Sheet transfers (resolves GitHub Issue #7).

## [1.2.2] - 2026-11-29

### Fixed
* Updated the official iCloud Apple Shortcut link (`DEFAULT_SHORTCUT_ICLOUD_URL` in `src/server/routes_setup.rs` and `resources/shortcut/README.md`) to the renamed **Drop Bridge** shortcut, resolving the `"Drop Bridge" is not found` and `"Location not found"` pairing errors on iOS (resolves GitHub Issue #5).
* Redirected root path `/` to `/setup` while preserving `token`, `lang`, and `host` query parameters (`src/server/routes_setup.rs`).
* Implemented the native GTK3 pairing window on Linux (`src/ui.rs`).

### Changed
* Updated README screenshots to reflect Drop Bridge v1.2.2 UI and iOS setup flow.

## [1.2.1] - 2026-11-28

### Fixed
* Fixed immediate startup panic on Linux (including X11 / AppImage) when initializing the system tray menu (`GTK has not been initialized. Call gtk::init first.`) by calling `gtk::init()` on the tray thread and pumping the GTK event loop in `src/tray.rs` (resolves GitHub Issue #4).

## [1.2.0] - 2026-11-27

### Added
* **Native Android Quick Share (Nearby Share) support** (resolves GitHub Issue #1):
  * Integrated `rqs_lib` behind the `quickshare` Cargo feature (enabled by default; opt-out via `--no-default-features`).
  * Added `QuickShareManager` (`src/quickshare/mod.rs`) bridging incoming Quick Share file and text/URL transfers into DropBridge's `ServerEvent`, `NotificationManager`, and `ClipboardManager` pipelines.
  * Added native consent prompts with sender name & PIN verification (`MessageBoxW` on Windows, `zenity`/`kdialog` on Linux), plus optional `quickshare_auto_accept` in `AppConfig`.
  * Added `quickshare_enabled`, `quickshare_visibility`, and `quickshare_auto_accept` backwards-compatible settings to `AppConfig`.
  * Added **Quick Share (Android)** visibility toggle in the System Tray menu (`src/tray.rs`) and localized labels across all 8 languages (`src/i18n.rs`).
  * Added cross-platform `crates/sys_metrics` hostname shim so `rqs_lib` compiles natively on both Windows and Linux/macOS.
  * Updated `.github/workflows/release.yml` to install `protoc` on Windows and Linux release runners.

### Changed
* Project rebranded to **DropBridge** (`drop-bridge` / `Drop Bridge`):
  * Renamed repository and all project links to `DropBridge`.
  * Renamed binary executable to `drop-bridge.exe` (Windows) and `drop-bridge` (Linux).
  * Renamed Linux packaging artifacts to `drop-bridge.desktop`, `DropBridge-x86_64.AppImage`, and `drop-bridge-linux-x64.tar.gz`.
  * Updated official Apple Shortcut name to `Drop Bridge` with storage path `DropBridge.json`.
  * Updated autostart registry entries, window classes (`DropBridgeUIWindow`), and system notifications (`DropBridge`).

## [1.1.0] - 2026-11-23

### Added
* Support for Linux AppImage packaging (`AirDrop-Bridge-x86_64.AppImage`) (resolves GitHub Issue #3).
* Automated AppImage generation pipeline in GitHub Actions release workflow (`.github/workflows/release.yml`) and build script (`scripts/build-appimage.sh`).
* Desktop metadata specification (`resources/linux/airdrop-bridge.desktop`) and 512x512 app icon branding.
* Full AppImage support in Linux autostart manager (`src/autostart.rs`) and silent auto-updater (`src/updater.rs`), automatically preserving execute permissions across updates.
* Support for Tailscale, WireGuard, and custom VPN/FQDN connections (resolves GitHub Issue #2).
* Network interface autodetection: automatically identifies LAN IPv4, Tailscale CGNAT interfaces (`100.64.0.0/10`), and active VPN adapters.
* Dynamic endpoint selector on the web setup portal (`/setup`): lets users switch between LAN and Tailscale/VPN hosts with 1 click, generating matching QR codes and shortcut configuration payloads.
* Windows System Tray "Network Interface" menu: switch between Auto (LAN) and detected Tailscale/VPN IPs without restarting the app.
* Native Win32 UI display of active network type and dynamic QR code refresh when switching endpoints.
* Added `custom_host` configuration parameter to `AppConfig` for persistent custom IP or domain names.

## [1.0.0] - 2026-11-22

### Added
* Official 1.0.0 General Availability release for public distribution.
* Comprehensive multi-language documentation with native READMEs translated into 8 languages: English, Español, 简体中文, Português, Français, Deutsch, Italiano, and 日本語 (`docs/translations/`).
* High-resolution UI screenshots and visual walkthrough guide in `assets/screenshots/`.
* Quick-action language navigation bar at the top of every documentation page.

### Fixed
* Fixed millisecond console/CMD window flash on Windows when receiving files, syncing clipboard, or checking updates by enforcing `CREATE_NO_WINDOW (0x08000000)` process flags.

## [0.3.3] - 2026-11-22

### Added
* Support for 6 additional major languages:
  * Simplified Chinese (`zh` / 简体中文)
  * Portuguese (`pt` / Português)
  * French (`fr` / Français)
  * German (`de` / Deutsch)
  * Italian (`it` / Italiano)
  * Japanese (`ja` / 日本語)
* Dynamic, responsive language picker on the web onboarding portal (`/setup`) automatically rendering all supported languages.
* Full localization across the Win32 GUI window, System Tray context menu, and desktop toast notifications.

### Changed
* Official Apple Shortcut installation link updated to direct same-window Universal Link navigation, triggering iOS native *"Open this page in 'Shortcuts'?"* prompt immediately with zero download steps.

## [0.3.2] - 2026-11-22

### Added
* Visible running application version display across all interfaces:
  * System Tray menu header: `AirDrop Bridge vX.Y.Z (:PORT)`.
  * Native Win32 QR pairing window: Titlebar and emerald green version badge under QR code.
  * Web onboarding portal: Header status badge and information card.
* Integrated official iCloud Shortcut link signed by Apple (`https://www.icloud.com/shortcuts/406580108b4e44a48674eb1087bcc9c6`).

## [0.3.1] - 2026-11-22

### Added
* Official native Apple Shortcut (`AirDrop Bridge`) built from scratch with zero third-party dependencies, clean English strings, and official AirDrop glyph.
* Direct integration with `/api/v1/upload` (multipart streaming) and `/api/v1/clipboard` (text/image synchronization).
* Automated 1-tap configuration mechanism via `shortcuts://run-shortcut?name=AirDrop%20Bridge&input=text&text=...` saving settings directly to `AirDropBridge.json`.
* Direct shortcut installer button in Safari with `application/x-apple-shortcut` MIME type for instant iOS installation.
* Included Python generator script (`resources/shortcut/create_shortcut.py`) to reproducibly build the binary `.shortcut` plist.

### Fixed
* Removed all legacy third-party shortcut artifacts, Chinese texts, and mismatched endpoints (`/file/send`).
* Fixed shortcut name mismatch ("AirDrop Plus" vs "AirDrop Bridge") preventing iOS configuration linking.
* Fixed iOS 404/401 errors by aligning shortcut HTTP requests with standard Bearer token authorization and server endpoints.

## [0.3.0] - 2026-11-22

### Added
* Full internationalization (i18n) support with English (`en`) as the default system language and dynamic runtime switching to Spanish (`es`).
* Dynamic language selection in the System Tray menu (`Settings -> Language`) and on the web onboarding portal (`/setup?lang=en|es`).
* Extensible translation architecture with compile-time safety across all UI labels, tray menus, toast notifications, and updater messages.
* Interactive Settings submenu in the System Tray allowing real-time toggling of:
  * Start with Windows (Autostart)
  * System Notifications
  * Sound on Receive
  * Open Folder on Receive
  * Clipboard Synchronization
  * Automatic Updates
  * Language Selection
* Silent automated background updater checking GitHub Releases periodically and performing hot-swap binary replacement.
* Multi-resolution embedded application icon (16x16 to 256x256) with 32-bit alpha transparency for Windows Taskbar, Alt-Tab, and Titlebar.
* Direct `.shortcut` file download endpoint (`/shortcut/AirDrop_Bridge.shortcut`) to resolve iOS shortcut import issues.

### Changed
* Default language switched from Spanish to English across the entire application.
* Language preference is now automatically persisted in `config.json`.
* Improved tray icon rendering by cropping transparent margins and eliminating gray artifact borders.
* Optimized tray loop responsiveness using an integrated Win32 message pump.

### Fixed
* Fixed issue where closing the main window left the system tray icon unresponsive to clicks.
* Fixed Taskbar icon display issue when running in windowed mode.
* Fixed iOS shortcut import URL failure on modern iOS versions by providing official iCloud link and local `.shortcut` fallback.

## [0.2.0] - 2026-11-22

### Added
* Native dark mode GUI window (Win32/DWM) displaying centered QR pairing code, live connection status, and action buttons.
* Detached Windows GUI process configuration (`windows_subsystem = "windows"`), eliminating the command prompt console window on double click.
* Custom high-resolution glassmorphic logo and icons embedded directly into the PE executable header (`winres`) and loaded into the system tray.
* Complete overhaul of the System Tray integration using `tray-icon` (v0.26) and `muda` (v0.21) with left-click window restore and instant right-click context menu.

### Changed
* Release workflow now publishes standalone `airdrop-bridge-windows-x64.exe` binaries directly with zero archive extraction required.
* Removed loose checksum artifact files from release asset lists.
* Rewrote root documentation entirely in clear, human-made technical English with no emojis or em dashes.

### Fixed
* Fixed system tray right-click menu responsiveness on Windows 11.
* Fixed Linux cross-compilation imports and packaging paths.

## [0.1.0] - 2026-11-19

### Added
* Initial release of AirDrop Bridge daemon in Rust (Axum + Tokio).
* O(1) memory disk streaming for incoming file uploads, handling multi-gigabyte transfers with constant memory footprint.
* Bidirectional clipboard synchronization for plain text, URLs, and RGBA images using `arboard`.
* Zero-configuration local network discovery via mDNS / DNS-SD (`_dropbridge._tcp.local`) with fallback IP resolution.
* Cryptographic Bearer token generation and authorization for local network security.
* Onboarding pairing web portal served directly by the daemon for iOS Safari.
* Interactive native Windows toast notifications with quick actions ("Open File", "Open Folder") and system audio chime.
* In-daemon background auto-updater with hot-swap replacement against GitHub Releases.
* Multiplatform CI/CD release workflow in GitHub Actions for Windows and Linux.
