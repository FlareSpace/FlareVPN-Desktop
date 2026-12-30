use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::http;

pub const RELEASES_PAGE: &str = "https://github.com/FlareSpace/FlareVPN-Desktop/releases/latest";
const RELEASES_API: &str =
    "https://api.github.com/repos/FlareSpace/FlareVPN-Desktop/releases/latest";
const USER_AGENT: &str = concat!("FlareVPN-Obsidian/", env!("CARGO_PKG_VERSION"));
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateCheckFrequency {
    #[default]
    Daily,
    Weekly,
    Monthly,
}

impl UpdateCheckFrequency {
    pub fn interval_secs(self) -> i64 {
        match self {
            Self::Daily => 86_400,
            Self::Weekly => 604_800,
            Self::Monthly => 2_592_000,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallKind {
    Deb,
    Rpm,
    Arch,
    AppImageFile,
    AppImagePortable,
    #[cfg_attr(not(windows), allow(dead_code))]
    WindowsSetup,
    #[cfg_attr(not(windows), allow(dead_code))]
    WindowsPortable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpdateRelease {
    pub version: String,
    pub tag: String,
    pub notes: String,
    pub html_url: String,
    pub asset_name: String,
    pub download_url: String,
    pub asset_size: u64,
    pub sums_url: Option<String>,
    pub kind: InstallKind,
}

#[derive(Clone, Debug, Default)]
pub enum UpdateStatus {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(UpdateRelease),
    Downloading {
        release: UpdateRelease,
        downloaded: u64,
        total: u64,
    },
    Verifying {
        release: UpdateRelease,
    },
    ReadyToInstall {
        release: UpdateRelease,
        path: PathBuf,
    },
    Installing {
        release: UpdateRelease,
    },
    Error(String),
}

impl UpdateStatus {
    pub fn show_footer_badge(&self) -> bool {
        matches!(
            self,
            Self::Available(_)
                | Self::Downloading { .. }
                | Self::Verifying { .. }
                | Self::ReadyToInstall { .. }
                | Self::Installing { .. }
        )
    }

    pub fn is_busy(&self) -> bool {
        matches!(
            self,
            Self::Checking | Self::Downloading { .. } | Self::Verifying { .. } | Self::Installing { .. }
        )
    }

    pub fn progress(&self) -> f32 {
        match self {
            Self::Downloading {
                downloaded, total, ..
            } => {
                if *total == 0 {
                    0.
                } else {
                    (*downloaded as f32 / *total as f32).clamp(0., 1.)
                }
            }
            Self::Verifying { .. } | Self::ReadyToInstall { .. } | Self::Installing { .. } => 1.,
            _ => 0.,
        }
    }

    pub fn release(&self) -> Option<&UpdateRelease> {
        match self {
            Self::Available(release)
            | Self::Downloading { release, .. }
            | Self::Verifying { release }
            | Self::ReadyToInstall { release, .. }
            | Self::Installing { release } => Some(release),
            _ => None,
        }
    }
}

#[derive(Deserialize)]
struct ReleasePayload {
    tag_name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<AssetPayload>,
}

#[derive(Deserialize)]
struct AssetPayload {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

pub fn parse_version(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw
        .trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()?;
    let mut parts = trimmed.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = match parts.next() {
        Some(part) => part.parse().ok()?,
        None => 0,
    };
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn is_newer(current: &str, candidate: &str) -> bool {
    match (parse_version(current), parse_version(candidate)) {
        (Some(cur), Some(new)) => new > cur,
        _ => false,
    }
}

pub fn updates_dir() -> PathBuf {
    std::env::temp_dir().join("flarevpn-updates")
}

pub fn format_bytes(bytes: u64) -> String {
    const MB: f64 = 1024. * 1024.;
    const KB: f64 = 1024.;
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / MB)
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn detect_install_kind() -> InstallKind {
    #[cfg(windows)]
    {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|path| path.parent().map(Path::to_path_buf));
        if let Some(dir) = exe_dir {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
                    if name.starts_with("unins") && name.ends_with(".exe") {
                        return InstallKind::WindowsSetup;
                    }
                }
            }
        }
        InstallKind::WindowsPortable
    }

    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("APPIMAGE").is_some() {
            return InstallKind::AppImageFile;
        }
        if std::env::current_exe()
            .is_ok_and(|path| path.starts_with("/opt/flarevpn"))
        {
            return InstallKind::AppImagePortable;
        }
        if command_succeeds("dpkg", &["-s", "flarevpn"]) {
            return InstallKind::Deb;
        }
        if command_succeeds("pacman", &["-Q", "flarevpn"]) {
            return InstallKind::Arch;
        }
        if command_succeeds("rpm", &["-q", "flarevpn"]) {
            return InstallKind::Rpm;
        }
        if has_command("pacman") {
            InstallKind::Arch
        } else if has_command("apt-get") {
            InstallKind::Deb
        } else if has_command("dnf") || has_command("zypper") {
            InstallKind::Rpm
        } else {
            InstallKind::AppImagePortable
        }
    }

    #[cfg(not(any(windows, target_os = "linux")))]
    {
        InstallKind::AppImagePortable
    }
}

pub async fn check_latest() -> Result<Option<UpdateRelease>> {
    let bytes = http::get_bytes(
        RELEASES_API,
        USER_AGENT,
        Some("application/vnd.github+json"),
        CHECK_TIMEOUT,
    )
    .await
    .context("failed to query GitHub releases")?;
    let payload: ReleasePayload =
        serde_json::from_slice(&bytes).context("invalid GitHub release response")?;
    if !is_newer(current_version(), &payload.tag_name) {
        return Ok(None);
    }

    let version = payload
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();
    let kind = detect_install_kind();
    let asset = pick_asset(&payload.assets, kind, &version)
        .ok_or_else(|| anyhow!("no compatible release asset found for {version}"))?;
    let sums_url = payload
        .assets
        .iter()
        .find(|item| item.name == "SHA256SUMS")
        .map(|item| item.browser_download_url.clone());

    Ok(Some(UpdateRelease {
        version,
        tag: payload.tag_name,
        notes: payload.body.trim().to_string(),
        html_url: if payload.html_url.trim().is_empty() {
            RELEASES_PAGE.to_string()
        } else {
            payload.html_url
        },
        asset_name: asset.name.clone(),
        download_url: asset.browser_download_url.clone(),
        asset_size: asset.size,
        sums_url,
        kind,
    }))
}

fn pick_asset<'a>(
    assets: &'a [AssetPayload],
    kind: InstallKind,
    version: &str,
) -> Option<&'a AssetPayload> {
    let candidates: &[&str] = match kind {
        InstallKind::Deb => &["FlareVPN-linux-x64.deb"],
        InstallKind::Rpm => &["FlareVPN-linux-x64.rpm"],
        InstallKind::Arch => &["FlareVPN-linux-x64.pkg.tar.zst"],
        InstallKind::AppImageFile | InstallKind::AppImagePortable => {
            &["FlareVPN-linux-x64.AppImage"]
        }
        InstallKind::WindowsSetup => &["FlareVPN-windows-x64-setup.exe"],
        InstallKind::WindowsPortable => &["FlareVPN-windows-x64.zip"],
    };
    let versioned = match kind {
        InstallKind::Deb => format!("flarevpn_{version}_amd64.deb"),
        InstallKind::Rpm => format!("flarevpn-{version}-1.x86_64.rpm"),
        InstallKind::Arch => format!("flarevpn-{version}-1-x86_64.pkg.tar.zst"),
        InstallKind::AppImageFile | InstallKind::AppImagePortable => {
            format!("FlareVPN-{version}-x86_64.AppImage")
        }
        InstallKind::WindowsSetup => format!("FlareVPN-{version}-windows-x64-setup.exe"),
        InstallKind::WindowsPortable => format!("FlareVPN-{version}-windows-x64.zip"),
    };
    assets
        .iter()
        .find(|asset| asset.name == versioned)
        .or_else(|| {
            candidates
                .iter()
                .find_map(|name| assets.iter().find(|asset| asset.name == *name))
        })
}

