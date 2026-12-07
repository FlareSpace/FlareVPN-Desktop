#!/bin/sh
set -e


for file in /usr/bin/sing-box* /usr/bin/flarevpn* /usr/lib/flare*/sing-box* /usr/lib/com.flare.vpn/sing-box*; do
    if [ -f "$file" ]; then
        chmod 755 "$file" || true
        setcap 'cap_net_admin,cap_net_raw+ep' "$file" || true
    fi
done


if [ -d "/etc/polkit-1/rules.d" ]; then
    cat << 'EOF' > /etc/polkit-1/rules.d/10-flarevpn-resolved.rules
polkit.addRule(function(action, subject) {
    if (action.id.indexOf("org.freedesktop.resolve1.") === 0 &&
        subject.local && subject.active) {
        return polkit.Result.YES;
    }
});
EOF
    chmod 644 /etc/polkit-1/rules.d/10-flarevpn-resolved.rules || true
fi

exit 0
