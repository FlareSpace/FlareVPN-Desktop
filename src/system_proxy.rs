use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::storage;

const GNOME_KEYS: &[(&str, &str)] = &[
    ("org.gnome.system.proxy", "mode"),
    ("org.gnome.system.proxy", "use-same-proxy"),
    ("org.gnome.system.proxy.http", "enabled"),
    ("org.gnome.system.proxy.http", "host"),
    ("org.gnome.system.proxy.http", "port"),
    ("org.gnome.system.proxy.https", "host"),
    ("org.gnome.system.proxy.https", "port"),
    ("org.gnome.system.proxy.ftp", "host"),
    ("org.gnome.system.proxy.ftp", "port"),
    ("org.gnome.system.proxy.socks", "host"),
    ("org.gnome.system.proxy.socks", "port"),
];

const KDE_KEYS: &[&str] = &[
    "ProxyType",
    "Authmode",
    "httpProxy",
    "httpsProxy",
    "ftpProxy",
    "socksProxy",
    "NoProxyFor",
];

#[cfg(windows)]
const REGISTRY_VALUES: &[&str] = &[
    "ProxyEnable",
    "ProxyServer",
    "ProxyOverride",
    "AutoConfigURL",
    "AutoDetect",
];

#[derive(Serialize, Deserialize)]
struct Snapshot {
    entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Entry {
    Gsettings {
        schema: String,
        key: String,
        value: String,
    },
    Kde {
        writer: String,
        key: String,
        value: Option<String>,
    },
    Registry {
        name: String,
        value_type: Option<String>,
        data: Option<String>,
    },
}

/// System proxy snapshot written before the core touches the settings. An
/// existing marker means a previous session already owns the snapshot.
pub fn capture() -> Result<()> {
    let Some(path) = marker_path() else {
        return Ok(());
    };
    if path.exists() {
        return Ok(());
    }
    let entries = platform::capture();
    if entries.is_empty() {
        return Ok(());
    }
    let snapshot = Snapshot { entries };
    let contents = serde_json::to_string(&snapshot)?;
    storage::write_atomic_durable(&path, &contents)
        .with_context(|| format!("could not write {}", path.display()))
}

/// Restoration of the snapshot captured by [`capture`]. Returns true when
/// stale settings from an earlier crash were repaired.
pub fn restore() -> bool {
    let Some(path) = marker_path() else {
        return false;
    };
    if !path.exists() {
        return false;
    }
    let Ok(contents) = std::fs::read_to_string(&path) else {
        return false;
    };
    let snapshot: Snapshot = match serde_json::from_str(&contents) {
        Ok(snapshot) => snapshot,
        Err(_) => {
            let _ = std::fs::remove_file(&path);
            return false;
        }
    };
    if platform::restore(&snapshot.entries) {
        let _ = std::fs::remove_file(&path);
    }
    true
}

fn marker_path() -> Option<PathBuf> {
    Some(crate::settings::data_dir()?.join("system_proxy.json"))
}

#[cfg(target_os = "linux")]
mod platform {
    use std::process::Command;

    use super::{Entry, GNOME_KEYS, KDE_KEYS};

    pub fn capture() -> Vec<Entry> {
        let mut entries = Vec::new();
        if command_succeeds("gsettings", &["get", "org.gnome.system.proxy", "mode"]) {
            for (schema, key) in GNOME_KEYS {
                if let Some(value) = read("gsettings", &["get", schema, key]) {
                    entries.push(Entry::Gsettings {
                        schema: (*schema).into(),
                        key: (*key).into(),
                        value,
                    });
                }
            }
        }
        if let Some(reader) = ["kreadconfig6", "kreadconfig5"]
            .into_iter()
            .find(|tool| command_succeeds(tool, &["--help"]))
        {
            let writer = if reader == "kreadconfig6" {
                "kwriteconfig6"
            } else {
                "kwriteconfig5"
            };
            if command_succeeds(writer, &["--help"]) {
                for key in KDE_KEYS {
                    let value = read(
                        reader,
                        &[
                            "--file",
                            "kioslaverc",
                            "--group",
                            "Proxy Settings",
                            "--key",
                            key,
                        ],
                    );
                    entries.push(Entry::Kde {
                        writer: writer.into(),
                        key: (*key).into(),
                        value,
                    });
                }
            }
        }
        entries
    }

    pub fn restore(entries: &[Entry]) -> bool {
        let mut restored = true;
        for entry in entries {
            match entry {
                Entry::Gsettings { schema, key, value } => {
                    let ok = Command::new("gsettings")
                        .args(["set", schema, key, value])
                        .output()
                        .map(|output| output.status.success())
                        .unwrap_or(false);
                    restored &= ok;
                }
                Entry::Kde { writer, key, value } => {
                    let mut command = Command::new(writer);
                    command.args([
                        "--file",
                        "kioslaverc",
                        "--group",
                        "Proxy Settings",
                        "--key",
                        key,
                    ]);
                    match value {
                        Some(value) => command.arg(value),
                        None => command.arg("--delete"),
                    };
                    let ok = command
                        .output()
                        .map(|output| output.status.success())
                        .unwrap_or(false);
                    restored &= ok;
                }
                Entry::Registry { .. } => {}
            }
        }
        if entries
            .iter()
            .any(|entry| matches!(entry, Entry::Kde { .. }))
        {
            let _ = Command::new("dbus-send")
                .args([
                    "--type=signal",
                    "/KIO/Scheduler",
                    "org.kde.KIO.Scheduler.reparseSlaveConfiguration",
                    "string:''",
                ])
                .output();
        }
        restored
    }

