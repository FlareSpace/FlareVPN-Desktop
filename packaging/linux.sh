#!/usr/bin/env bash
set -euo pipefail

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/Cargo.toml" | head -n 1)
dist=${1:-"$root/dist"}
app=flarevpn-obsidian
core=sing-box-x86_64-unknown-linux-gnu
binary=$root/target/release/$app
core_binary=$root/backend/bin/$core

if [[ ! -x "$binary" ]]; then
    echo "missing release binary: $binary" >&2
    exit 1
fi
if [[ ! -f "$core_binary" ]]; then
    echo "missing sing-box core: $core_binary" >&2
    exit 1
fi

mkdir -p "$dist"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

stage_root() {
    local target=$1
    mkdir -p \
        "$target/usr/lib/flarevpn" \
        "$target/usr/bin" \
        "$target/usr/share/applications" \
        "$target/usr/share/icons/hicolor/256x256/apps" \
        "$target/usr/share/metainfo" \
        "$target/usr/share/pixmaps"
    install -m 755 "$binary" "$target/usr/lib/flarevpn/$app"
    install -m 755 "$core_binary" "$target/usr/lib/flarevpn/$core"
    ln -s "/usr/lib/flarevpn/$app" "$target/usr/bin/$app"
    ln -s "/usr/lib/flarevpn/$app" "$target/usr/bin/flarevpn"
    install -m 644 "$root/packaging/com.flare.vpn.desktop" "$target/usr/share/applications/com.flare.vpn.desktop"
    install -m 644 "$root/packaging/com.flare.vpn.appdata.xml" "$target/usr/share/metainfo/com.flare.vpn.appdata.xml"
    install -m 644 "$root/packaging/icon-256.png" "$target/usr/share/icons/hicolor/256x256/apps/com.flare.vpn.png"
    install -m 644 "$root/packaging/icon-256.png" "$target/usr/share/pixmaps/flarevpn.png"
}

write_postinst() {
    cat <<'SCRIPT'
#!/bin/sh
set -e

for file in /usr/lib/flarevpn/sing-box-*; do
    if [ -f "$file" ]; then
        chmod 755 "$file" || true
        if command -v setcap >/dev/null 2>&1; then
            setcap 'cap_net_admin,cap_net_raw,cap_sys_ptrace,cap_dac_read_search+ep' "$file" || true
        fi
    fi
done

if [ -d /etc/polkit-1/rules.d ]; then
    cat > /etc/polkit-1/rules.d/10-flarevpn-resolved.rules <<'POLKIT'
polkit.addRule(function(action, subject) {
    if (action.id.indexOf("org.freedesktop.resolve1.") === 0 &&
        subject.local && subject.active) {
        return polkit.Result.YES;
    }
});
POLKIT
    chmod 644 /etc/polkit-1/rules.d/10-flarevpn-resolved.rules || true
elif [ -d /etc/polkit-1/localauthority/50-local.d ]; then
    cat > /etc/polkit-1/localauthority/50-local.d/10-flarevpn-resolved.pkla <<'POLKIT'
[FlareVPN resolved permissions]
Identity=unix-user:*
Action=org.freedesktop.resolve1.*
ResultAny=yes
ResultInactive=yes
ResultActive=yes
POLKIT
fi

command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
exit 0
SCRIPT
}

write_postinst > "$work/postinst"
chmod 755 "$work/postinst"

stage_root "$work/deb"
mkdir -p "$work/deb/DEBIAN"
size=$(du -sk "$work/deb/usr" | cut -f1)
cat > "$work/deb/DEBIAN/control" <<CONTROL
Package: flarevpn
Version: $version
Section: net
Priority: optional
Architecture: amd64
Installed-Size: $size
Maintainer: Flare Space <flarespace@users.noreply.github.com>
Homepage: https://github.com/FlareSpace/FlareVPN-Desktop
Depends: libc6 (>= 2.35), libxkbcommon0, libxkbcommon-x11-0, libwayland-client0, libx11-6, libxcb1, libxcb-render0, libxcb-shape0, libxcb-xfixes0, libvulkan1, libfontconfig1, libfreetype6, libgl1, libegl1, libdbus-1-3, libcap2-bin
Recommends: policykit-1 | pkexec
Description: Flare VPN desktop client
 Fast and secure VPN client built with GPUI and powered by sing-box.
 Supports VLESS, VMess, Shadowsocks, Hysteria 2, Trojan, WireGuard and more.
CONTROL
cp "$work/postinst" "$work/deb/DEBIAN/postinst"
chmod 755 "$work/deb/DEBIAN/postinst"
dpkg-deb --build --root-owner-group "$work/deb" "$dist/flarevpn_${version}_amd64.deb" >/dev/null
echo "built flarevpn_${version}_amd64.deb"

