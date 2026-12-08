#!/bin/sh
set -eu

REPO="FlareSpace/FlareVPN-Desktop"
APP="flarevpn"

if [ -t 1 ]; then
    accent=$(printf '\033[38;5;209m')
    green=$(printf '\033[38;5;114m')
    muted=$(printf '\033[38;5;245m')
    red=$(printf '\033[38;5;203m')
    bold=$(printf '\033[1m')
    reset=$(printf '\033[0m')
else
    accent=
    green=
    muted=
    red=
    bold=
    reset=
fi

step() {
    printf '%s::%s %s\n' "$accent" "$reset" "$*"
}

ok() {
    printf '  %s✓%s %s\n' "$green" "$reset" "$*"
}

warn() {
    printf '  %s!%s %s\n' "$accent" "$reset" "$*"
}

die() {
    printf '\n%serror:%s %s\n' "$red" "$reset" "$*" >&2
    exit 1
}

usage() {
    cat <<EOF
Flare VPN installer

Usage:
  install.sh              install or update Flare VPN
  install.sh --uninstall  remove Flare VPN
  install.sh --help       show this message
EOF
}

banner() {
    printf '\n%s' "$accent"
    cat <<'BANNER'
  ┌──────────────────────────────────────────────┐
  │   FLARE VPN   ·   OBSIDIAN                   │
  │   fast start for Linux                       │
  └──────────────────────────────────────────────┘
BANNER
    printf '%s\n' "$reset"
}

have() {
    command -v "$1" >/dev/null 2>&1
}

fetch() {
    if have curl; then
        curl -fsSL --retry 3 "$1"
    elif have wget; then
        wget -qO- "$1"
    else
        die "curl or wget is required"
    fi
}

download() {
    url=$1
    destination=$2
    if have curl; then
        if [ -t 2 ]; then
            curl -fL --retry 3 --progress-bar -o "$destination" "$url"
        else
            curl -fL --retry 3 --no-progress-meter -o "$destination" "$url"
        fi
    else
        if [ -t 2 ]; then
            wget --progress=bar:force -O "$destination" "$url"
        else
            wget -q -O "$destination" "$url"
        fi
    fi
}

checksum() {
    if have sha256sum; then
        sha256sum "$1" | cut -d' ' -f1
    elif have shasum; then
        shasum -a 256 "$1" | cut -d' ' -f1
    else
        die "sha256sum or shasum is required to verify the download"
    fi
}

verify() {
    archive=$1
    asset=$2
    sums="$tmp/SHA256SUMS"
    step "Verifying download"
    fetch "https://github.com/$REPO/releases/download/$tag/SHA256SUMS" >"$sums" ||
        die "could not download SHA256SUMS for $tag"
    expected=$(awk -v name="$asset" '$2 == name || $2 == "./" name { print $1 }' "$sums" | head -n 1)
    [ -n "$expected" ] || die "no checksum listed for $asset"
    actual=$(checksum "$archive")
    [ "$actual" = "$expected" ] || die "checksum mismatch for $asset"
    ok "checksum verified"
}

latest_tag() {
    if have curl; then
        curl -fsSIL --retry 3 -o /dev/null -w '%{url_effective}' \
            "https://github.com/$REPO/releases/latest" |
            sed 's#.*/tag/##'
    else
        fetch "https://api.github.com/repos/$REPO/releases/latest" |
            sed -n 's/.*"tag_name": *"\([^"]*\)".*/\1/p' |
            head -n 1
    fi
}

install_polkit() {
    if [ -d /etc/polkit-1/rules.d ]; then
        $SUDO tee /etc/polkit-1/rules.d/10-flarevpn-resolved.rules >/dev/null <<'POLKIT'
polkit.addRule(function(action, subject) {
    if (action.id.indexOf("org.freedesktop.resolve1.") === 0 &&
        subject.local && subject.active) {
        return polkit.Result.YES;
    }
});
POLKIT
        $SUDO chmod 644 /etc/polkit-1/rules.d/10-flarevpn-resolved.rules || true
    elif [ -d /etc/polkit-1/localauthority/50-local.d ]; then
        $SUDO tee /etc/polkit-1/localauthority/50-local.d/10-flarevpn-resolved.pkla >/dev/null <<'POLKIT'
[FlareVPN resolved permissions]
Identity=unix-user:*
Action=org.freedesktop.resolve1.*
ResultAny=yes
ResultInactive=yes
ResultActive=yes
POLKIT
    fi
}

install_portable() {
    archive=$1
    prefix=/opt/flarevpn

    step "Installing portable build"
    (cd "$tmp" && "$archive" --appimage-extract >/dev/null)
    $SUDO rm -rf "$prefix/app"
    $SUDO mkdir -p "$prefix"
    $SUDO mv "$tmp/squashfs-root" "$prefix/app"
    $SUDO ln -sf "$prefix/app/AppRun" /usr/local/bin/flarevpn

    if ! have setcap; then
        warn "setcap is missing; TUN mode will need manual capabilities"
    fi

    for core in "$prefix"/app/usr/bin/sing-box-*; do
        if [ -f "$core" ] && have setcap; then
            $SUDO setcap 'cap_net_admin,cap_net_raw,cap_sys_ptrace,cap_dac_read_search+ep' "$core" || true
        fi
    done

    install_polkit

    cat > "$tmp/flarevpn.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=Flare VPN
GenericName=VPN Client
Comment=Fast and secure VPN client with sing-box
Exec=$prefix/app/AppRun
Icon=com.flare.vpn
Terminal=false
Categories=Network;Security;
Keywords=vpn;proxy;vless;vmess;shadowsocks;hysteria;wireguard;
StartupNotify=true
StartupWMClass=com.flare.vpn
EOF
    $SUDO mkdir -p /usr/share/applications /usr/share/icons/hicolor/256x256/apps /usr/share/metainfo
    $SUDO install -m 644 "$tmp/flarevpn.desktop" /usr/share/applications/com.flare.vpn.desktop
    if [ -f "$prefix/app/com.flare.vpn.png" ]; then
        $SUDO install -m 644 "$prefix/app/com.flare.vpn.png" /usr/share/icons/hicolor/256x256/apps/com.flare.vpn.png
    fi
    if [ -f "$prefix/app/usr/share/metainfo/com.flare.vpn.appdata.xml" ]; then
        $SUDO install -m 644 "$prefix/app/usr/share/metainfo/com.flare.vpn.appdata.xml" /usr/share/metainfo/com.flare.vpn.appdata.xml
    fi
    have update-desktop-database && $SUDO update-desktop-database -q || true
}