pub async fn download_release(
    release: &UpdateRelease,
    cancel: Arc<AtomicBool>,
    on_progress: impl Fn(u64, u64) + Send + 'static,
) -> Result<PathBuf> {
    let dir = updates_dir();
    std::fs::create_dir_all(&dir)?;
    let target = dir.join(&release.asset_name);
    let partial = dir.join(format!("{}.part", release.asset_name));
    let _ = std::fs::remove_file(&partial);

    http::download_to_file(
        &release.download_url,
        USER_AGENT,
        partial.clone(),
        cancel,
        on_progress,
    )
    .await?;

    if target.exists() {
        let _ = std::fs::remove_file(&target);
    }
    std::fs::rename(&partial, &target).with_context(|| {
        format!(
            "failed to move downloaded update to {}",
            target.display()
        )
    })?;
    Ok(target)
}

pub async fn verify_sha256(
    path: PathBuf,
    sums_url: Option<String>,
    asset_name: String,
) -> Result<()> {
    let Some(sums_url) = sums_url else {
        return Ok(());
    };
    let bytes = http::get_bytes(&sums_url, USER_AGENT, None, CHECK_TIMEOUT)
        .await
        .context("failed to download SHA256SUMS")?;
    let text = String::from_utf8_lossy(&bytes);
    let expected = parse_sha256_sums(&text, &asset_name)
        .ok_or_else(|| anyhow!("no checksum listed for {asset_name}"))?;
    let actual = sha256_file(&path)?;
    if !actual.eq_ignore_ascii_case(&expected) {
        bail!("checksum mismatch for {asset_name}");
    }
    Ok(())
}