cp "$work/postinst" "$work/rpm-postinst"
mkdir -p "$work/rpm/SPECS" "$work/rpm/SOURCES" "$work/rpm/BUILD" "$work/rpm/RPMS" "$work/rpm/SRPMS"
install -m 755 "$binary" "$work/rpm/SOURCES/$app"
install -m 755 "$core_binary" "$work/rpm/SOURCES/$core"
install -m 644 "$root/packaging/com.flare.vpn.desktop" "$work/rpm/SOURCES/com.flare.vpn.desktop"
install -m 644 "$root/packaging/com.flare.vpn.appdata.xml" "$work/rpm/SOURCES/com.flare.vpn.appdata.xml"
install -m 644 "$root/packaging/icon-256.png" "$work/rpm/SOURCES/com.flare.vpn.png"
cat > "$work/rpm/SPECS/flarevpn.spec" <<SPEC
Name: flarevpn
Version: $version
Release: 1
Summary: Fast and secure VPN client built with GPUI and powered by sing-box
License: GPL-3.0-only
URL: https://github.com/FlareSpace/FlareVPN-Desktop
BuildArch: x86_64
Requires: (libxkbcommon or libxkbcommon0)
Requires: (libxkbcommon-x11 or libxkbcommon-x11-0)
Requires: (wayland or libwayland-client or libwayland-client0)
Requires: (libX11 or libX11-6)
Requires: (libxcb or libxcb1)
Requires: (vulkan-loader or libvulkan1)
Requires: (fontconfig or libfontconfig1)
Requires: (freetype or libfreetype6)
Requires: (mesa-libGL or Mesa-libGL1 or libGL1)
Requires: (mesa-libEGL or Mesa-libEGL1 or libEGL1)
Requires: (dbus-libs or libdbus-1-3)
Requires: (libcap or libcap-progs)
Requires: polkit
Source0: $app
Source1: $core
Source2: com.flare.vpn.desktop
Source3: com.flare.vpn.png
Source4: com.flare.vpn.appdata.xml

%description
Flare VPN is a fast and secure VPN client built with GPUI and powered by sing-box.
It supports VLESS, VMess, Shadowsocks, Hysteria 2, Trojan, WireGuard and more.

%install
rm -rf %{buildroot}
install -Dm755 %{_sourcedir}/$app %{buildroot}/usr/lib/flarevpn/$app
install -Dm755 %{_sourcedir}/$core %{buildroot}/usr/lib/flarevpn/$core
mkdir -p %{buildroot}/usr/bin
ln -s /usr/lib/flarevpn/$app %{buildroot}/usr/bin/$app
ln -s /usr/lib/flarevpn/$app %{buildroot}/usr/bin/flarevpn
install -Dm644 %{_sourcedir}/com.flare.vpn.desktop %{buildroot}/usr/share/applications/com.flare.vpn.desktop
install -Dm644 %{_sourcedir}/com.flare.vpn.appdata.xml %{buildroot}/usr/share/metainfo/com.flare.vpn.appdata.xml
install -Dm644 %{_sourcedir}/com.flare.vpn.png %{buildroot}/usr/share/icons/hicolor/256x256/apps/com.flare.vpn.png
install -Dm644 %{_sourcedir}/com.flare.vpn.png %{buildroot}/usr/share/pixmaps/flarevpn.png

%post
$(cat "$work/rpm-postinst")

%files
/usr/lib/flarevpn
/usr/bin/flarevpn
/usr/bin/$app
/usr/share/applications/com.flare.vpn.desktop
/usr/share/metainfo/com.flare.vpn.appdata.xml
/usr/share/icons/hicolor/256x256/apps/com.flare.vpn.png
/usr/share/pixmaps/flarevpn.png
SPEC
rpmbuild --quiet \
    --define "_topdir $work/rpm" \
    --define "_build_id_links none" \
    -bb "$work/rpm/SPECS/flarevpn.spec" >/dev/null
cp "$work/rpm/RPMS/x86_64/flarevpn-${version}-1.x86_64.rpm" "$dist/"
echo "built flarevpn-${version}-1.x86_64.rpm"