    fn command_succeeds(program: &str, args: &[&str]) -> bool {
        Command::new(program)
            .args(args)
            .output()
            .map(|output| output.status.success())
            .unwrap_or(false)
    }

    fn read(program: &str, args: &[&str]) -> Option<String> {
        let output = Command::new(program).args(args).output().ok()?;
        if !output.status.success() {
            return None;
        }
        let value = String::from_utf8_lossy(&output.stdout).trim().to_string();
        (!value.is_empty()).then_some(value)
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::ffi::c_void;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use super::{Entry, REGISTRY_VALUES};

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    pub fn capture() -> Vec<Entry> {
        REGISTRY_VALUES
            .iter()
            .map(|name| {
                let (kind, data) = read_value(name).unzip();
                Entry::Registry {
                    name: (*name).into(),
                    value_type: kind,
                    data,
                }
            })
            .collect()
    }

    pub fn restore(entries: &[Entry]) -> bool {
        let mut restored = true;
        for entry in entries {
            let Entry::Registry {
                name,
                value_type,
                data,
            } = entry
            else {
                continue;
            };
            let mut command = Command::new("reg.exe");
            command.creation_flags(0x0800_0000);
            match (value_type, data) {
                (Some(kind), Some(data)) => {
                    command.args(["add", KEY, "/v", name, "/t", kind, "/d", data, "/f"]);
                    let ok = command
                        .output()
                        .map(|output| output.status.success())
                        .unwrap_or(false);
                    restored &= ok;
                }
                _ => {
                    command.args(["delete", KEY, "/v", name, "/f"]);
                    let _ = command.output();
                }
            }
        }
        refresh();
        restored
    }

    fn read_value(name: &str) -> Option<(String, String)> {
        let output = Command::new("reg.exe")
            .creation_flags(0x0800_0000)
            .args(["query", KEY, "/v", name])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        parse_query(&String::from_utf8_lossy(&output.stdout), name)
    }

    pub(super) fn parse_query(output: &str, name: &str) -> Option<(String, String)> {
        output.lines().find_map(|line| {
            let mut parts = line.trim_start().splitn(3, char::is_whitespace);
            if parts.next()? != name {
                return None;
            }
            let kind = parts.next()?.to_string();
            let data = parts.next()?.trim_start().to_string();
            (!data.is_empty()).then_some((kind, data))
        })
    }

    fn refresh() {
        #[link(name = "wininet")]
        extern "system" {
            fn InternetSetOptionW(
                handle: *mut c_void,
                option: u32,
                buffer: *mut c_void,
                length: u32,
            ) -> i32;
        }
        const SETTINGS_CHANGED: u32 = 39;
        const REFRESH: u32 = 37;
        const PROXY_SETTINGS_CHANGED: u32 = 95;
        unsafe {
            for option in [SETTINGS_CHANGED, PROXY_SETTINGS_CHANGED, REFRESH] {
                InternetSetOptionW(std::ptr::null_mut(), option, std::ptr::null_mut(), 0);
            }
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod platform {
    use super::Entry;

    pub fn capture() -> Vec<Entry> {
        Vec::new()
    }

    pub fn restore(_entries: &[Entry]) -> bool {
        true
    }
}

#[cfg(test)]
mod snapshot_tests {
    use super::*;

    #[test]
    fn snapshot_round_trips_through_json() {
        let snapshot = Snapshot {
            entries: vec![
                Entry::Gsettings {
                    schema: "org.gnome.system.proxy".into(),
                    key: "mode".into(),
                    value: "'manual'".into(),
                },
                Entry::Kde {
                    writer: "kwriteconfig6".into(),
                    key: "ProxyType".into(),
                    value: Some("1".into()),
                },
                Entry::Registry {
                    name: "ProxyEnable".into(),
                    value_type: Some("REG_DWORD".into()),
                    data: Some("0x1".into()),
                },
            ],
        };
        let encoded = serde_json::to_string(&snapshot).unwrap();
        let decoded: Snapshot = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded.entries.len(), 3);
    }
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::platform::parse_query;

    #[test]
    fn parses_registry_query_lines() {
        let output = "\r\nHKEY_CURRENT_USER\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings\r\n    ProxyEnable    REG_DWORD    0x1\r\n";
        assert_eq!(
            parse_query(output, "ProxyEnable"),
            Some(("REG_DWORD".into(), "0x1".into()))
        );
        assert_eq!(parse_query(output, "ProxyServer"), None);
    }
}
