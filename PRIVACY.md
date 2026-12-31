# Privacy Policy for Drop Bridge

Last updated: December 31, 2026

Drop Bridge is an open-source local file and clipboard transfer utility for Windows and Linux developed by `jorjanion`. It has no user accounts, no cloud relay, no analytics, no telemetry, and no developer-operated servers.

## 1. Local Network Transfers

Drop Bridge runs a local HTTP server (default port `53317`) bound to your local LAN and/or Tailscale interfaces, with local mDNS discovery.

- **Files, photos, and videos**: streamed directly between your devices over your local network (or your own Tailscale VPN) and written to your destination folder (default `Downloads\DropBridge`). Nothing passes through external cloud servers.
- **Clipboard synchronization**: when enabled in Settings and triggered by you (or via the Apple Shortcut or web portal), clipboard text or images are exchanged directly with your paired device over the local network.
- **Shared files**: files you explicitly select via **Send Files to Phone...** are made available only on your authenticated local web portal until you clear them or close the app.

## 2. Local Configuration and Security Tokens

Drop Bridge stores its settings and cryptographic Bearer authentication tokens locally in `config.json`:

- **Windows**: `%APPDATA%\DropBridge\config.json` (using the platform config directory resolved by the app)
- **Linux**: `~/.config/DropBridge/config.json` (or your `XDG_CONFIG_HOME` equivalent)

Tokens protect local endpoints from unauthorized devices on shared Wi-Fi networks. You can copy, regenerate, or revoke tokens at any time from the tray menu settings.

## 3. External Links and Optional Network Requests

- **Apple Shortcut setup**: the local pairing page links to Apple's iCloud Shortcuts URL (`https://www.icloud.com/shortcuts/...`) so you can install the companion shortcut directly from Apple if you choose to. No files or tokens are sent to iCloud by Drop Bridge.
- **Automatic updates**: when enabled (toggleable in Settings), Drop Bridge sends an HTTPS request to the GitHub Releases API (`https://api.github.com/repos/jorjanion/DropBridge/releases/latest`) and downloads updates from GitHub Releases over HTTPS. No transferred files, clipboard content, or authentication tokens are sent in update requests.

## 4. Logs

Runtime diagnostic messages are handled locally (warnings such as invalid token attempts or client connection errors). They are not uploaded to the developer or any third party.

## 5. Retention, Deletion, and User Controls

- Received files remain in your Downloads folder until you move or delete them.
- Shared file lists can be cleared at any time with **Clear Shared Files**.
- You can disable clipboard sync, sound/toast notifications, startup launch, and automatic updates in Settings, or pin specific network interfaces.
- Deleting the `config.json` directory (and removing the executable) removes all local configuration and tokens.

## 6. Security and Sharing

Drop Bridge enforces Bearer token authorization and rate limiting on local API requests. It does not sell, rent, or transmit your personal data, files, or clipboard content to the developer or third parties. The full source code is publicly auditable at `https://github.com/jorjanion/DropBridge`.

## 7. Contact and Changes

Questions or privacy concerns can be submitted at `https://github.com/jorjanion/DropBridge/issues`. Updates to this policy will be published at this URL.