stage_root "$work/arch"
size=$(du -sb "$work/arch/usr" | cut -f1)
cat > "$work/arch/.PKGINFO" <<PKGINFO
pkgname = flarevpn
pkgbase = flarevpn
pkgver = ${version}-1
pkgdesc = Fast and secure VPN client built with GPUI and powered by sing-box
url = https://github.com/FlareSpace/FlareVPN-Desktop
builddate = $(date +%s)
packager = Flare Space
size = $size
arch = x86_64
license = GPL-3.0-only
depend = glibc
depend = libxkbcommon
depend = wayland
depend = libx11
depend = libxcb
depend = vulkan-icd-loader
depend = fontconfig
depend = freetype2
depend = mesa
depend = dbus
depend = libcap
depend = polkit
PKGINFO
cat > "$work/arch/.INSTALL" <<'INSTALL'
post_install() {
    for file in /usr/lib/flarevpn/sing-box-*; do
        if [ -f "$file" ]; then
            chmod 755 "$file" || true
            if command -v setcap >/dev/null 2>&1; then
                setcap 'cap_net_admin,cap_net_raw,cap_sys_ptrace,cap_dac_read_search+ep' "$file" || true
            fi
        fi
    done

    if [ -d /etc/polkit-1/rules.d ]; then
        cat > /etc/polkit-1/rules.d/10-flarevpn-resolved.rules <<'POLKIT'
polkit.addRule(function(action, subject) {
    if (action.id.indexOf("org.freedesktop.resolve1.") === 0 &&
        subject.local && subject.active) {
        return polkit.Result.YES;
    }
});
POLKIT
        chmod 644 /etc/polkit-1/rules.d/10-flarevpn-resolved.rules || true
    elif [ -d /etc/polkit-1/localauthority/50-local.d ]; then
        cat > /etc/polkit-1/localauthority/50-local.d/10-flarevpn-resolved.pkla <<'POLKIT'
[FlareVPN resolved permissions]
Identity=unix-user:*
Action=org.freedesktop.resolve1.*
ResultAny=yes
ResultInactive=yes
ResultActive=yes
POLKIT
    fi
}

post_upgrade() {
    post_install
}
INSTALL
bsdtar --uid 0 --gid 0 -c -f - -C "$work/arch" .PKGINFO .INSTALL usr | zstd -z -19 -T0 > "$dist/flarevpn-${version}-1-x86_64.pkg.tar.zst"
echo "built flarevpn-${version}-1-x86_64.pkg.tar.zst"

appdir=$work/AppDir
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/icons/hicolor/256x256/apps" "$appdir/usr/share/metainfo"
install -m 755 "$binary" "$appdir/usr/bin/$app"
install -m 755 "$core_binary" "$appdir/usr/bin/$core"
install -m 644 "$root/packaging/com.flare.vpn.desktop" "$appdir/com.flare.vpn.desktop"
install -m 644 "$root/packaging/com.flare.vpn.desktop" "$appdir/usr/share/applications/com.flare.vpn.desktop"
install -m 644 "$root/packaging/com.flare.vpn.appdata.xml" "$appdir/usr/share/metainfo/com.flare.vpn.appdata.xml"
install -m 644 "$root/packaging/icon-256.png" "$appdir/com.flare.vpn.png"
install -m 644 "$root/packaging/icon-256.png" "$appdir/.DirIcon"
install -m 644 "$root/packaging/icon-256.png" "$appdir/usr/share/icons/hicolor/256x256/apps/com.flare.vpn.png"
cat > "$appdir/AppRun" <<'APPRUN'
#!/bin/sh
set -e
here=$(dirname "$(readlink -f "$0")")
if [ -n "${APPIMAGE:-}" ]; then
    cache_root=${XDG_CACHE_HOME:-${HOME:-/tmp}/.cache}
    cache="$cache_root/flarevpn-obsidian/appimage/$(basename "$APPIMAGE")-$(stat -c '%s-%Y' "$APPIMAGE")"
    if [ ! -x "$cache/flarevpn-obsidian" ]; then
        rm -rf "$cache_root/flarevpn-obsidian/appimage"
        mkdir -p "$cache"
        cp "$here/usr/bin/flarevpn-obsidian" "$cache/"
        cp "$here/usr/bin/"sing-box-* "$cache/"
        chmod 755 "$cache"/*
    fi
    exec "$cache/flarevpn-obsidian" "$@"
fi
exec "$here/usr/bin/flarevpn-obsidian" "$@"
APPRUN
chmod 755 "$appdir/AppRun"

tool=${APPIMAGETOOL:-"$work/appimagetool-x86_64.AppImage"}
if [[ ! -x "$tool" ]]; then
    curl -fsSL --retry 3 \
        -o "$tool" \
        https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-x86_64.AppImage
    chmod 755 "$tool"
fi
ARCH=x86_64 "$tool" --appimage-extract-and-run "$appdir" "$dist/FlareVPN-${version}-x86_64.AppImage" >/dev/null
echo "built FlareVPN-${version}-x86_64.AppImage"

echo
echo "artifacts in $dist"
ls -lh "$dist"
