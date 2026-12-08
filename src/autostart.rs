#[cfg(any(target_os = "linux", target_os = "windows"))]
use std::path::PathBuf;

#[cfg(any(target_os = "linux", target_os = "windows"))]
use anyhow::Context;
use anyhow::Result;

pub fn apply(enabled: bool) -> Result<()> {
    platform::apply(enabled)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
pub fn program() -> Result<PathBuf> {
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        let path = PathBuf::from(appimage);
        if path.is_file() {
            return Ok(path);
        }
    }
    std::env::current_exe().context("could not resolve the application path")
}

#[cfg(target_os = "linux")]
mod platform {
    use std::fs;
    use std::path::PathBuf;

    use anyhow::{Context, Result};

    const FILE_NAME: &str = "com.flare.vpn.desktop";

    fn desktop_file() -> Result<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
            .context("XDG_CONFIG_HOME and HOME are unavailable")?;
        Ok(base.join("autostart").join(FILE_NAME))
    }

    pub fn apply(enabled: bool) -> Result<()> {
        let path = desktop_file()?;
        if !enabled {
            if path.exists() {
                fs::remove_file(&path)
                    .with_context(|| format!("could not remove {}", path.display()))?;
            }
            return Ok(());
        }
        let program = super::program()?;
        let executable = quote(&program.to_string_lossy());
        let contents = format!(
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Flare VPN\n\
             Comment=Flare VPN desktop client\n\
             Exec={executable} --hidden\n\
             Icon=com.flare.vpn\n\
             Terminal=false\n\
             X-GNOME-Autostart-enabled=true\n"
        );
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        fs::write(&path, contents).with_context(|| format!("could not write {}", path.display()))
    }

    fn quote(value: &str) -> String {
        let escaped = value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%");
        format!("\"{escaped}\"")
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use anyhow::{bail, Context, Result};

    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "FlareVpnObsidian";

    pub fn apply(enabled: bool) -> Result<()> {
        let mut command = Command::new("reg.exe");
        command.creation_flags(0x0800_0000);
        if enabled {
            let program = super::program()?;
            let data = format!("\"{}\" --hidden", program.display());
            command.args(["add", KEY, "/v", VALUE, "/t", "REG_SZ", "/d", &data, "/f"]);
        } else {
            command.args(["delete", KEY, "/v", VALUE, "/f"]);
        }
        let output = command.output().context("could not run reg.exe")?;
        if !output.status.success() && enabled {
            bail!(
                "could not register autostart: {}",
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(())
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod platform {
    use anyhow::Result;

    pub fn apply(_enabled: bool) -> Result<()> {
        Ok(())
    }
}