fn parse_sha256_sums(contents: &str, asset_name: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        let Some((hash, rest)) = trimmed.split_once(char::is_whitespace) else {
            continue;
        };
        if hash.len() != 64 || !hash.chars().all(|ch| ch.is_ascii_hexdigit()) {
            continue;
        }
        let name = rest.trim().trim_start_matches('*').trim_start_matches("./");
        if name == asset_name {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn install_update(kind: InstallKind, path: &Path) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        install_linux(kind, path)
    }

    #[cfg(windows)]
    {
        install_windows(kind, path)
    }

    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = (kind, path);
        bail!("automatic installation is not supported on this platform")
    }
}

#[cfg(target_os = "linux")]
fn has_command(name: &str) -> bool {
    std::process::Command::new("sh")
        .args(["-c", &format!("command -v {name} >/dev/null 2>&1")])
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(target_os = "linux")]
fn command_succeeds(program: &str, args: &[&str]) -> bool {
    std::process::Command::new(program)
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[cfg(target_os = "linux")]
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

#[cfg(target_os = "linux")]
fn pkexec() -> PathBuf {
    const CANDIDATES: [&str; 3] = ["/usr/bin/pkexec", "/bin/pkexec", "/usr/local/bin/pkexec"];
    CANDIDATES
        .iter()
        .map(PathBuf::from)
        .find(|path| path.is_file())
        .unwrap_or_else(|| PathBuf::from("pkexec"))
}

#[cfg(target_os = "linux")]
fn run_elevated_shell(script: &str) -> Result<()> {
    use std::process::{Command, Stdio};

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
        .context("failed to run elevated installer")?;
    if !status.success() {
        bail!("installation failed or authorization was cancelled");
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn spawn_detached(program: &Path) {
    use std::process::{Command, Stdio};
    let _ = Command::new(program)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

#[cfg(target_os = "linux")]
fn install_linux(kind: InstallKind, path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    match kind {
        InstallKind::AppImageFile => {
            let target = std::env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .ok_or_else(|| anyhow!("APPIMAGE path is unavailable"))?;
            let staged = target.with_extension("AppImage.new");
            std::fs::copy(path, &staged).with_context(|| {
                format!("failed to copy update to {}", staged.display())
            })?;
            let mut perms = std::fs::metadata(&staged)?.permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&staged, perms)?;
            std::fs::rename(&staged, &target).with_context(|| {
                format!("failed to replace {}", target.display())
            })?;
            let _ = std::fs::remove_file(path);
            spawn_detached(&target);
            Ok(())
        }
        InstallKind::AppImagePortable => {
            let archive = shell_quote(&path.to_string_lossy());
            let script = format!(
                "set -e\n\
                 tmp=$(mktemp -d)\n\
                 trap 'rm -rf \"$tmp\"' EXIT\n\
                 chmod 755 {archive}\n\
                 (cd \"$tmp\" && {archive} --appimage-extract >/dev/null)\n\
                 rm -rf /opt/flarevpn/app\n\
                 mkdir -p /opt/flarevpn\n\
                 mv \"$tmp/squashfs-root\" /opt/flarevpn/app\n\
                 ln -sf /opt/flarevpn/app/AppRun /usr/local/bin/flarevpn\n\
                 if command -v setcap >/dev/null 2>&1; then\n\
                 \tfor core in /opt/flarevpn/app/usr/bin/sing-box-*; do\n\
                 \t\t[ -f \"$core\" ] && setcap 'cap_net_admin,cap_net_raw,cap_sys_ptrace,cap_dac_read_search+ep' \"$core\" || true\n\
                 \tdone\n\
                 fi\n"
            );
            run_elevated_shell(&script)?;
            let _ = std::fs::remove_file(path);
            spawn_detached(Path::new("/usr/local/bin/flarevpn"));
            Ok(())
        }
        InstallKind::Deb => {
            let archive = shell_quote(&path.to_string_lossy());
            let script = format!("set -e\nDEBIAN_FRONTEND=noninteractive apt-get install -y {archive}\n");
            run_elevated_shell(&script)?;
            let _ = std::fs::remove_file(path);
            spawn_detached(Path::new("/usr/bin/flarevpn"));
            Ok(())
        }
        InstallKind::Arch => {
            let archive = shell_quote(&path.to_string_lossy());
            let script = format!("set -e\npacman -U --noconfirm {archive}\n");
            run_elevated_shell(&script)?;
            let _ = std::fs::remove_file(path);
            spawn_detached(Path::new("/usr/bin/flarevpn"));
            Ok(())
        }
        InstallKind::Rpm => {
            let archive = shell_quote(&path.to_string_lossy());
            let script = if has_command("dnf") {
                format!("set -e\ndnf install -y {archive}\n")
            } else if has_command("zypper") {
                format!(
                    "set -e\nzypper --non-interactive install --allow-unsigned-rpm {archive} || zypper --non-interactive install {archive}\n"
                )
            } else {
                format!("set -e\nrpm -Uvh --replacepkgs {archive}\n")
            };
            run_elevated_shell(&script)?;
            let _ = std::fs::remove_file(path);
            spawn_detached(Path::new("/usr/bin/flarevpn"));
            Ok(())
        }
        InstallKind::WindowsSetup | InstallKind::WindowsPortable => {
            bail!("unsupported installer package on Linux")
        }
    }
}

#[cfg(windows)]
fn install_windows(kind: InstallKind, path: &Path) -> Result<()> {
    use std::process::{Command, Stdio};

    let exe = std::env::current_exe().context("could not resolve executable path")?;
    let exe_str = exe.to_string_lossy();
    let archive_str = path.to_string_lossy();

    match kind {
        InstallKind::WindowsSetup => {
            let cmd = format!(
                "timeout /t 1 /nobreak >nul & start \"\" /wait \"{archive_str}\" /SILENT /NORESTART /CLOSEAPPLICATIONS && del /f /q \"{archive_str}\" & start \"\" \"{exe_str}\""
            );
            Command::new("cmd")
                .args(["/C", &cmd])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .context("failed to launch Windows installer")?;
            Ok(())
        }
        InstallKind::WindowsPortable => {
            let exe_dir = exe
                .parent()
                .ok_or_else(|| anyhow!("executable directory is unavailable"))?;
            let staging = updates_dir().join("portable-stage");
            let _ = std::fs::remove_dir_all(&staging);
            std::fs::create_dir_all(&staging)?;
            let ps_script = format!(
                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                archive_str.replace('\'', "''"),
                staging.to_string_lossy().replace('\'', "''")
            );
            let status = Command::new("powershell")
                .args(["-NoProfile", "-Command", &ps_script])
                .stdin(Stdio::null())
                .status()
                .context("failed to extract portable update archive")?;
            if !status.success() {
                bail!("failed to extract update archive");
            }
            let staging_str = staging.to_string_lossy();
            let dir_str = exe_dir.to_string_lossy();
            let cmd = format!(
                "timeout /t 2 /nobreak >nul & xcopy /e /y /q \"{staging_str}\\*\" \"{dir_str}\\\" >nul & rmdir /s /q \"{staging_str}\" & del /f /q \"{archive_str}\" & start \"\" \"{exe_str}\""
            );
            Command::new("cmd")
                .args(["/C", &cmd])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .context("failed to launch portable update helper")?;
            Ok(())
        }
        _ => bail!("unsupported installer package on Windows"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert_eq!(parse_version("v2.0.9"), Some((2, 0, 9)));
        assert_eq!(parse_version("2.1"), Some((2, 1, 0)));
        assert_eq!(parse_version("2.1.0-beta.1"), Some((2, 1, 0)));
        assert!(is_newer("2.0.6", "v2.0.9"));
        assert!(is_newer("2.0.6", "2.1.0"));
        assert!(!is_newer("2.0.6", "v2.0.6"));
        assert!(!is_newer("2.0.6", "v2.0.5"));
    }

    #[test]
    fn parses_sha256_sums() {
        let hash = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let text = format!("{hash}  ./flarevpn_2.0.9_amd64.deb\n");
        assert_eq!(
            parse_sha256_sums(&text, "flarevpn_2.0.9_amd64.deb").as_deref(),
            Some(hash)
        );
        assert_eq!(parse_sha256_sums(&text, "other.deb"), None);
    }

    #[test]
    fn picks_versioned_or_alias_asset() {
        let assets = vec![
            AssetPayload {
                name: "FlareVPN-linux-x64.deb".into(),
                browser_download_url: "https://example.com/alias.deb".into(),
                size: 10,
            },
            AssetPayload {
                name: "flarevpn_2.0.9_amd64.deb".into(),
                browser_download_url: "https://example.com/v.deb".into(),
                size: 20,
            },
        ];
        assert_eq!(
            pick_asset(&assets, InstallKind::Deb, "2.0.9")
                .map(|item| item.name.as_str()),
            Some("flarevpn_2.0.9_amd64.deb")
        );
    }
}
