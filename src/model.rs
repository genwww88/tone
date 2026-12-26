// Данные и настройки «Тона»: тон обоев, быстрые места, форматирование.

use chrono::{Datelike, Local, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/* ---------- Настройки ---------- */

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Следовать цвету обоев.
    pub sync: bool,
    /// id ручного тона, когда синхронизация выключена.
    pub manual: String,
    pub show_hidden: bool,
    pub sort_key: SortKey,
    pub sort_asc: bool,
    /// Горячие клавиши приложения.
    pub shortcuts_enabled: bool,
    /// Левая панель Places.
    pub places_enabled: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            sync: true,
            manual: "sand".to_string(),
            show_hidden: false,
            // Как на референсе: папки и файлы по дате изменения, старые сверху.
            sort_key: SortKey::Modified,
            sort_asc: true,
            shortcuts_enabled: true,
            places_enabled: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SortKey {
    Name,
    Type,
    Size,
    Modified,
}

/// Тон, извлечённый из картинки или заданный готовой палитрой.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tone {
    pub base_hue: f32,
    pub base_sat: f32,
    pub accent_hue: f32,
    pub accent_sat: f32,
    pub is_dark: bool,
    pub mean_luma: f32,
}

impl Tone {
    pub fn from_manual(p: &ManualPalette) -> Self {
        Tone {
            base_hue: p.hue,
            base_sat: p.base_sat,
            accent_hue: p.hue,
            accent_sat: p.accent_sat,
            is_dark: true,
            mean_luma: 0.2,
        }
    }
}

pub struct ManualPalette {
    pub id: &'static str,
    pub name: &'static str,
    pub hue: f32,
    pub base_sat: f32,
    pub accent_sat: f32,
}

/// Готовые тона на случай, если обои не найдены или синхронизация выключена.
pub const MANUAL_PALETTES: &[ManualPalette] = &[
    ManualPalette { id: "sand", name: "Sand", hue: 30.0, base_sat: 0.34, accent_sat: 0.46 },
    ManualPalette { id: "olive", name: "Olive", hue: 92.0, base_sat: 0.24, accent_sat: 0.34 },
    ManualPalette { id: "sea", name: "Sea", hue: 202.0, base_sat: 0.30, accent_sat: 0.46 },
    ManualPalette { id: "indigo", name: "Indigo", hue: 244.0, base_sat: 0.32, accent_sat: 0.48 },
    ManualPalette { id: "rose", name: "Rose", hue: 344.0, base_sat: 0.28, accent_sat: 0.44 },
    ManualPalette { id: "graphite", name: "Graphite", hue: 220.0, base_sat: 0.07, accent_sat: 0.10 },
];

pub fn manual_by_id(id: &str) -> &'static ManualPalette {
    MANUAL_PALETTES.iter().find(|p| p.id == id).unwrap_or(&MANUAL_PALETTES[0])
}

/* ---------- Файлы ---------- */

pub fn ext_of(name: &str) -> String {
    let n = name.to_lowercase();
    match n.rfind('.') {
        Some(i) if i > 0 && i + 1 < n.len() => n[i + 1..].to_string(),
        _ => String::new(),
    }
}

#[derive(Clone, Debug)]
pub struct FileItem {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    #[allow(dead_code)]
    pub is_symlink: bool,
    pub size: u64,
    pub mtime: f64,
    pub ext: String,
}

impl FileItem {
    pub fn mtime_key(&self) -> u64 {
        self.mtime.to_bits()
    }
}

/* ---------- Места ---------- */

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PlaceKind {
    Home,
    Desktop,
    Documents,
    Downloads,
    Pictures,
    Music,
    Videos,
    Root,
}

#[derive(Clone, Debug)]
pub struct Place {
    pub label: String,
    pub path: PathBuf,
    pub kind: PlaceKind,
}

fn xdg_dir(home: &Path, key: &str, fallback: &str) -> PathBuf {
    let cfg = std::env::var("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|_| home.join(".config"));
    let text = std::fs::read_to_string(cfg.join("user-dirs.dirs")).unwrap_or_default();
    let key_eq = format!("XDG_{}_DIR=", key);
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix(&key_eq) {
            let v = rest.trim().trim_matches('"').trim_matches('\'');
            let raw = if let Some(sub) = v.strip_prefix("$HOME/") {
                home.join(sub)
            } else if v == "$HOME" {
                home.to_path_buf()
            } else if let Some(sub) = v.strip_prefix("~/") {
                home.join(sub)
            } else {
                PathBuf::from(v)
            };
            if raw.is_absolute() {
                return raw;
            }
        }
    }
    home.join(fallback)
}

/// Быстрые места. Подписи английские, как в референсе; пути — из XDG.
pub fn places() -> Vec<Place> {
    let Some(home) = dirs::home_dir() else {
        return vec![Place { label: "Root".into(), path: PathBuf::from("/"), kind: PlaceKind::Root }];
    };
    let mut out = vec![Place { label: "Home".into(), path: home.clone(), kind: PlaceKind::Home }];
    let dirs: [(PlaceKind, &str, &str, &str); 6] = [
        (PlaceKind::Desktop, "DESKTOP", "Desktop", "Desktop"),
        (PlaceKind::Documents, "DOCUMENTS", "Documents", "Documents"),
        (PlaceKind::Downloads, "DOWNLOAD", "Downloads", "Downloads"),
        (PlaceKind::Pictures, "PICTURES", "Pictures", "Pictures"),
        (PlaceKind::Music, "MUSIC", "Music", "Music"),
        (PlaceKind::Videos, "VIDEOS", "Videos", "Videos"),
    ];
    for (kind, key, fallback, label) in dirs {
        let path = xdg_dir(&home, key, fallback);
        if path.is_dir() {
            out.push(Place { label: label.to_string(), path, kind });
        }
    }
    out.push(Place { label: "Root".into(), path: PathBuf::from("/"), kind: PlaceKind::Root });
    out
}

