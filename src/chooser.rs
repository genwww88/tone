// Общий протокол между D-Bus-бэкендом xdg-desktop-portal и встроенным
// окном выбора файла, а также фильтры portal FileChooser.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickerMode {
    OpenFile,
    OpenFiles,
    OpenFolder,
    SaveFile,
    SaveFiles,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FilterRule {
    /// 0 — glob-шаблон имени, 1 — MIME-тип (возможен `type/*`).
    pub kind: u32,
    pub pattern: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickerFilter {
    pub label: String,
    pub rules: Vec<FilterRule>,
}

impl PickerFilter {
    pub fn all() -> Self {
        PickerFilter { label: "All Files".to_string(), rules: Vec::new() }
    }

    pub fn images() -> Self {
        let exts = ["png", "jpg", "jpeg", "jfif", "webp", "ico", "bmp", "gif"];
        PickerFilter {
            label: "Images".to_string(),
            rules: exts.iter().map(|e| FilterRule { kind: 0, pattern: format!("*.{}", e) }).collect(),
        }
    }

    pub fn matches(&self, name: &str) -> bool {
        if self.rules.is_empty() {
            return true;
        }
        self.rules.iter().any(|r| match r.kind {
            0 => glob_match(&r.pattern, name),
            1 => mime_match(&r.pattern, name),
            _ => false,
        })
    }
}

/// Простой glob для имён файлов: `*`, `?`, `[abc]`, `[a-z]`, `[!abc]`.
/// Регистр не учитывается — так привычнее в файловых диалогах (GTK/Qt).
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().flat_map(|c| c.to_lowercase()).collect();
    let t: Vec<char> = text.chars().flat_map(|c| c.to_lowercase()).collect();
    glob_rec(&p, &t)
}

fn glob_rec(p: &[char], t: &[char]) -> bool {
    if p.is_empty() {
        return t.is_empty();
    }
    match p[0] {
        '*' => {
            let mut i = 1;
            while i < p.len() && p[i] == '*' {
                i += 1;
            }
            if i == p.len() {
                return true;
            }
            for k in 0..=t.len() {
                if glob_rec(&p[i..], &t[k..]) {
                    return true;
                }
            }
            false
        }
        '?' => !t.is_empty() && glob_rec(&p[1..], &t[1..]),
        '[' => {
            let Some(close) = p[1..].iter().position(|c| *c == ']').map(|x| x + 1) else {
                return !t.is_empty() && t[0] == '[' && glob_rec(&p[1..], &t[1..]);
            };
            if t.is_empty() {
                return false;
            }
            let class = &p[1..close];
            let (negate, class) = match class.first() {
                Some('!') | Some('^') => (true, &class[1..]),
                _ => (false, class),
            };
            let ch = t[0];
            let mut hit = false;
            let mut i = 0;
            while i < class.len() {
                if i + 2 < class.len() && class[i + 1] == '-' {
                    if class[i] <= ch && ch <= class[i + 2] {
                        hit = true;
                    }
                    i += 3;
                } else {
                    if class[i] == ch {
                        hit = true;
                    }
                    i += 1;
                }
            }
            if hit != negate {
                glob_rec(&p[close + 1..], &t[1..])
            } else {
                false
            }
        }
        c => !t.is_empty() && t[0] == c && glob_rec(&p[1..], &t[1..]),
    }
}

fn mime_match(pattern: &str, name: &str) -> bool {
    let Some(mime) = crate::mime::db().guess_by_name(name, false) else {
        return false;
    };
    let p = pattern.to_lowercase();
    let m = mime.to_lowercase();
    if p == "*" || p == "*/*" {
        return true;
    }
    let (Some((pt, ps)), Some((mt, ms))) = (p.split_once('/'), m.split_once('/')) else {
        return false;
    };
    (pt == "*" || pt == mt) && (ps == "*" || ps == ms)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PickerChoice {
    pub id: String,
    pub label: String,
    pub options: Vec<(String, String)>,
    pub initial: String,
}

impl PickerChoice {
    /// Значение по умолчанию, если пользователь ничего не менял.
    pub fn default_value(&self) -> String {
        if self.options.is_empty() {
            if self.initial == "true" {
                "true".to_string()
            } else {
                "false".to_string()
            }
        } else if self.options.iter().any(|(id, _)| id == &self.initial) {
            self.initial.clone()
        } else {
            self.options[0].0.clone()
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PickerRequest {
    pub mode: PickerMode,
    pub title: String,
    pub accept_label: String,
    pub start_dir: Option<PathBuf>,
    /// Начальное имя файла (SaveFile) или выбранный файл.
    pub name: String,
    pub filters: Vec<PickerFilter>,
    pub filter_index: usize,
    /// Имена файлов для SaveFiles.
    pub files: Vec<String>,
    pub choices: Vec<PickerChoice>,
}

impl PickerRequest {
    pub fn open_file() -> Self {
        PickerRequest {
            mode: PickerMode::OpenFile,
            title: "Open File".to_string(),
            accept_label: "Open".to_string(),
            start_dir: None,
            name: String::new(),
            filters: vec![PickerFilter::all()],
            filter_index: 0,
            files: Vec::new(),
            choices: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PickerResult {
    pub paths: Vec<PathBuf>,
    pub filter_index: usize,
    pub choices: Vec<(String, String)>,
}

/// file:// URI с процентным кодированием (как требует portal FileChooser).
pub fn file_uri(path: &Path) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn globs_match_like_portal_filters() {
        assert!(glob_match("*.png", "photo.PNG"));
        assert!(glob_match("*.[iI][cC][oO]", "app.ICO"));
        assert!(glob_match("report-??.pdf", "report-01.pdf"));
        assert!(glob_match("*.txt", "notes.txt"));
        assert!(!glob_match("*.txt", "notes.md"));
        assert!(glob_match("[a-c]*.log", "browser.log"));
        assert!(!glob_match("[!a-c]*.log", "browser.log"));
    }

    #[test]
    fn mime_filter_matches_types() {
        let f = PickerFilter { label: "Images".into(), rules: vec![FilterRule { kind: 1, pattern: "image/*".into() }] };
        assert!(f.matches("photo.jpg"));
        assert!(!f.matches("notes.txt"));
        let all = PickerFilter::all();
        assert!(all.matches("anything.bin"));
    }
}
