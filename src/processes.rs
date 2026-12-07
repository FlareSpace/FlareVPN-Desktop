use std::collections::BTreeMap;
#[cfg(target_os = "linux")]
use std::collections::HashMap;
#[cfg(target_os = "linux")]
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessInfo {
    pub name: String,
    pub display_name: Option<String>,
}

const IGNORED: &[&str] = &[
    "system",
    "system idle process",
    "registry",
    "memory compression",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "fontdrvhost.exe",
    "sihost.exe",
    "dwm.exe",
    "taskhostw.exe",
    "conhost.exe",
    "searchindexer.exe",
    "searchhost.exe",
    "runtimebroker.exe",
    "ctfmon.exe",
    "spoolsv.exe",
    "audiodg.exe",
    "dllhost.exe",
    "smartscreen.exe",
    "wmiprvse.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "textinputhost.exe",
    "applicationframehost.exe",
    "systemd",
    "systemd-journald",
    "systemd-udevd",
    "systemd-timesyncd",
    "systemd-logind",
    "systemd-resolved",
    "dbus-daemon",
    "dbus-broker",
    "dbus-broker-launch",
    "polkitd",
    "rtkit-daemon",
    "accounts-daemon",
    "wpa_supplicant",
    "networkmanager",
    "thermald",
    "bluetoothd",
    "snapd",
    "colord",
    "upowerd",
    "packagekitd",
    "cron",
    "crond",
    "auditd",
    "pipewire",
    "wireplumber",
    "pipewire-pulse",
    "xdg-permission-store",
    "xdg-document-portal",
    "at-spi-bus-launcher",
    "at-spi2-registryd",
    "dconf-service",
    "kworker",
    "ksoftirqd",
    "migration",
    "watchdog",
];

fn is_ignored(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    IGNORED.contains(&lower.as_str()) || lower.starts_with("kworker")
}

#[cfg(target_os = "linux")]
fn desktop_names() -> HashMap<String, String> {
    let mut names = HashMap::new();
    let mut directories = vec![
        PathBuf::from("/usr/share/applications"),
        PathBuf::from("/usr/local/share/applications"),
        PathBuf::from("/var/lib/flatpak/exports/share/applications"),
        PathBuf::from("/var/lib/snapd/desktop/applications"),
    ];
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        directories.push(home.join(".local/share/applications"));
        directories.push(home.join(".local/share/flatpak/exports/share/applications"));
    }
    for directory in directories {
        collect_desktop_names(&directory, &mut names);
    }
    names
}

#[cfg(target_os = "linux")]
fn collect_desktop_names(directory: &Path, names: &mut HashMap<String, String>) {
    let Ok(entries) = std::fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_desktop_names(&path, names);
            continue;
        }
        if path.extension().and_then(|extension| extension.to_str()) != Some("desktop") {
            continue;
        }
        let Some((name, executable)) = parse_desktop_entry(&path) else {
            continue;
        };
        names.entry(executable).or_insert(name);
    }
}

#[cfg(target_os = "linux")]
fn parse_desktop_entry(path: &Path) -> Option<(String, String)> {
    let contents = std::fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let mut name = None;
    let mut exec = None;
    let mut hidden = false;
    for line in contents.lines() {
        let line = line.trim();
        if line == "[Desktop Entry]" {
            in_entry = true;
            continue;
        }
        if line.starts_with('[') {
            in_entry = false;
            continue;
        }
        if !in_entry {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim() {
            "Name" if name.is_none() => name = Some(value.trim().to_string()),
            "Exec" if exec.is_none() => exec = Some(value.trim().to_string()),
            "NoDisplay" | "Hidden" if value.trim().eq_ignore_ascii_case("true") => hidden = true,
            _ => {}
        }
    }
    if hidden {
        return None;
    }
    let name = name.filter(|name| !name.is_empty())?;
    let exec = exec?;
    let mut tokens = exec.split_whitespace();
    let mut executable = tokens.next()?.trim_matches(['"', '\'']).to_string();
    while matches!(
        executable.as_str(),
        "env" | "/usr/bin/env" | "flatpak" | "snap"
    ) {
        executable = tokens
            .find(|token| !token.starts_with('-') && !token.contains('='))?
            .trim_matches(['"', '\''])
            .to_string();
    }
    let executable = executable
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(&executable)
        .to_ascii_lowercase();
    (!executable.is_empty()).then_some((name, executable))
}

#[cfg(target_os = "linux")]
fn list_linux() -> Vec<ProcessInfo> {
    let names = desktop_names();
    let mut processes: BTreeMap<String, ProcessInfo> = BTreeMap::new();
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let pid = file_name.to_string_lossy();
        if !pid.chars().all(|character| character.is_ascii_digit()) {
            continue;
        }
        let Ok(executable) = std::fs::read_link(entry.path().join("exe")) else {
            continue;
        };
        let path = executable.to_string_lossy();
        let path = path.strip_suffix(" (deleted)").unwrap_or(&path);
        let Some(name) = path.rsplit(['/', '\\']).next() else {
            continue;
        };
        if name.is_empty() || is_ignored(name) {
            continue;
        }
        let key = name.to_ascii_lowercase();
        let display_name = names
            .get(&key)
            .cloned()
            .filter(|display| !display.eq_ignore_ascii_case(name));
        processes.entry(key).or_insert(ProcessInfo {
            name: name.to_string(),
            display_name,
        });
    }

    let mut processes: Vec<_> = processes.into_values().collect();
    processes.sort_by_cached_key(|process| {
        process
            .display_name
            .as_deref()
            .unwrap_or(&process.name)
            .to_ascii_lowercase()
    });
    processes
}

#[cfg(target_os = "windows")]
fn list_windows() -> Vec<ProcessInfo> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let Ok(output) = Command::new("tasklist")
        .args(["/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    else {
        return Vec::new();
    };

    let mut processes: BTreeMap<String, ProcessInfo> = BTreeMap::new();
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        let Some(rest) = line.strip_prefix('"') else {
            continue;
        };
        let Some(end) = rest.find('"') else {
            continue;
        };
        let name = &rest[..end];
        if name.is_empty() || is_ignored(name) {
            continue;
        }
        let key = name.to_ascii_lowercase();
        let display_name = name
            .strip_suffix(".exe")
            .or_else(|| name.strip_suffix(".EXE"))
            .filter(|display| !display.is_empty())
            .map(str::to_string);
        processes.entry(key).or_insert(ProcessInfo {
            name: name.to_string(),
            display_name,
        });
    }

    let mut processes: Vec<_> = processes.into_values().collect();
    processes.sort_by_cached_key(|process| {
        process
            .display_name
            .as_deref()
            .unwrap_or(&process.name)
            .to_ascii_lowercase()
    });
    processes
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn list_other() -> Vec<ProcessInfo> {
    Vec::new()
}

pub fn list() -> Vec<ProcessInfo> {
    #[cfg(target_os = "linux")]
    {
        list_linux()
    }
    #[cfg(target_os = "windows")]
    {
        list_windows()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        list_other()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_names_are_unique_and_filtered() {
        let processes = list();
        let mut names = std::collections::HashSet::new();
        for process in &processes {
            assert!(!process.name.is_empty());
            assert!(!is_ignored(&process.name));
            assert!(
                names.insert(process.name.to_ascii_lowercase()),
                "duplicate process {}",
                process.name
            );
        }
    }
}
