// D-Bus-бэкенд xdg-desktop-portal для FileChooser.
// Запускается как `ton --portal-service` через D-Bus-активацию и для каждого
// запроса открывает встроенное окно выбора файла отдельным процессом `ton --pick-file`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use zbus::blocking::connection;
use zbus::interface;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

struct FileChooser;

fn file_uri(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut out = String::from("file://");
    for b in raw.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(*b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn pick_file() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let out = Command::new(exe)
        .arg("--pick-file")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(PathBuf::from(s))
    }
}

fn empty_results() -> HashMap<String, OwnedValue> {
    HashMap::new()
}

#[interface(name = "org.freedesktop.impl.portal.FileChooser")]
impl FileChooser {
    #[zbus(property, name = "version")]
    fn version(&self) -> u32 {
        3
    }

    #[allow(clippy::too_many_arguments)]
    fn open_file(
        &self,
        _handle: OwnedObjectPath,
        _app_id: String,
        _parent_window: String,
        _title: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        match pick_file() {
            Some(path) => {
                let uri = file_uri(&path);
                let mut results: HashMap<String, OwnedValue> = HashMap::new();
                if let Ok(val) = OwnedValue::try_from(Value::from(vec![uri])) {
                    results.insert("uris".to_string(), val);
                }
                (0, results)
            }
            None => (1, empty_results()),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn save_file(
        &self,
        _handle: OwnedObjectPath,
        _app_id: String,
        _parent_window: String,
        _title: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        (2, empty_results())
    }

    #[allow(clippy::too_many_arguments)]
    fn open_folder(
        &self,
        _handle: OwnedObjectPath,
        _app_id: String,
        _parent_window: String,
        _title: String,
        _options: HashMap<String, OwnedValue>,
    ) -> (u32, HashMap<String, OwnedValue>) {
        (2, empty_results())
    }
}

pub fn run_service() -> Result<(), Box<dyn std::error::Error>> {
    let _conn = connection::Builder::session()?
        .name("org.freedesktop.impl.portal.desktop.ton")?
        .serve_at("/org/freedesktop/portal/desktop", FileChooser)?
        .build()?;
    loop {
        std::thread::park();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_uris_are_percent_encoded() {
        assert_eq!(file_uri(Path::new("/home/u/photo one.jpg")), "file:///home/u/photo%20one.jpg");
        assert_eq!(file_uri(Path::new("/tmp/файл.txt")), "file:///tmp/%D1%84%D0%B0%D0%B9%D0%BB.txt");
    }
}
