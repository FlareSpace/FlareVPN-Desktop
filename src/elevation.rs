#[cfg(target_os = "linux")]
mod linux {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    use anyhow::{bail, Context, Result};

    const SETUP_VERSION: &str = "1";
    const CAPABILITIES: &str = "cap_net_admin,cap_net_raw,cap_sys_ptrace,cap_dac_read_search+ep";

    pub fn prepare_core(binary: &Path) -> Result<()> {
        let marker = marker_path();
        let marked = marker
            .as_ref()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .is_some_and(|value| value.trim() == marker_value(binary).trim());
        let authorized = resolved_authorized().unwrap_or(marked);
        if authorized && has_capabilities(binary) {
            return Ok(());
        }
        run_setup(&install_script(binary))?;
        let marker = marker.context("FlareVPN data directory is unavailable")?;
        if let Some(parent) = marker.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
        }
        std::fs::write(&marker, marker_value(binary))
            .with_context(|| format!("could not write {}", marker.display()))?;
        if !has_capabilities(binary) {
            bail!(
                "network capabilities were not applied to {}",
                binary.display()
            );
        }
        Ok(())
    }

    fn run_setup(script: &str) -> Result<()> {
        let elevated = unsafe { libc::geteuid() } != 0;
        let mut command = Command::new(if elevated {
            pkexec()
        } else {
            PathBuf::from("/bin/sh")
        });
        if elevated {
            command.args(["/bin/sh", "-c", script]);
        } else {
            command.args(["-c", script]);
        }
        let status = command
            .stdin(Stdio::null())
            .status()
            .context("pkexec is unavailable")?;
        if !status.success() {
            bail!(
                "administrator authorization is required once to grant the VPN core network access"
            );
        }
        Ok(())
    }

    fn pkexec() -> PathBuf {
        const CANDIDATES: [&str; 3] = ["/usr/bin/pkexec", "/bin/pkexec", "/usr/local/bin/pkexec"];
        CANDIDATES
            .iter()
            .map(PathBuf::from)
            .find(|path| path.is_file())
            .unwrap_or_else(|| PathBuf::from("pkexec"))
    }

    // Non-interactive probe: polkit answers `auth_admin_keep` without a prompt
    // when no rule grants the action.
    fn resolved_authorized() -> Option<bool> {
        const CANDIDATES: [&str; 3] =
            ["/usr/bin/pkcheck", "/bin/pkcheck", "/usr/local/bin/pkcheck"];
        let program = CANDIDATES
            .iter()
            .map(PathBuf::from)
            .find(|path| path.is_file())?;
        let output = Command::new(program)
            .args([
                "--action-id",
                "org.freedesktop.resolve1.set-dns-servers",
                "--process",
                &std::process::id().to_string(),
            ])
            .stdin(Stdio::null())
            .output()
            .ok()?;
        Some(output.status.success())
    }

    fn install_script(binary: &Path) -> String {
        let target = shell_quote(&binary.to_string_lossy());
        format!(
            "set -e\n\
             if command -v setcap >/dev/null 2>&1; then\n\
             \tsetcap '{CAPABILITIES}' {target}\n\
             else\n\
             \techo 'setcap is missing' >&2\n\
             \texit 1\n\
             fi\n\
             rule=/etc/polkit-1/rules.d/10-flarevpn-resolved.rules\n\
             if [ -d /etc/polkit-1 ]; then\n\
             \tmkdir -p /etc/polkit-1/rules.d\n\
             \tcat > \"$rule\" <<'EOF'\n\
             polkit.addRule(function(action, subject) {{\n\
             \tif (action.id.indexOf('org.freedesktop.resolve1.') === 0 && subject.local && subject.active) {{\n\
             \t\treturn polkit.Result.YES;\n\
             \t}}\n\
             }});\n\
             EOF\n\
             \tchmod 644 \"$rule\"\n\
             elif [ -d /etc/polkit-1/localauthority/50-local.d ]; then\n\
             \tcat > /etc/polkit-1/localauthority/50-local.d/10-flarevpn-resolved.pkla <<'EOF'\n\
             [FlareVPN resolved permissions]\n\
             Identity=unix-user:*\n\
             Action=org.freedesktop.resolve1.*\n\
             ResultAny=yes\n\
             ResultInactive=yes\n\
             ResultActive=yes\n\
             EOF\n\
             fi\n"
        )
    }

    fn has_capabilities(binary: &Path) -> bool {
        for candidate in ["getcap", "/usr/sbin/getcap", "/sbin/getcap"] {
            let Ok(output) = Command::new(candidate).arg(binary).output() else {
                continue;
            };
            return output.status.success()
                && String::from_utf8_lossy(&output.stdout).contains("cap_net_admin");
        }
        false
    }

    fn marker_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|home| home.join(".local/share"))
            })?;
        Some(base.join("flarevpn-gpui").join("linux_setup"))
    }

    fn marker_value(binary: &Path) -> String {
        format!("{SETUP_VERSION}\n{}\n", binary.display())
    }

    fn shell_quote(value: &str) -> String {
        format!("'{}'", value.replace('\'', "'\\''"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn install_script_is_valid_shell() {
            let script = install_script(Path::new("/tmp/sing box's binary"));
            let output = Command::new("sh")
                .args(["-n", "-c", &script])
                .output()
                .expect("shell is unavailable");
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[cfg(target_os = "linux")]
pub use linux::prepare_core;