pub fn friendly_name(path: &Path, home: &Path, places: &[Place]) -> Option<String> {
    if path == Path::new("/") {
        return Some("Root".to_string());
    }
    if path == home {
        return Some("Home".to_string());
    }
    places
        .iter()
        .find(|p| p.path == path && p.kind != PlaceKind::Root && p.kind != PlaceKind::Home)
        .map(|p| p.label.clone())
}

/* ---------- Форматирование ---------- */

pub fn count_en(n: u64, one: &str, many: &str) -> String {
    format!("{} {}", n, if n == 1 { one } else { many })
}

/// Размер как в референсе: «977 bytes», «15.3 KiB», «≥ 101.6 GiB».
pub fn format_iec_size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{} {}", bytes, if bytes == 1 { "byte" } else { "bytes" });
    }
    const UNITS: [&str; 6] = ["KiB", "MiB", "GiB", "TiB", "PiB", "EiB"];
    let mut value = bytes as f64;
    let mut unit = 0usize;
    value /= 1024.0;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    format!("{:.1} {}", value, UNITS[unit])
}

fn month_short(month: u32) -> &'static str {
    match month {
        1 => "Jan",
        2 => "Feb",
        3 => "Mar",
        4 => "Apr",
        5 => "May",
        6 => "Jun",
        7 => "Jul",
        8 => "Aug",
        9 => "Sep",
        10 => "Oct",
        11 => "Nov",
        _ => "Dec",
    }
}

/// Дата изменения для колонки Modified: «Aug 20, 16:13», «Yesterday, 12:23».
pub fn format_modified(mtime: f64) -> String {
    if mtime <= 0.0 {
        return "—".to_string();
    }
    let Some(dt) = Local.timestamp_opt(mtime as i64, 0).single() else {
        return "—".to_string();
    };
    let now = Local::now();
    let time = format!("{:02}:{:02}", dt.hour(), dt.minute());
    if dt.date_naive() == now.date_naive() {
        format!("Today, {}", time)
    } else if Some(dt.date_naive()) == now.date_naive().pred_opt() {
        format!("Yesterday, {}", time)
    } else if dt.year() == now.year() {
        format!("{} {}, {}", month_short(dt.month()), dt.day(), time)
    } else {
        format!("{} {}, {}", month_short(dt.month()), dt.day(), dt.year())
    }
}

/// Полная дата и время для Properties: «2026-12-20 00:52:39».
pub fn format_datetime(mtime: f64) -> String {
    if mtime <= 0.0 {
        return "—".to_string();
    }
    Local
        .timestamp_opt(mtime as i64, 0)
        .single()
        .map(|d| d.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_else(|| "—".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn iec_sizes_look_like_the_reference() {
        assert_eq!(format_iec_size(0), "0 bytes");
        assert_eq!(format_iec_size(1), "1 byte");
        assert_eq!(format_iec_size(168), "168 bytes");
        assert_eq!(format_iec_size(977), "977 bytes");
        assert_eq!(format_iec_size(1024), "1.0 KiB");
        assert_eq!(format_iec_size(15_669), "15.3 KiB");
        assert_eq!(format_iec_size(60 * 1024 * 1024), "60.0 MiB");
        assert_eq!(format_iec_size(203_466_116_387), "189.5 GiB");
    }

    #[test]
    fn modified_dates_match_the_reference_style() {
        let now = Local::now();
        let today = Local.with_ymd_and_hms(now.year(), now.month(), now.day(), 9, 5, 0).unwrap();
        assert_eq!(format_modified(today.timestamp() as f64), "Today, 09:05");
        let y = today - chrono::Duration::days(1);
        assert_eq!(format_modified(y.timestamp() as f64), "Yesterday, 09:05");
    }

    #[test]
    fn datetime_is_full() {
        let dt = Local.with_ymd_and_hms(2026, 12, 20, 0, 52, 39).unwrap();
        assert_eq!(format_datetime(dt.timestamp() as f64), "2026-12-20 00:52:39");
        assert_eq!(format_datetime(0.0), "—");
    }

    #[test]
    fn settings_defaults() {
        let p = Prefs::default();
        assert!(p.shortcuts_enabled);
        assert!(p.places_enabled);
    }

    #[test]
    fn old_prefs_without_settings_still_load_with_defaults() {
        let old = r#"{"sync":false,"manual":"sea","show_hidden":true,"sort_key":"name","sort_asc":true}"#;
        let p: Prefs = serde_json::from_str(old).unwrap();
        assert!(!p.sync);
        assert_eq!(p.manual, "sea");
        assert!(p.show_hidden);
        assert!(p.shortcuts_enabled);
        assert!(p.places_enabled);
    }

    #[test]
    fn extensions() {
        assert_eq!(ext_of("photo.JPG"), "jpg");
        assert_eq!(ext_of(".bashrc"), "");
        assert_eq!(ext_of("archive.tar.xz"), "xz");
        assert_eq!(ext_of("README"), "");
    }
}
