// MIME-типы и человекочитаемые названия типов (как в колонке Type и Properties).
// Использует системную базу shared-mime-info и xdg-mime, с запасным встроенным набором.

use crate::model::ext_of;
use eframe::egui::Context;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Mutex, OnceLock};
use std::thread;

pub struct MimeDb {
    globs: HashMap<String, (u32, String)>,
    comments: HashMap<String, String>,
}

const BUILTIN: &[(&str, &str)] = &[
    ("json", "application/json"),
    ("txt", "text/plain"),
    ("md", "text/markdown"),
    ("rs", "text/x-rust"),
    ("py", "text/x-python"),
    ("sh", "application/x-shellscript"),
    ("toml", "application/toml"),
    ("yaml", "application/yaml"),
    ("yml", "application/yaml"),
    ("xml", "application/xml"),
    ("html", "text/html"),
    ("css", "text/css"),
    ("js", "text/javascript"),
    ("pdf", "application/pdf"),
    ("zip", "application/zip"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
    ("gif", "image/gif"),
    ("svg", "image/svg+xml"),
    ("mp3", "audio/mpeg"),
    ("mp4", "video/mp4"),
    ("mkv", "video/x-matroska"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("mo", "application/x-gettext-translation"),
    ("stl", "model/stl"),
    ("step", "model/step"),
];

fn unescape_xml(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn parse_comments(text: &str, out: &mut HashMap<String, String>) {
    let mut current: Option<String> = None;
    let mut have = false;
    for raw in text.lines() {
        let line = raw.trim();
        if let Some(rest) = line.strip_prefix("<mime-type type=\"") {
            if let Some(end) = rest.find('"') {
                current = Some(rest[..end].to_string());
                have = false;
            }
            continue;
        }
        if line.starts_with("</mime-type>") {
            current = None;
            have = false;
            continue;
        }
        if let Some(mime) = &current {
            if !have && line.starts_with("<comment>") && line.ends_with("</comment>") && line.len() >= 19 {
                let inner = &line[9..line.len() - 10];
                out.entry(mime.clone()).or_insert_with(|| unescape_xml(inner));
                have = true;
            }
        }
    }
}

impl MimeDb {
    fn load() -> Self {
        let mut globs: HashMap<String, (u32, String)> = HashMap::new();
        if let Ok(text) = fs::read_to_string("/usr/share/mime/globs2") {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let mut parts = line.splitn(3, ':');
                let (Some(w), Some(mime), Some(rest)) = (parts.next(), parts.next(), parts.next()) else {
                    continue;
                };
                let Ok(weight) = w.parse::<u32>() else { continue };
                let pattern = rest.split(':').next().unwrap_or("");
                let Some(ext) = pattern.strip_prefix("*.") else { continue };
                if ext.is_empty() || ext.contains('*') || ext.contains('?') || ext.contains('[') {
                    continue;
                }
                let ext = ext.to_lowercase();
                match globs.get(&ext) {
                    Some((old, _)) if *old >= weight => {}
                    _ => {
                        globs.insert(ext, (weight, mime.to_string()));
                    }
                }
            }
        }
        for (ext, mime) in BUILTIN {
            globs.entry((*ext).to_string()).or_insert((50, (*mime).to_string()));
        }

        let mut comments: HashMap<String, String> = HashMap::new();
        if let Ok(rd) = fs::read_dir("/usr/share/mime/packages") {
            let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e == "xml").unwrap_or(false)).collect();
            files.sort();
            for p in files {
                if let Ok(text) = fs::read_to_string(&p) {
                    parse_comments(&text, &mut comments);
                }
            }
        }
        // Так .mo называет тип референсный файловый менеджер.
        comments.insert("application/x-gettext-translation".to_string(), "Message catalog".to_string());
        MimeDb { globs, comments }
    }

    pub fn mime_by_ext(&self, ext: &str) -> Option<String> {
        let e = ext.to_lowercase();
        self.globs.get(&e).map(|(_, m)| m.clone())
    }

    /// MIME по имени файла (без обращения к диску). Для папок — inode/directory.
    pub fn guess_by_name(&self, name: &str, is_dir: bool) -> Option<String> {
        if is_dir {
            return Some("inode/directory".to_string());
        }
        let ext = ext_of(name);
        if ext.is_empty() {
            None
        } else {
            self.mime_by_ext(&ext)
        }
    }

    pub fn describe(&self, mime: &str) -> String {
        if mime == "inode/directory" {
            "Folder".to_string()
        } else if let Some(c) = self.comments.get(mime) {
            c.clone()
        } else if mime.starts_with("image/") {
            "Image".to_string()
        } else if mime.starts_with("audio/") {
            "Audio".to_string()
        } else if mime.starts_with("video/") {
            "Video".to_string()
        } else if mime.starts_with("text/") {
            "Text document".to_string()
        } else {
            "File".to_string()
        }
    }

    pub fn type_label_by_name(&self, name: &str, is_dir: bool) -> String {
        if is_dir {
            return "Folder".to_string();
        }
        match self.guess_by_name(name, false) {
            Some(m) => self.describe(&m),
            None => "File".to_string(),
        }
    }
}

