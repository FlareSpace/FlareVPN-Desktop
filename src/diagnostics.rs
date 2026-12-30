use std::backtrace::Backtrace;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX_LOG_BYTES: u64 = 2 * 1024 * 1024;
static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn log_dir() -> Option<PathBuf> {
    Some(crate::settings::data_dir()?.join("logs"))
}

pub fn install_panic_hook() {
    let previous = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        log_panic(info);
        previous(info);
    }));
}

pub fn format_panic_payload(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_owned()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "unknown panic payload".to_owned()
    }
}

pub fn log_info(scope: &str, message: &str) {
    write_line("app.log", "INFO", scope, message);
}

pub fn log_warn(scope: &str, message: &str) {
    write_line("app.log", "WARN", scope, message);
}

pub fn log_error(scope: &str, message: &str) {
    write_line("app.log", "ERROR", scope, message);
}

pub fn log_journal(message: &str) {
    let (level, body) = if let Some(rest) = message.strip_prefix("FATAL:") {
        ("FATAL", rest.trim())
    } else if let Some(rest) = message.strip_prefix("ERROR:") {
        ("ERROR", rest.trim())
    } else if let Some(rest) = message.strip_prefix("WARN:") {
        ("WARN", rest.trim())
    } else {
        ("INFO", message)
    };
    write_line("app.log", level, "app", body);
}

fn log_panic(info: &PanicHookInfo<'_>) {
    let thread = std::thread::current();
    let thread_name = thread.name().unwrap_or("unnamed");
    let location = info
        .location()
        .map(|loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()))
        .unwrap_or_else(|| "unknown location".to_owned());
    let message = format_panic_payload(info.payload());
    let backtrace = Backtrace::force_capture();
    let entry = format!(
        "[{}] PANIC thread={thread_name} version={} os={} arch={} location={location}\nmessage: {message}\nbacktrace:\n{backtrace}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f"),
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    append_raw("crash.log", &entry);
    write_line(
        "app.log",
        "FATAL",
        thread_name,
        &format!("panic at {location}: {message}"),
    );
}

fn write_line(file_name: &str, level: &str, scope: &str, message: &str) {
    let single_line = message.replace(['\r', '\n'], " ");
    let line = format!(
        "[{}] {level:<5} [{scope}] {single_line}\n",
        chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f")
    );
    append_raw(file_name, &line);
}

fn append_raw(file_name: &str, contents: &str) {
    let Some(dir) = log_dir() else {
        return;
    };
    let _guard = LOG_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let path = dir.join(file_name);
    rotate_if_needed(&path);
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(contents.as_bytes());
    }
}

fn rotate_if_needed(path: &Path) {
    let Ok(metadata) = fs::metadata(path) else {
        return;
    };
    if metadata.len() < MAX_LOG_BYTES {
        return;
    }
    let backup = path.with_file_name(format!(
        "{}.prev",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("app.log")
    ));
    let _ = fs::remove_file(&backup);
    let _ = fs::rename(path, backup);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_panic_payload_variants() {
        let static_str: &(dyn std::any::Any + Send) = &"boom";
        assert_eq!(format_panic_payload(static_str), "boom");

        let owned = String::from("owned boom");
        assert_eq!(format_panic_payload(&owned), "owned boom");

        let other = 42usize;
        assert_eq!(format_panic_payload(&other), "unknown panic payload");
    }

    #[test]
    fn rotates_log_when_size_limit_is_reached() {
        let dir = std::env::temp_dir().join(format!("flare-log-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("app.log");
        fs::write(&path, vec![b'x'; MAX_LOG_BYTES as usize]).unwrap();

        rotate_if_needed(&path);

        assert!(!path.exists());
        assert!(dir.join("app.log.prev").is_file());
        let _ = fs::remove_dir_all(&dir);
    }
}
