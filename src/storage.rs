use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Atomic replacement through a sibling temp file, so a crash never leaves a
/// truncated JSON file behind.
pub fn write_atomic(path: &Path, contents: &str) -> std::io::Result<()> {
    write_replaced(path, contents, false)
}

/// Same as [`write_atomic`], with an fsync before the rename for data that must
/// survive a power loss.
pub fn write_atomic_durable(path: &Path, contents: &str) -> std::io::Result<()> {
    write_replaced(path, contents, true)
}

fn write_replaced(path: &Path, contents: &str, durable: bool) -> std::io::Result<()> {
    let Some(parent) = path.parent() else {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "storage path has no parent",
        ));
    };
    fs::create_dir_all(parent)?;

    let temp = temp_path(path);
    let mut file = fs::File::create(&temp)?;
    file.write_all(contents.as_bytes())?;
    if durable {
        file.sync_all()?;
    }
    fs::rename(&temp, path)
}

/// Side copy of an unreadable file so the next save cannot overwrite the
/// user's data.
pub fn backup_corrupt(path: &Path) {
    let _ = fs::rename(path, sibling(path, "corrupt"));
}

/// Per-write temp name, so concurrent writers cannot interleave in one file.
fn temp_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        TEMP_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    path.with_file_name(name)
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".");
    name.push(suffix);
    path.with_file_name(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_path(name: &str) -> PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!(
            "flarevpn-storage-{name}-{}.json",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);
        path
    }

    #[test]
    fn replacement_leaves_no_temp_file() {
        let path = temp_path("atomic");

        write_atomic(&path, "first").unwrap();
        write_atomic(&path, "second").unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "second");
        let prefix = format!("{}.", path.file_name().unwrap().to_string_lossy());
        let leftovers = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .filter_map(Result::ok)
            .any(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                name.starts_with(&prefix) && name.ends_with(".tmp")
            });
        assert!(!leftovers);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn unreadable_files_are_moved_aside() {
        let path = temp_path("corrupt");
        fs::write(&path, "{broken").unwrap();

        backup_corrupt(&path);

        assert!(!path.exists());
        assert_eq!(
            fs::read_to_string(sibling(&path, "corrupt")).unwrap(),
            "{broken"
        );
        let _ = fs::remove_file(sibling(&path, "corrupt"));
    }
}