uninstall_app() {
    step "Removing Flare VPN"
    case "$kind" in
        deb)
            $SUDO env DEBIAN_FRONTEND=noninteractive apt-get remove -y "$APP"
            ;;
        arch)
            $SUDO pacman -Rns --noconfirm "$APP"
            ;;
        rpm)
            if [ "$manager" = dnf ]; then
                $SUDO dnf remove -y "$APP"
            else
                $SUDO zypper --non-interactive remove -y "$APP"
            fi
            ;;
        appimage)
            $SUDO rm -rf /opt/flarevpn
            $SUDO rm -f /usr/local/bin/flarevpn
            $SUDO rm -f /usr/share/applications/com.flare.vpn.desktop
            $SUDO rm -f /usr/share/icons/hicolor/256x256/apps/com.flare.vpn.png
            $SUDO rm -f /usr/share/metainfo/com.flare.vpn.appdata.xml
            ;;
    esac
    $SUDO rm -f /etc/polkit-1/rules.d/10-flarevpn-resolved.rules
    $SUDO rm -f /etc/polkit-1/localauthority/50-local.d/10-flarevpn-resolved.pkla
    have update-desktop-database && $SUDO update-desktop-database -q || true
    ok "Flare VPN removed"
}

case "${1:-}" in
    -h | --help)
        usage
        exit 0
        ;;
    --uninstall)
        uninstall_requested=1
        ;;
    "")
        ;;
    *)
        die "unknown option: $1 (try --help)"
        ;;
esac

banner

if [ "$(uname -s)" != "Linux" ]; then
    die "this installer supports Linux only"
fi

case "$(uname -m)" in
    x86_64 | amd64) ;;
    *) die "unsupported architecture: $(uname -m), only x86_64 builds are published" ;;
esac

if [ "$(id -u)" -ne 0 ]; then
    have sudo || die "sudo is required to install $APP"
    step "Requesting administrator access"
    sudo -v || die "administrator access is required"
    SUDO=sudo
else
    SUDO=
fi

step "Detecting distribution"
if have pacman; then
    manager=pacman
    kind=arch
elif have apt-get; then
    manager=apt
    kind=deb
elif have dnf; then
    manager=dnf
    kind=rpm
elif have zypper; then
    manager=zypper
    kind=rpm
else
    manager=portable
    kind=appimage
fi
ok "package manager: $manager"

if [ "${uninstall_requested:-0}" -eq 1 ]; then
    uninstall_app
    exit 0
fi

step "Resolving latest release"
tag=$(latest_tag)
[ -n "$tag" ] || die "could not resolve the latest release"
version=${tag#v}
case "$version" in
    "" | *[!0-9.]*) die "unexpected release tag: $tag" ;;
esac
ok "latest version: $version"

case "$kind" in
    deb) asset="flarevpn_${version}_amd64.deb" ;;
    rpm) asset="flarevpn-${version}-1.x86_64.rpm" ;;
    arch) asset="flarevpn-${version}-1-x86_64.pkg.tar.zst" ;;
    *) asset="FlareVPN-${version}-x86_64.AppImage" ;;
esac

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' 0 2 15
archive="$tmp/$asset"
url="https://github.com/$REPO/releases/download/$tag/$asset"

step "Downloading $asset"
download "$url" "$archive"
chmod 755 "$archive"
ok "downloaded $(du -h "$archive" | cut -f1)"
verify "$archive" "$asset"

step "Installing Flare VPN"
case "$kind" in
    deb)
        $SUDO env DEBIAN_FRONTEND=noninteractive apt-get install -y "$archive"
        ;;
    arch)
        if ! $SUDO pacman -U --noconfirm "$archive"; then
            die "pacman could not install the package; run 'pacman -S --needed libxkbcommon wayland libx11 libxcb vulkan-icd-loader fontconfig freetype2 mesa libcap polkit' and retry"
        fi
        ;;
    rpm)
        if [ "$manager" = dnf ]; then
            $SUDO dnf install -y "$archive"
        elif [ "$manager" = zypper ]; then
            $SUDO zypper --non-interactive install --allow-unsigned-rpm "$archive" ||
                $SUDO zypper --non-interactive install "$archive"
        else
            $SUDO rpm -Uvh --replacepkgs "$archive"
        fi
        ;;
    appimage)
        install_portable "$archive"
        ;;
esac

printf '\n%s' "$green"
cat <<'DONE'
  ┌──────────────────────────────────────────────┐
  │   READY                                      │
  └──────────────────────────────────────────────┘
DONE
printf '%s' "$reset"
ok "Flare VPN $version is installed"
printf '  %sRun:%s %sflarevpn%s\n' "$muted" "$reset" "$bold" "$reset"
printf '  %sSite:%s https://github.com/%s\n\n' "$muted" "$reset" "$REPO"