pub fn db() -> &'static MimeDb {
    static DB: OnceLock<MimeDb> = OnceLock::new();
    DB.get_or_init(MimeDb::load)
}

fn xdg_query(path: &Path) -> Option<String> {
    if let Ok(out) = Command::new("xdg-mime")
        .args(["query", "filetype"])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() && s.contains('/') && !s.contains(char::is_whitespace) {
                return Some(s);
            }
        }
    }
    if let Ok(out) = Command::new("file").args(["-b", "--mime-type"]).arg(path).stdin(Stdio::null()).stderr(Stdio::null()).output() {
        if out.status.success() {
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !s.is_empty() && s.contains('/') && !s.contains(char::is_whitespace) {
                return Some(s);
            }
        }
    }
    None
}

/// Точный MIME для диалога Properties (с обращением к xdg-mime при необходимости).
pub fn mime_for_path(path: &Path, is_dir: bool, name: &str) -> String {
    if let Some(m) = db().guess_by_name(name, is_dir) {
        return m;
    }
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, String>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(m) = map.get(path) {
            return m.clone();
        }
    }
    let mime = xdg_query(path).unwrap_or_else(|| "application/octet-stream".to_string());
    if let Ok(mut map) = cache.lock() {
        if map.len() > 2000 {
            map.clear();
        }
        map.insert(path.to_path_buf(), mime.clone());
    }
    mime
}

#[derive(Debug)]
pub struct MimeMsg {
    pub path: PathBuf,
    pub mime: String,
}

/// Фоновый определитель MIME для файлов без расширения (например, `scryox`).
pub fn spawn_mime_worker(ctx: Context) -> (Sender<PathBuf>, Receiver<MimeMsg>) {
    let (req_tx, req_rx) = mpsc::channel::<PathBuf>();
    let (res_tx, res_rx) = mpsc::channel::<MimeMsg>();
    thread::spawn(move || {
        while let Ok(path) = req_rx.recv() {
            let mime = xdg_query(&path).unwrap_or_else(|| "application/octet-stream".to_string());
            if res_tx.send(MimeMsg { path, mime }).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (req_tx, res_rx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions_are_parsed_from_xml() {
        let xml = r#"
  <mime-type type="application/json">
    <comment>JSON document</comment>
    <comment xml:lang="ru">Документ JSON</comment>
  </mime-type>
  <mime-type type="application/x-test">
    <comment>Test &amp; thing</comment>
  </mime-type>
"#;
        let mut map = HashMap::new();
        parse_comments(xml, &mut map);
        assert_eq!(map.get("application/json").map(String::as_str), Some("JSON document"));
        assert_eq!(map.get("application/x-test").map(String::as_str), Some("Test & thing"));
    }

    #[test]
    fn common_types_get_human_labels() {
        let d = db();
        assert_eq!(d.describe("inode/directory"), "Folder");
        assert_eq!(d.type_label_by_name("photo.JPG", false), d.describe("image/jpeg"));
        assert_eq!(d.type_label_by_name("main.rs", false), "Rust source code");
        assert_eq!(d.describe("application/x-gettext-translation"), "Message catalog");
        assert_eq!(d.type_label_by_name("folder", true), "Folder");
    }
}
