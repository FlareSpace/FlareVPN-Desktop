# Flare VPN 2.0 Obsidian

[![Telegram Channel](https://img.shields.io/badge/Telegram-Channel-blue?style=for-the-badge&logo=telegram)](https://t.me/FlareApp)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg?style=for-the-badge)](https://www.gnu.org/licenses/gpl-3.0)

Flare VPN is a fast and secure desktop VPN client built natively with GPUI and powered by a custom sing-box core. Obsidian is the 2.0 generation of the desktop app: no webview, no web runtime, a native window and a native tray.

![Flare VPN 2.0 Obsidian](images/obsidian-2.0.0.png)

## Features

- Native GPUI interface for Windows and Linux
- VLESS with REALITY and XHTTP, VMess, Trojan, Shadowsocks, Hysteria 2, WireGuard
- Mixed, proxy and TUN modes with system-wide routing
- Subscriptions, profile management, latency checks and split tunneling
- Proxy chains, fragmentation, multiplexing and FakeIP
- Native tray integration and close-to-tray behavior
- Portable AppImage with no web runtime or bundled browser

## Install

### Linux in one command

```bash
curl -fsSL https://github.com/FlareSpace/FlareVPN-Desktop/releases/latest/download/install.sh | sh
```

The installer detects the distribution, downloads the matching release and installs Flare VPN. It configures the network privileges required by TUN mode and adds the application menu entry. Debian, Ubuntu, Fedora, RHEL, openSUSE and Arch Linux are supported. Other distributions receive the portable build.

### Packages

| Platform | Package |
| --- | --- |
| Debian / Ubuntu | `flarevpn_2.0.0_amd64.deb` |
| Fedora / RHEL / openSUSE | `flarevpn-2.0.0-1.x86_64.rpm` |
| Arch Linux | `flarevpn-2.0.0-1-x86_64.pkg.tar.zst` |
| Any Linux | `FlareVPN-2.0.0-x86_64.AppImage` |
| Windows | `FlareVPN-2.0.0-windows-x64.zip` |

Download them from the [Releases](https://github.com/FlareSpace/FlareVPN-Desktop/releases) page. For the AppImage run `chmod +x FlareVPN-2.0.0-x86_64.AppImage` once after downloading.

### Windows

Extract `FlareVPN-2.0.0-windows-x64.zip` and run `flarevpn-obsidian.exe`. The archive already contains the matching sing-box core. TUN mode requires running the app as administrator.

## Build

Requirements: Rust stable and the Linux development libraries listed in `.github/workflows/release.yml`.

```bash
cargo build --release --locked
```

The executable is `target/release/flarevpn-obsidian` (`flarevpn-obsidian.exe` on Windows). The sing-box core must sit next to the executable. Prebuilt cores for Linux and Windows x86-64 are stored in `backend/bin/`.

To rebuild both cores from a neighboring `sing-box-flare` checkout, use Node.js and Go 1.26 or newer:

```bash
node download-sb.mjs
```

### Linux packages

```bash
cargo build --release --locked
bash packaging/linux.sh
```

The script writes the `.deb`, `.rpm`, Arch package and AppImage to `dist/`.

## Repository layout

- `src/` and `assets/` - Obsidian application and its embedded resources
- `backend/src/parser/` - sing-box profile converters reused by Obsidian
- `backend/bin/` - prebuilt sing-box cores for Linux and Windows x86-64
- `packaging/` - Linux packaging script and desktop entry
- `install.sh` - one-command Linux installer
- `.github/workflows/release.yml` - release pipeline

## Data

Obsidian keeps settings and subscriptions in the `flarevpn-gpui` data directory, so existing installations retain their profiles. Newer builds migrate this directory to `flarevpn-obsidian` on first launch.

## Telegram

**[@FlareApp](https://t.me/FlareApp)** - official Flare VPN news and updates.

## License

GPLv3. See the [GNU GPL v3](https://www.gnu.org/licenses/gpl-3.0) text.
