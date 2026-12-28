// Встроенное окно выбора файла в духе файлового диалога Dolphin:
// Places и Devices слева, навигация и хлебные крошки, таблица Name / Size / Date,
// поле Name, фильтр File type и кнопки Open / Cancel.

use super::paint::*;
use crate::chooser::*;
use crate::fs_ops;
use crate::icons::{icon_for_place, paint_icon, Icon};
use crate::model::*;
use crate::theme::{with_alpha, Theme};
use eframe::egui::{self, pos2, vec2, Align, Align2, Color32, CursorIcon, Id, Key, Rect, Sense, Stroke, Ui};
use std::collections::HashSet;
use std::ffi::CString;
use std::path::{Component, Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq)]
enum PickSort {
    Name,
    Size,
    Date,
}

#[derive(Clone)]
struct PickerEntry {
    name: String,
    path: PathBuf,
    is_dir: bool,
    size: u64,
    mtime: f64,
}

#[derive(Clone, Debug)]
pub enum PickerPurpose {
    IconFor(PathBuf),
    /// Автономное окно выбора файла (для xdg-desktop-portal и `ton --pick-file`).
    Portal,
}

pub enum PickerOutcome {
    Cancel,
    Picked(PickerResult),
}

pub struct PickerDialog {
    title: String,
    purpose: PickerPurpose,
    mode: PickerMode,
    accept_label: String,
    dir: PathBuf,
    entries: Vec<PickerEntry>,
    selected: Option<PathBuf>,
    /// Несколько выбранных файлов в режиме OpenFiles.
    multi_selected: Vec<PathBuf>,
    name_value: String,
    filters: Vec<PickerFilter>,
    filter_idx: usize,
    filter_open: bool,
    error: String,
    history: Vec<PathBuf>,
    hist_pos: usize,
    sort: PickSort,
    sort_asc: bool,
    scroll_to_selected: bool,
    list_error: Option<String>,
    devices: Vec<(String, PathBuf)>,
    /// Имена файлов для SaveFiles (показываются в строке Files).
    files: Vec<String>,
    choices: Vec<PickerChoice>,
    choice_values: Vec<String>,
    /// Файл, для которого уже запрошено подтверждение перезаписи (SaveFile).
    overwrite_pending: Option<PathBuf>,
    /// На первом кадре SaveFile выделяем имя файла, чтобы сразу можно было печатать.
    focus_name: bool,
}

/// Разобрать `--pick-request <json>` (используется бэкендом портала).
pub fn startup_request() -> Option<PickerRequest> {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--pick-request") {
        if let Some(raw) = args.get(pos + 1) {
            return serde_json::from_str::<PickerRequest>(raw).ok();
        }
    }
    None
}

fn default_accept(mode: PickerMode) -> &'static str {
    match mode {
        PickerMode::OpenFile | PickerMode::OpenFiles => "Open",
        PickerMode::SaveFile | PickerMode::SaveFiles => "Save",
        PickerMode::OpenFolder => "Select",
    }
}

fn strip_mnemonic(label: &str) -> String {
    // В portal accept_label подчёркивание обозначает мнемонику.
    label.replace('_', "").trim().to_string()
}

impl PickerDialog {
    pub fn for_icon(start_dir: PathBuf, target: PathBuf) -> Self {
        let req = PickerRequest {
            mode: PickerMode::OpenFile,
            title: "Choose an Icon".to_string(),
            accept_label: "Open".to_string(),
            start_dir: Some(start_dir),
            name: String::new(),
            filters: vec![PickerFilter::images(), PickerFilter::all()],
            filter_index: 0,
            files: Vec::new(),
            choices: Vec::new(),
        };
        Self::build("Choose an Icon", PickerPurpose::IconFor(target), req)
    }

    /// Обычное окно открытия файла для `ton --pick-file`.
    pub fn for_portal(start_dir: PathBuf) -> Self {
        let mut req = PickerRequest::open_file();
        req.start_dir = Some(start_dir);
        Self::for_request(req)
    }

    /// Окно выбора файла по запросу xdg-desktop-portal.
    pub fn for_request(req: PickerRequest) -> Self {
        let title = if req.title.trim().is_empty() {
            match req.mode {
                PickerMode::SaveFile => "Save File".to_string(),
                PickerMode::OpenFolder | PickerMode::SaveFiles => "Select Folder".to_string(),
                _ => "Open File".to_string(),
            }
        } else {
            req.title.clone()
        };
        Self::build(&title, PickerPurpose::Portal, req)
    }

    fn build(title: &str, purpose: PickerPurpose, req: PickerRequest) -> Self {
        let start = req
            .start_dir
            .clone()
            .filter(|p| p.is_dir())
            .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")));
        let canon = std::fs::canonicalize(&start).unwrap_or(start);
        let start_dir = if canon.is_dir() { canon } else { dirs::home_dir().unwrap_or_else(|| PathBuf::from("/")) };
        let filters = if req.filters.is_empty() {
            vec![PickerFilter::all()]
        } else {
            req.filters.clone()
        };
        let filter_idx = req.filter_index.min(filters.len().saturating_sub(1));
        let accept_label = if req.accept_label.trim().is_empty() {
            default_accept(req.mode).to_string()
        } else {
            strip_mnemonic(&req.accept_label)
        };
        let mut selected = None;
        let name_value = if matches!(req.mode, PickerMode::OpenFolder | PickerMode::SaveFiles) {
            String::new()
        } else {
            req.name.clone()
        };
        if matches!(req.mode, PickerMode::SaveFile | PickerMode::OpenFile) && !name_value.is_empty() {
            let p = start_dir.join(&name_value);
            if p.is_file() {
                selected = Some(p);
            }
        }
        let choice_values: Vec<String> = req.choices.iter().map(|c| c.default_value()).collect();
        let mut p = PickerDialog {
            title: title.to_string(),
            purpose,
            mode: req.mode,
            accept_label,
            dir: start_dir.clone(),
            entries: Vec::new(),
            selected,
            multi_selected: Vec::new(),
            name_value,
            filters,
            filter_idx,
            filter_open: false,
            error: String::new(),
            history: vec![start_dir],
            hist_pos: 0,
            sort: PickSort::Name,
            sort_asc: true,
            scroll_to_selected: false,
            list_error: None,
            devices: storage_devices(),
            files: req.files,
            choices: req.choices,
            choice_values,
            overwrite_pending: None,
            focus_name: matches!(req.mode, PickerMode::SaveFile),
        };
        p.reload();
        p
    }

    pub fn purpose(&self) -> &PickerPurpose {
        &self.purpose
    }

    pub fn window_title(&self) -> &str {
        &self.title
    }

    #[cfg(test)]
    pub fn icon_target(&self) -> Option<&Path> {
        match &self.purpose {
            PickerPurpose::IconFor(target) => Some(target),
            PickerPurpose::Portal => None,
        }
    }

    fn folder_only(&self) -> bool {
        matches!(self.mode, PickerMode::OpenFolder | PickerMode::SaveFiles)
    }

    fn reload(&mut self) {
        let filter = self.filters[self.filter_idx].clone();
        let show_files = !self.folder_only();
        match fs_ops::list_dir(&self.dir, false) {
            Ok(list) => {
                let mut entries: Vec<PickerEntry> = list
                    .items
                    .into_iter()
                    .filter(|it| it.is_dir || (show_files && filter.matches(&it.name)))
                    .map(|it| PickerEntry { name: it.name, path: it.path, is_dir: it.is_dir, size: it.size, mtime: it.mtime })
                    .collect();
                self.sort_entries(&mut entries);
                self.entries = entries;
                self.list_error = None;
            }
            Err(e) => {
                self.entries.clear();
                self.list_error = Some(e);
            }
        }
        if let Some(sel) = &self.selected {
            if !self.entries.iter().any(|e| &e.path == sel) {
                self.selected = None;
                if !matches!(self.mode, PickerMode::SaveFile) {
                    self.name_value.clear();
                }
            }
        }
        let entries_paths: HashSet<PathBuf> = self.entries.iter().map(|e| e.path.clone()).collect();
        self.multi_selected.retain(|p| entries_paths.contains(p));
    }

    fn sort_entries(&self, entries: &mut [PickerEntry]) {
        let asc = self.sort_asc;
        entries.sort_by(|a, b| {
            let dir_ord = b.is_dir.cmp(&a.is_dir);
            if dir_ord != std::cmp::Ordering::Equal {
                return dir_ord;
            }
            let ord = match self.sort {
                PickSort::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                PickSort::Size => a.size.cmp(&b.size),
                PickSort::Date => a.mtime.partial_cmp(&b.mtime).unwrap_or(std::cmp::Ordering::Equal),
            };
            let ord = if asc { ord } else { ord.reverse() };
            if ord != std::cmp::Ordering::Equal {
                ord
            } else {
                a.name.to_lowercase().cmp(&b.name.to_lowercase())
            }
        });
    }

    fn navigate(&mut self, path: PathBuf, push: bool) {
        let canon = std::fs::canonicalize(&path).unwrap_or(path);
        if !canon.is_dir() {
            self.error = "Folder is not available".to_string();
            return;
        }
        if push {
            if self.history.get(self.hist_pos) == Some(&canon) {
                self.reload();
                return;
            }
            self.history.truncate(self.hist_pos + 1);
            self.history.push(canon.clone());
            self.hist_pos = self.history.len() - 1;
        }
        self.dir = canon;
        self.selected = None;
        self.multi_selected.clear();
        if !matches!(self.mode, PickerMode::SaveFile) {
            self.name_value.clear();
        }
        self.error.clear();
        self.filter_open = false;
        self.scroll_to_selected = false;
        self.overwrite_pending = None;
        self.reload();
    }

    fn go_history(&mut self, delta: isize) {
        let pos = self.hist_pos as isize + delta;
        if pos < 0 || pos as usize >= self.history.len() {
            return;
        }
        self.hist_pos = pos as usize;
        self.dir = self.history[self.hist_pos].clone();
        self.selected = None;
        self.multi_selected.clear();
        if !matches!(self.mode, PickerMode::SaveFile) {
            self.name_value.clear();
        }
        self.error.clear();
        self.filter_open = false;
        self.overwrite_pending = None;
        self.reload();
    }

    fn go_up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            let p = parent.to_path_buf();
            self.navigate(p, true);
        }
    }

    fn select_entry(&mut self, idx: usize) {
        if let Some(e) = self.entries.get(idx) {
            self.selected = Some(e.path.clone());
            if !matches!(self.mode, PickerMode::OpenFolder | PickerMode::SaveFiles) {
                self.name_value = e.name.clone();
            }
            self.multi_selected.clear();
            self.overwrite_pending = None;
            self.error.clear();
        }
    }

    fn selected_index(&self) -> Option<usize> {
        let sel = self.selected.as_ref()?;
        self.entries.iter().position(|e| &e.path == sel)
    }

    fn visible_entries(&self) -> Vec<PickerEntry> {
        self.entries.clone()
    }

    fn result(&self, paths: Vec<PathBuf>) -> PickerResult {
        PickerResult {
            paths,
            filter_index: self.filter_idx,
            choices: self
                .choices
                .iter()
                .zip(self.choice_values.iter())
                .map(|(c, v)| (c.id.clone(), v.clone()))
                .collect(),
        }
    }
}

enum Resolution {
    Dir(PathBuf),
    File(PathBuf),
}

fn resolve_target(p: &PickerDialog) -> Result<Resolution, String> {
    let raw = p.name_value.trim();
    let candidate: Option<PathBuf> = if raw.is_empty() {
        p.selected.clone()
    } else if raw == "~" || raw.starts_with("~/") || raw.contains('/') || raw.starts_with('.') {
        let expanded = if raw == "~" {
            dirs::home_dir().unwrap_or_else(|| p.dir.clone())
        } else if let Some(rest) = raw.strip_prefix("~/") {
            dirs::home_dir().unwrap_or_else(|| p.dir.clone()).join(rest)
        } else {
            PathBuf::from(raw)
        };
        let joined = if expanded.is_absolute() { expanded } else { p.dir.join(expanded) };
        std::fs::canonicalize(&joined).ok()
    } else {
        std::fs::canonicalize(p.dir.join(raw)).ok()
    };
    match candidate {
        Some(path) if path.is_dir() => Ok(Resolution::Dir(path)),
        Some(path) if path.is_file() => Ok(Resolution::File(path)),
        _ => {
            if raw.is_empty() {
                Err("Select a file or type a name".to_string())
            } else {
                Err(format!("File not found: {}", raw))
            }
        }
    }
}

/// Разрешить имя для SaveFile: конечный файл может ещё не существовать,
/// но родительская папка должна быть на месте.
fn resolve_save_target(p: &PickerDialog) -> Result<Resolution, String> {
    let raw = p.name_value.trim();
    if raw.is_empty() {
        return Err("Type a file name".to_string());
    }
    let expanded = if raw == "~" {
        dirs::home_dir().unwrap_or_else(|| p.dir.clone())
    } else if let Some(rest) = raw.strip_prefix("~/") {
        dirs::home_dir().unwrap_or_else(|| p.dir.clone()).join(rest)
    } else if raw.starts_with('/') {
        PathBuf::from(raw)
    } else {
        p.dir.join(raw)
    };
    if expanded.is_dir() {
        let canon = std::fs::canonicalize(&expanded).unwrap_or(expanded);
        return Ok(Resolution::Dir(canon));
    }
    if raw.ends_with('/') {
        return Err(format!("Folder not found: {}", raw));
    }
    let Some(file_name) = expanded.file_name().map(|s| s.to_os_string()) else {
        return Err("Type a file name".to_string());
    };
    let Some(parent) = expanded.parent() else {
        return Err("Invalid path".to_string());
    };
    if !parent.is_dir() {
        return Err(format!("Folder not found: {}", parent.display()));
    }
    let parent = std::fs::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
    let target = parent.join(file_name);
    if target.is_dir() {
        Ok(Resolution::Dir(target))
    } else {
        Ok(Resolution::File(target))
    }
}

/// Нажатие Open/Save/Select или Enter. Возвращает результат, если выбор завершён.
fn try_accept(p: &mut PickerDialog) -> Option<PickerResult> {
    match p.mode {
        PickerMode::OpenFolder => {
            let raw = p.name_value.trim();
            if !raw.is_empty() {
                match resolve_target(p) {
                    Ok(Resolution::Dir(dir)) => return Some(p.result(vec![dir])),
                    Ok(Resolution::File(_)) => {
                        p.error = "Select a folder, not a file".to_string();
                        return None;
                    }
                    Err(e) => {
                        p.error = e;
                        return None;
                    }
                }
            }
            let dir = p
                .selected
                .as_ref()
                .filter(|sel| sel.is_dir())
                .cloned()
                .unwrap_or_else(|| p.dir.clone());
            Some(p.result(vec![dir]))
        }
        PickerMode::SaveFiles => {
            let dir = p
                .selected
                .as_ref()
                .filter(|sel| sel.is_dir())
                .cloned()
                .unwrap_or_else(|| p.dir.clone());
            Some(p.result(vec![dir]))
        }
        PickerMode::SaveFile => match resolve_save_target(p) {
            Ok(Resolution::Dir(dir)) => {
                p.navigate(dir, true);
                None
            }
            Ok(Resolution::File(path)) => {
                if path.is_file() {
                    if p.overwrite_pending.as_ref() == Some(&path) {
                        Some(p.result(vec![path]))
                    } else {
                        let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        p.error = format!("{} already exists — press Replace", name);
                        p.overwrite_pending = Some(path);
                        None
                    }
                } else {
                    Some(p.result(vec![path]))
                }
            }
            Err(e) => {
                p.error = e;
                None
            }
        },
        PickerMode::OpenFiles => {
            if !p.multi_selected.is_empty() {
                let chosen: Vec<PathBuf> = p
                    .entries
                    .iter()
                    .filter(|e| !e.is_dir && p.multi_selected.contains(&e.path))
                    .map(|e| e.path.clone())
                    .collect();
                if !chosen.is_empty() {
                    return Some(p.result(chosen));
                }
            }
            match resolve_target(p) {
                Ok(Resolution::File(file)) => Some(p.result(vec![file])),
                Ok(Resolution::Dir(dir)) => {
                    p.navigate(dir, true);
                    None
                }
                Err(e) => {
                    p.error = e;
                    None
                }
            }
        }
        _ => match resolve_target(p) {
            Ok(Resolution::File(file)) => Some(p.result(vec![file])),
            Ok(Resolution::Dir(dir)) => {
                p.navigate(dir, true);
                None
            }
            Err(e) => {
                p.error = e;
                None
            }
        },
    }
}

/* ---------- Устройства ---------- */

fn fs_total_bytes(path: &Path) -> u64 {
    let Ok(c) = CString::new(path.to_string_lossy().as_bytes()) else {
        return 0;
    };
    let mut st: libc::statvfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statvfs(c.as_ptr(), &mut st) } != 0 {
        return 0;
    }
    let frsize = if st.f_frsize > 0 { st.f_frsize as u64 } else { st.f_bsize as u64 };
    (st.f_blocks as u64).saturating_mul(frsize)
}

fn storage_devices() -> Vec<(String, PathBuf)> {
    const PHYSICAL: &[&str] = &["ext4", "ext3", "ext2", "btrfs", "xfs", "f2fs", "vfat", "exfat", "ntfs", "ntfs3", "zfs", "hfsplus", "apfs"];
    let Ok(text) = std::fs::read_to_string("/proc/mounts") else {
        return Vec::new();
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for line in text.lines() {
        let mut it = line.split_whitespace();
        let _dev = it.next();
        let (Some(mp), Some(fs)) = (it.next(), it.next()) else { continue };
        if !PHYSICAL.contains(&fs) {
            continue;
        }
        let mp = mp.replace("\\040", " ");
        if mp.starts_with("/boot") || mp.starts_with("/run") || mp.starts_with("/snap") || mp.starts_with("/var/lib") || mp.starts_with("/sys") {
            continue;
        }
        if !seen.insert(mp.clone()) {
            continue;
        }
        let path = PathBuf::from(&mp);
        let total = fs_total_bytes(&path);
        if total == 0 {
            continue;
        }
        let label = if mp == "/" {
            "Root".to_string()
        } else if mp == "/home" {
            "Home".to_string()
        } else {
            path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| mp.clone())
        };
        out.push((format!("{} · {}", format_iec_size(total), label), path));
    }
    out.sort_by_key(|(_, p)| {
        if p == Path::new("/") {
            0
        } else if p == Path::new("/home") {
            1
        } else {
            2
        }
    });
    out
}

fn crumbs_for(dir: &Path, home: &Path, places: &[Place]) -> Vec<(String, PathBuf)> {
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    if dir == home {
        out.push(("Home".to_string(), home.to_path_buf()));
        return out;
    }
    if let Ok(rel) = dir.strip_prefix(home) {
        out.push(("Home".to_string(), home.to_path_buf()));
        let mut acc = home.to_path_buf();
        for comp in rel.components() {
            acc.push(comp.as_os_str());
            let label = friendly_name(&acc, home, places).unwrap_or_else(|| comp.as_os_str().to_string_lossy().to_string());
            out.push((label, acc.clone()));
        }
    } else {
        out.push(("Root".to_string(), PathBuf::from("/")));
        let mut acc = PathBuf::from("/");
        for comp in dir.components() {
            if let Component::Normal(os) = comp {
                acc.push(os);
                let label = friendly_name(&acc, home, places).unwrap_or_else(|| os.to_string_lossy().to_string());
                out.push((label, acc.clone()));
            }
        }
    }
    out
}

/* ---------- Отрисовка ---------- */

pub(super) fn draw_picker(
    ui: &mut Ui,
    painter: &eframe::egui::Painter,
    t: &Theme,
    screen: Rect,
    p: &mut PickerDialog,
    places: &[Place],
    enter: bool,
    esc: bool,
    clicked_out: bool,
) -> Option<PickerOutcome> {
    if esc {
        return Some(PickerOutcome::Cancel);
    }
    // Если список File type был раскрыт в прошлом кадре, поле Name под ним
    // рисуем без TextEdit, чтобы клик по пункту списка не забирал фокус.
    let filter_was_open = p.filter_open;

    // Клавиатура: стрелки и Backspace, пока не редактируется поле Name.
    let typing = ui.ctx().wants_keyboard_input();
    if !typing {
        let (up, down, back) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Backspace)));
        if up || down {
            let n = p.entries.len();
            if n > 0 {
                let idx = match (p.selected_index(), up) {
                    (Some(i), true) => i.saturating_sub(1),
                    (Some(i), false) => (i + 1).min(n - 1),
                    (None, true) => n - 1,
                    (None, false) => 0,
                };
                p.select_entry(idx);
                p.scroll_to_selected = true;
            }
        }
        if back {
            p.go_up();
        }
    }

    let cw = (screen.width() - 40.0).clamp(760.0, 1120.0).min(screen.width() - 16.0);
    let ch = (screen.height() - 32.0).clamp(560.0, 760.0).min(screen.height() - 16.0);
    let card = Rect::from_center_size(screen.center(), vec2(cw, ch));
    let x0 = card.left();
    let y0 = card.top();
    let bottom = card.bottom();
    let right = card.right();

    painter.rect_filled(card, 12.0, t.dialog_bg);
    painter.rect_stroke(card.shrink(0.5), 12.0, Stroke::new(1.0_f32, t.dialog_line));
    let _card_block = ui.interact(card, Id::new("ton_dialog_card_block"), Sense::click());

    /* Заголовок */
    let head_cy = y0 + 21.0;
    paint_icon(painter, Icon::ImagePlus, Rect::from_center_size(pos2(x0 + 20.0, head_cy), vec2(15.0, 15.0)), t.muted, 1.6);
    txt(painter, pos2(x0 + 36.0, head_cy), Align2::LEFT_CENTER, &p.title, font_semibold(14.5), t.text);
    let xr = Rect::from_center_size(pos2(right - 22.0, head_cy), vec2(26.0, 26.0));
    let xresp = ui.interact(xr, Id::new("ton_picker_close_x"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if xresp.hovered() {
        painter.rect_filled(xr, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18));
    }
    paint_icon(painter, Icon::Close, Rect::from_center_size(xr.center(), vec2(13.0, 13.0)), if xresp.hovered() { t.text } else { t.muted }, 1.7);
    painter.line_segment([pos2(x0 + 1.0, y0 + 40.0), pos2(right - 1.0, y0 + 40.0)], Stroke::new(1.0_f32, t.dialog_line));
    let body_top = y0 + 40.0;

    /* Левая колонка: Places и Devices */
    let sb_x = x0 + 8.0;
    let sb_w = 176.0;
    let mut sy = body_top + 10.0;
    txt(painter, pos2(sb_x + 6.0, sy + 9.0), Align2::LEFT_CENTER, "Places", font_medium(11.0), t.muted);
    sy += 20.0;
    let home = dirs::home_dir().unwrap_or_default();
    let mut side_nav: Option<PathBuf> = None;
    for place in places.iter().filter(|pl| pl.kind != PlaceKind::Root) {
        let row = Rect::from_min_size(pos2(sb_x, sy), vec2(sb_w, 28.0));
        let active = p.dir == place.path || (place.kind == PlaceKind::Home && p.dir == home);
        let resp = ui.interact(row, ui.id().with(("ton_pick_place", &place.label)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if active {
            painter.rect_filled(row, 4.0, t.row_hover);
        } else if resp.hovered() {
            painter.rect_filled(row, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 12));
        }
        paint_icon(
            painter,
            icon_for_place(place.kind),
            Rect::from_center_size(pos2(row.left() + 17.0, row.center().y), vec2(15.0, 15.0)),
            if active || resp.hovered() { t.text } else { t.muted },
            1.6,
        );
        let f = if active { font_semibold(12.4) } else { font_medium(12.4) };
        txt(painter, pos2(row.left() + 33.0, row.center().y), Align2::LEFT_CENTER, &place.label, f, t.text);
        if resp.clicked() {
            side_nav = Some(place.path.clone());
        }
        sy += 29.0;
    }
    if !p.devices.is_empty() {
        sy += 10.0;
        txt(painter, pos2(sb_x + 6.0, sy + 9.0), Align2::LEFT_CENTER, "Devices", font_medium(11.0), t.muted);
        sy += 20.0;
        let devices = p.devices.clone();
        for (label, path) in &devices {
            let row = Rect::from_min_size(pos2(sb_x, sy), vec2(sb_w, 28.0));
            let active = p.dir == *path;
            let resp = ui.interact(row, ui.id().with(("ton_pick_dev", label)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            if active {
                painter.rect_filled(row, 4.0, t.row_hover);
            } else if resp.hovered() {
                painter.rect_filled(row, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 12));
            }
            paint_icon(
                painter,
                Icon::Drive,
                Rect::from_center_size(pos2(row.left() + 17.0, row.center().y), vec2(15.0, 15.0)),
                if active || resp.hovered() { t.text } else { t.muted },
                1.6,
            );
            let lf = if active { font_semibold(12.2) } else { font_medium(12.2) };
            let shown = ellipsize(painter, label, &lf, sb_w - 38.0);
            txt(painter, pos2(row.left() + 33.0, row.center().y), Align2::LEFT_CENTER, &shown, lf, t.text);
            if resp.clicked() {
                side_nav = Some(path.clone());
            }
            sy += 29.0;
        }
    }
    if let Some(path) = side_nav {
        p.navigate(path, true);
    }

    /* Правая часть */
    let cx = sb_x + sb_w + 16.0;
    let cr = right - 14.0;
    let cwid = (cr - cx).max(200.0);
    let tb_top = body_top + 6.0;
    let tb_cy = tb_top + 14.0;

    let back_r = Rect::from_center_size(pos2(cx + 13.0, tb_cy), vec2(26.0, 26.0));
    let fwd_r = Rect::from_center_size(pos2(cx + 42.0, tb_cy), vec2(26.0, 26.0));
    let up_r = Rect::from_center_size(pos2(cx + 71.0, tb_cy), vec2(26.0, 26.0));
    let ref_r = Rect::from_center_size(pos2(cx + 100.0, tb_cy), vec2(26.0, 26.0));
    if icon_button(ui, painter, t, back_r, "ton_pick_back", Icon::Back, false, "Back", p.hist_pos > 0) {
        p.go_history(-1);
    }
    if icon_button(ui, painter, t, fwd_r, "ton_pick_fwd", Icon::Forward, false, "Forward", p.hist_pos + 1 < p.history.len()) {
        p.go_history(1);
    }
    if icon_button(ui, painter, t, up_r, "ton_pick_up", Icon::Up, false, "Up", p.dir.parent().is_some()) {
        p.go_up();
    }
    if icon_button(ui, painter, t, ref_r, "ton_pick_refresh", Icon::Refresh, false, "Refresh", true) {
        p.reload();
    }

    // Хлебные крошки.
    let segs = crumbs_for(&p.dir, &home, places);
    let crumb_area = Rect::from_min_max(pos2(cx + 122.0, tb_cy - 12.0), pos2(cr, tb_cy + 12.0));
    if !segs.is_empty() && crumb_area.width() > 40.0 {
        let font = font_medium(12.2);
        let widths: Vec<f32> = segs.iter().map(|(l, _)| text_w(painter, l, &font) + 12.0).collect();
        let sep = 12.0;
        let total: f32 = widths.iter().sum::<f32>() + sep * segs.len().saturating_sub(1) as f32;
        let mut items: Vec<(Option<usize>, bool)> = Vec::new();
        if total <= crumb_area.width() {
            for i in 0..segs.len() {
                items.push((Some(i), i + 1 < segs.len()));
            }
        } else {
            items.push((Some(0), true));
            let mut tail: Vec<usize> = Vec::new();
            let mut used = widths[0] + sep + 20.0 + sep;
            for i in (1..segs.len()).rev() {
                let w = text_w(painter, &segs[i].0, &font) + 12.0 + sep;
                if used + w > crumb_area.width() && !tail.is_empty() {
                    break;
                }
                used += w;
                tail.push(i);
            }
            tail.reverse();
            items.push((None, true));
            for (k, i) in tail.iter().enumerate() {
                items.push((Some(*i), k + 1 < tail.len()));
            }
        }
        let cp = painter.with_clip_rect(crumb_area);
        let mut x = crumb_area.left();
        let mut nav: Option<PathBuf> = None;
        for (k, (idx_opt, has_sep)) in items.iter().enumerate() {
            match idx_opt {
                Some(idx) => {
                    let (label, path) = &segs[*idx];
                    let last = *idx + 1 == segs.len();
                    let w = text_w(&cp, label, &font) + 12.0;
                    let r = Rect::from_min_size(pos2(x, tb_cy - 12.0), vec2(w, 24.0));
                    let resp = ui
                        .interact(r, ui.id().with(("ton_pick_crumb", k, idx)), Sense::click())
                        .on_hover_cursor(if last { CursorIcon::Default } else { CursorIcon::PointingHand });
                    if !last && resp.hovered() {
                        cp.rect_filled(r, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14));
                    }
                    let col = if last || resp.hovered() { t.text } else { t.muted };
                    txt(&cp, pos2(x + w / 2.0, tb_cy), Align2::CENTER_CENTER, label, font.clone(), col);
                    if resp.clicked() && !last {
                        nav = Some(path.clone());
                    }
                    x += w;
                }
                None => {
                    txt(&cp, pos2(x + 10.0, tb_cy), Align2::CENTER_CENTER, "…", font_medium(12.2), t.faint);
                    x += 20.0;
                }
            }
            if *has_sep {
                paint_icon(&cp, Icon::ChevronRight, Rect::from_center_size(pos2(x + 6.0, tb_cy), vec2(9.0, 9.0)), t.faint, 1.5);
                x += sep;
            }
        }
        if let Some(path) = nav {
            p.navigate(path, true);
        }
    }

    // Панель списка файлов (если у портала есть choices — оставляем под них место).
    let choice_rows = p.choices.len().min(4);
    let choices_h = if choice_rows > 0 { 8.0 + choice_rows as f32 * 30.0 } else { 0.0 };
    let panel = Rect::from_min_max(pos2(cx, tb_top + 34.0), pos2(cr, bottom - 100.0 - choices_h));
    painter.rect_filled(panel, 4.0, t.dialog_card);
    painter.rect_stroke(panel.shrink(0.5), 4.0, Stroke::new(1.0_f32, t.dialog_line));
    let date_right = panel.right() - 12.0;
    let date_w = 142.0;
    let size_right = date_right - date_w - 8.0;
    let size_left = size_right - 88.0;
    let name_x = panel.left() + 34.0;
    let name_max = (size_left - 10.0 - name_x).max(80.0);
    let header_cy = panel.top() + 14.0;
    let hf = font_semibold(11.0);

    // Заголовки колонок (клик — сортировка).
    let mut sort_click: Option<PickSort> = None;
    {
        let active = p.sort == PickSort::Name;
        let hx = panel.left() + if active { 20.0 } else { 10.0 };
        let r = Rect::from_min_size(pos2(panel.left() + 4.0, panel.top() + 2.0), vec2(cwid.min(260.0), 24.0));
        let resp = ui.interact(r, Id::new("ton_pick_sort_name"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if active {
            paint_icon(painter, if p.sort_asc { Icon::ArrowUp } else { Icon::ArrowDown }, Rect::from_center_size(pos2(panel.left() + 12.0, header_cy), vec2(9.0, 9.0)), t.text, 1.6);
        }
        txt(painter, pos2(hx, header_cy), Align2::LEFT_CENTER, "Name", hf.clone(), if active || resp.hovered() { t.text } else { t.muted });
        if resp.clicked() {
            sort_click = Some(PickSort::Name);
        }
    }
    {
        let active = p.sort == PickSort::Size;
        let tw = text_w(painter, "Size", &hf);
        let r = Rect::from_min_size(pos2(size_right - tw - 24.0, panel.top() + 2.0), vec2(tw + 30.0, 24.0));
        let resp = ui.interact(r, Id::new("ton_pick_sort_size"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if active {
            paint_icon(painter, if p.sort_asc { Icon::ArrowUp } else { Icon::ArrowDown }, Rect::from_center_size(pos2(size_right - tw - 8.0, header_cy), vec2(9.0, 9.0)), t.text, 1.6);
        }
        txt(painter, pos2(size_right, header_cy), Align2::RIGHT_CENTER, "Size", hf.clone(), if active || resp.hovered() { t.text } else { t.muted });
        if resp.clicked() {
            sort_click = Some(PickSort::Size);
        }
    }
    {
        let active = p.sort == PickSort::Date;
        let tw = text_w(painter, "Date", &hf);
        let r = Rect::from_min_size(pos2(date_right - tw - 24.0, panel.top() + 2.0), vec2(tw + 30.0, 24.0));
        let resp = ui.interact(r, Id::new("ton_pick_sort_date"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if active {
            paint_icon(painter, if p.sort_asc { Icon::ArrowUp } else { Icon::ArrowDown }, Rect::from_center_size(pos2(date_right - tw - 8.0, header_cy), vec2(9.0, 9.0)), t.text, 1.6);
        }
        txt(painter, pos2(date_right, header_cy), Align2::RIGHT_CENTER, "Date", hf.clone(), if active || resp.hovered() { t.text } else { t.muted });
        if resp.clicked() {
            sort_click = Some(PickSort::Date);
        }
    }
    painter.line_segment(
        [pos2(panel.left() + 1.0, panel.top() + 27.5), pos2(panel.right() - 1.0, panel.top() + 27.5)],
        Stroke::new(1.0_f32, t.line),
    );
    if let Some(key) = sort_click {
        if p.sort == key {
            p.sort_asc = !p.sort_asc;
        } else {
            p.sort = key;
            p.sort_asc = matches!(key, PickSort::Name);
        }
        p.reload();
    }

    // Строки файлов.
    let rows_rect = Rect::from_min_max(pos2(panel.left() + 1.0, panel.top() + 28.0), pos2(panel.right() - 1.0, panel.bottom() - 1.0));
    let entries = p.visible_entries();
    let mut pending_open: Option<(bool, PathBuf)> = None;
    let multi_mode = p.mode == PickerMode::OpenFiles;
    // В режиме OpenFiles повторный клик по уже выбранному файлу снимает выбор;
    // двойной клик открывает именно этот файл.
    let mut row_action: Option<(usize, bool, bool)> = None;
    ui.allocate_ui_at_rect(rows_rect, |ui| {
        ui.set_clip_rect(rows_rect);
        let area = egui::ScrollArea::vertical()
            .id_source(("ton_picker_scroll", &p.dir))
            .auto_shrink([false; 2]);
        area.show(ui, |ui| {
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let full_w = ui.available_width().max(120.0);
            if let Some(err) = &p.list_error {
                let (r, _) = ui.allocate_exact_size(vec2(full_w, 90.0), Sense::hover());
                txt(ui.painter(), r.center(), Align2::CENTER_CENTER, err, font_regular(12.0), t.muted);
                return;
            }
            if entries.is_empty() {
                let (r, _) = ui.allocate_exact_size(vec2(full_w, 90.0), Sense::hover());
                let msg = if p.folder_only() {
                    "No folders"
                } else if p.filters[p.filter_idx].rules.is_empty() {
                    "Empty folder"
                } else {
                    "No matching files"
                };
                txt(ui.painter(), r.center(), Align2::CENTER_CENTER, msg, font_regular(12.0), t.muted);
                return;
            }
            for (i, e) in entries.iter().enumerate() {
                let (row_full, _) = ui.allocate_exact_size(vec2(full_w, 27.0), Sense::hover());
                let r = Rect::from_min_size(pos2(row_full.left() + 2.0, row_full.top()), vec2(full_w - 4.0, 25.0));
                let resp = ui
                    .interact(r, ui.id().with(("ton_pick_row", &e.path)), Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand);
                let clicked = resp.clicked() || resp.double_clicked();
                let double = resp.double_clicked();
                if clicked {
                    row_action = Some((i, double, resp.clicked()));
                }
                let selected = if multi_mode && !e.is_dir {
                    p.multi_selected.contains(&e.path) || (clicked && double)
                } else {
                    p.selected.as_ref() == Some(&e.path)
                };
                let pnt = ui.painter_at(r);
                if selected {
                    pnt.rect_filled(r, 3.0, t.selected);
                } else if resp.hovered() {
                    pnt.rect_filled(r, 3.0, t.row_hover);
                }
                let cy = r.center().y;
                if e.is_dir {
                    paint_folder_filled(&pnt, Rect::from_center_size(pos2(r.left() + 15.0, cy + 0.5), vec2(17.0, 14.0)), t);
                } else {
                    paint_file_filled(&pnt, Rect::from_center_size(pos2(r.left() + 15.0, cy), vec2(13.0, 16.0)), t);
                }
                let nf = if selected { font_semibold(12.3) } else { font_medium(12.3) };
                let nm = ellipsize(&pnt, &e.name, &nf, name_max);
                clip_text(&pnt, Rect::from_min_size(pos2(name_x, r.top()), vec2(name_max + 2.0, r.height())), pos2(name_x, cy), Align2::LEFT_CENTER, &nm, nf, t.text);
                let (stxt, scol) = if e.is_dir { ("—".to_string(), t.faint) } else { (format_iec_size(e.size), t.text) };
                txt(&pnt, pos2(size_right, cy), Align2::RIGHT_CENTER, &stxt, font_mono(10.6), scol);
                txt(&pnt, pos2(date_right, cy), Align2::RIGHT_CENTER, &format_modified(e.mtime), font_mono(10.4), t.muted);
                if p.scroll_to_selected && selected {
                    ui.scroll_to_rect(r, Some(Align::Center));
                }
                let _ = i;
            }
        });
    });
    if let Some((idx, double, single_click)) = row_action {
        if let Some(e) = entries.get(idx).cloned() {
            p.error.clear();
            p.overwrite_pending = None;
            if multi_mode && !e.is_dir {
                if double {
                    pending_open = Some((false, e.path.clone()));
                } else if single_click {
                    if let Some(pos) = p.multi_selected.iter().position(|x| x == &e.path) {
                        p.multi_selected.remove(pos);
                    } else {
                        p.multi_selected.push(e.path.clone());
                    }
                }
                p.selected = Some(e.path.clone());
                p.name_value = e.name.clone();
            } else {
                p.multi_selected.clear();
                p.selected = Some(e.path.clone());
                if !p.folder_only() {
                    p.name_value = e.name.clone();
                }
                if double {
                    pending_open = Some((e.is_dir, e.path.clone()));
                }
            }
        }
    }
    p.scroll_to_selected = false;
    if let Some((is_dir, path)) = pending_open {
        if is_dir {
            p.navigate(path, true);
        } else if p.mode == PickerMode::SaveFile {
            // В диалоге сохранения двойной клик по существующему файлу
            // подставляет имя, но не перезаписывает его без подтверждения.
            if let Some(e) = p.entries.iter().find(|e| e.path == path) {
                p.name_value = e.name.clone();
            }
            p.selected = Some(path);
        } else {
            return Some(PickerOutcome::Picked(p.result(vec![path])));
        }
    }

    // Дополнительные choices из портала: чекбоксы или ряд кнопок-вариантов.
    if choice_rows > 0 {
        let mut c_y = bottom - 100.0 - choices_h + 8.0;
        for ci in 0..choice_rows {
            let cy = c_y + 13.0;
            let choice = p.choices[ci].clone();
            if choice.options.is_empty() {
                let cb_r = Rect::from_center_size(pos2(cx + 11.0, cy), vec2(24.0, 24.0));
                let mut toggled = checkbox(ui, painter, t, cb_r, ("ton_picker_choice_cb", ci), p.choice_values[ci] == "true");
                let lbl = ellipsize(painter, &choice.label, &font_medium(12.2), (cr - (cx + 28.0)).max(60.0));
                let tw = text_w(painter, &lbl, &font_medium(12.2));
                let lr = Rect::from_min_size(pos2(cx + 28.0, cy - 13.0), vec2(tw + 8.0, 26.0));
                let lresp = ui.interact(lr, ui.id().with(("ton_picker_choice_lbl", ci)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                txt(painter, pos2(cx + 30.0, cy), Align2::LEFT_CENTER, &lbl, font_medium(12.2), t.text);
                if lresp.clicked() {
                    toggled = true;
                }
                if toggled {
                    p.choice_values[ci] = if p.choice_values[ci] == "true" { "false".to_string() } else { "true".to_string() };
                }
            } else {
                let lbl = ellipsize(painter, &choice.label, &font_medium(12.2), 112.0);
                txt(painter, pos2(cx, cy), Align2::LEFT_CENTER, &lbl, font_medium(12.2), t.muted);
                let mut ox = cx + 124.0;
                let mut picked_opt: Option<String> = None;
                for (oid, olabel) in &choice.options {
                    let ow = (text_w(painter, olabel, &font_semibold(11.6)) + 24.0).max(52.0);
                    if ox + ow > cr {
                        break;
                    }
                    let selected = p.choice_values[ci] == *oid;
                    let r = Rect::from_min_size(pos2(ox, cy - 12.0), vec2(ow, 24.0));
                    let kind = if selected { BtnKind::Accent } else { BtnKind::Secondary };
                    if button(ui, painter, t, r, ("ton_picker_choice_opt", ci, oid), olabel, None, kind, true) {
                        picked_opt = Some(oid.clone());
                    }
                    ox += ow + 6.0;
                }
                if let Some(oid) = picked_opt {
                    p.choice_values[ci] = oid;
                }
            }
            c_y += 30.0;
        }
    }

    // Поле Name (в SaveFiles вместо него — имена сохраняемых файлов).
    let name_y = bottom - 84.0;
    let name_x0 = cx + 68.0;
    let name_rect = Rect::from_min_size(pos2(name_x0, name_y), vec2((cr - name_x0).max(120.0), 30.0));
    let has_error = !p.error.is_empty();
    let mut name_focused = false;
    if p.mode == PickerMode::SaveFiles {
        txt(painter, pos2(cx, name_y + 15.0), Align2::LEFT_CENTER, "Files:", font_medium(11.5), t.muted);
        painter.rect_filled(name_rect, 4.0, t.input_bg);
        let summary = if p.files.is_empty() { "No files".to_string() } else { p.files.join(", ") };
        let shown = ellipsize(painter, &summary, &font_medium(12.5), name_rect.width() - 20.0);
        txt(painter, pos2(name_rect.left() + 10.0, name_rect.center().y), Align2::LEFT_CENTER, &shown, font_medium(12.5), if p.files.is_empty() { t.muted } else { t.text });
        painter.rect_stroke(name_rect, 4.0, Stroke::new(1.0_f32, t.input_stroke));
    } else {
        txt(painter, pos2(cx, name_y + 15.0), Align2::LEFT_CENTER, "Name:", font_medium(11.5), t.muted);
        painter.rect_filled(name_rect, 4.0, t.input_bg);
        if filter_was_open {
            let shown = ellipsize(painter, &p.name_value, &font_medium(12.5), name_rect.width() - 20.0);
            txt(painter, pos2(name_rect.left() + 10.0, name_rect.center().y), Align2::LEFT_CENTER, &shown, font_medium(12.5), t.text);
        } else {
            let before = p.name_value.clone();
            let focus_now = p.focus_name;
            let name_resp = text_edit_at(ui, name_rect.shrink2(vec2(10.0, 8.0)), "ton_picker_name", &mut p.name_value, font_medium(12.5), t.text, "", t.faint, focus_now);
            if p.name_value != before {
                p.error.clear();
                p.overwrite_pending = None;
                if p.mode == PickerMode::OpenFiles {
                    p.multi_selected.clear();
                }
            }
            name_focused = name_resp.has_focus();
        }
        p.focus_name = false;
        let nborder = if has_error {
            t.danger
        } else if name_focused {
            with_alpha(t.accent, 0.9)
        } else {
            t.input_stroke
        };
        painter.rect_stroke(name_rect, 4.0, Stroke::new(if name_focused { 1.5_f32 } else { 1.0_f32 }, nborder));
    }

    // Строка File type и кнопки.
    let act_y = bottom - 44.0;
    let act_cy = act_y + 15.0;
    let show_files = !p.folder_only();
    let dd_rect = Rect::from_min_size(pos2(cx + 68.0, act_y + 1.0), vec2(176.0, 28.0));
    let was_open = p.filter_open;
    if show_files {
        txt(painter, pos2(cx, act_cy), Align2::LEFT_CENTER, "File type:", font_medium(11.5), t.muted);
        let dd_resp = ui.interact(dd_rect, Id::new("ton_picker_filter_btn"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        painter.rect_filled(dd_rect, 4.0, if dd_resp.hovered() || p.filter_open { t.button_hover } else { t.button_bg });
        painter.rect_stroke(dd_rect, 4.0, Stroke::new(1.0_f32, t.button_stroke));
        let ftext = ellipsize(painter, &p.filters[p.filter_idx].label, &font_medium(12.0), dd_rect.width() - 30.0);
        txt(painter, pos2(dd_rect.left() + 10.0, dd_rect.center().y), Align2::LEFT_CENTER, &ftext, font_medium(12.0), t.text);
        paint_icon(painter, Icon::ChevronDown, Rect::from_center_size(pos2(dd_rect.right() - 14.0, dd_rect.center().y), vec2(10.0, 10.0)), t.muted, 1.6);
        if dd_resp.clicked() {
            p.filter_open = !p.filter_open;
        }
    } else if p.filter_open {
        p.filter_open = false;
    }

    let btn_h = 28.0;
    let mut label = p.accept_label.clone();
    if p.mode == PickerMode::SaveFile && p.overwrite_pending.is_some() {
        label = "Replace".to_string();
    }
    let btn_w = (text_w(painter, &label, &font_semibold(13.0)) + 34.0).max(84.0);
    let cancel_r = Rect::from_min_size(pos2(cr - 84.0, act_cy - btn_h / 2.0), vec2(84.0, btn_h));
    let open_r = Rect::from_min_size(pos2(cancel_r.left() - 8.0 - btn_w, act_cy - btn_h / 2.0), vec2(btn_w, btn_h));
    let can_open = match p.mode {
        PickerMode::SaveFile => !p.name_value.trim().is_empty(),
        PickerMode::OpenFiles => !p.multi_selected.is_empty() || !p.name_value.trim().is_empty(),
        PickerMode::OpenFolder | PickerMode::SaveFiles => true,
        PickerMode::OpenFile => !p.name_value.trim().is_empty(),
    };
    let open_clicked = button(ui, painter, t, open_r, "ton_picker_open", &label, None, if can_open { BtnKind::Accent } else { BtnKind::Secondary }, can_open);
    let cancel_clicked = button(ui, painter, t, cancel_r, "ton_picker_cancel", "Cancel", None, BtnKind::Secondary, true);

    // Ошибка/подсказка между фильтром и кнопками.
    if !p.error.is_empty() {
        let ex = if show_files { dd_rect.right() + 12.0 } else { cx + 68.0 };
        let maxw = open_r.left() - 10.0 - ex;
        if maxw > 24.0 {
            let err = ellipsize(painter, &p.error, &font_medium(11.0), maxw);
            txt(painter, pos2(ex, act_cy), Align2::LEFT_CENTER, &err, font_medium(11.0), t.danger_strong);
        }
    }

    // Выпадающий список File type (поверх остального).
    if p.filter_open && show_files {
        let n = p.filters.len() as f32;
        let oh = 26.0;
        let popup_h = n * oh + 8.0;
        let popup = Rect::from_min_size(pos2(dd_rect.left(), dd_rect.top() - 2.0 - popup_h), vec2(dd_rect.width().max(176.0), popup_h));
        painter.rect_filled(popup, 4.0, t.popover_bg);
        painter.rect_stroke(popup.shrink(0.5), 4.0, Stroke::new(1.0_f32, t.popover_stroke));
        let mut pick_filter: Option<usize> = None;
        for i in 0..p.filters.len() {
            let r = Rect::from_min_size(pos2(popup.left() + 4.0, popup.top() + 4.0 + i as f32 * oh), vec2(popup.width() - 8.0, oh - 2.0));
            let resp = ui.interact(r, Id::new(("ton_picker_filter_opt", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            if i == p.filter_idx {
                painter.rect_filled(r, 3.0, t.row_hover);
            } else if resp.hovered() {
                painter.rect_filled(r, 3.0, Color32::from_rgba_unmultiplied(255, 255, 255, 10));
            }
            txt(painter, pos2(r.left() + 8.0, r.center().y), Align2::LEFT_CENTER, &p.filters[i].label, font_medium(12.0), t.text);
            if resp.clicked() {
                pick_filter = Some(i);
            }
        }
        if let Some(i) = pick_filter {
            if i != p.filter_idx {
                p.filter_idx = i;
                p.selected = None;
                p.multi_selected.clear();
                if p.mode != PickerMode::SaveFile {
                    p.name_value.clear();
                }
                p.error.clear();
                p.overwrite_pending = None;
                p.reload();
            }
            p.filter_open = false;
        } else if was_open {
            let click = ui.input(|inp| if inp.pointer.any_click() { inp.pointer.interact_pos() } else { None });
            if let Some(pos) = click {
                if !popup.contains(pos) && !dd_rect.contains(pos) {
                    p.filter_open = false;
                }
            }
        }
    }

    if cancel_clicked || clicked_out || xresp.clicked() {
        return Some(PickerOutcome::Cancel);
    }
    if enter || open_clicked {
        if let Some(result) = try_accept(p) {
            return Some(PickerOutcome::Picked(result));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_filter_skips_non_images() {
        let f = PickerFilter::images();
        assert!(f.matches("photo.JPG"));
        assert!(f.matches("icon.png"));
        assert!(!f.matches("notes.txt"));
        assert!(!f.matches("archive.zip"));
        let all = PickerFilter::all();
        assert!(all.matches("notes.txt"));
        assert!(all.matches("no_extension"));
    }

    #[test]
    fn resolve_typed_name_dir_and_missing_file() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("ton-picker-test-{}-{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("file.txt"), b"x").unwrap();
        let target = dir.join("file.txt");
        let mut p = PickerDialog::for_icon(dir.clone(), target);
        assert_eq!(p.icon_target(), Some(dir.join("file.txt").as_path()));
        // По умолчанию фильтр Images: в списке только папки.
        assert_eq!(p.entries.len(), 1);
        assert!(p.entries[0].is_dir);
        // Фильтр All Files показывает и файл.
        p.filter_idx = 1;
        p.reload();
        assert_eq!(p.entries.len(), 2);

        p.name_value = "file.txt".to_string();
        match resolve_target(&p) {
            Ok(Resolution::File(path)) => assert!(path.ends_with("file.txt")),
            _ => panic!("expected file"),
        }
        p.name_value = "sub".to_string();
        match resolve_target(&p) {
            Ok(Resolution::Dir(path)) => assert!(path.ends_with("sub")),
            _ => panic!("expected dir"),
        }
        p.name_value = "missing.txt".to_string();
        assert!(resolve_target(&p).is_err());

        p.navigate(dir.join("sub"), true);
        assert!(p.dir.ends_with("sub"));
        p.go_up();
        assert_eq!(p.dir, std::fs::canonicalize(&dir).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn save_file_accepts_new_name_and_confirms_overwrite() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("ton-save-test-{}-{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("old.txt"), b"x").unwrap();
        let mut req = PickerRequest::open_file();
        req.mode = PickerMode::SaveFile;
        req.accept_label.clear();
        req.start_dir = Some(dir.clone());
        req.name = "new.txt".to_string();
        let mut p = PickerDialog::for_request(req);
        assert_eq!(p.mode, PickerMode::SaveFile);
        assert_eq!(p.accept_label, "Save");
        let res = try_accept(&mut p).expect("new file accepted");
        assert_eq!(res.paths, vec![std::fs::canonicalize(&dir).unwrap().join("new.txt")]);

        p.name_value = "old.txt".to_string();
        p.overwrite_pending = None;
        assert!(try_accept(&mut p).is_none());
        assert!(p.error.contains("already exists"));
        assert!(p.overwrite_pending.is_some());
        let res = try_accept(&mut p).expect("second click replaces");
        assert_eq!(res.paths, vec![std::fs::canonicalize(&dir).unwrap().join("old.txt")]);

        p.name_value = "sub/".to_string();
        assert!(try_accept(&mut p).is_none());
        assert!(p.error.contains("Folder not found"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn portal_requests_map_modes_filters_and_choices() {
        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("ton-portal-test-{}-{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        std::fs::write(dir.join("a.png"), b"x").unwrap();
        std::fs::write(dir.join("b.txt"), b"x").unwrap();

        let mut req = PickerRequest::open_file();
        req.mode = PickerMode::OpenFolder;
        req.accept_label.clear();
        req.start_dir = Some(dir.clone());
        req.title = "Pick Folder".into();
        let mut p = PickerDialog::for_request(req.clone());
        assert_eq!(p.title, "Pick Folder");
        assert_eq!(p.accept_label, "Select");
        assert_eq!(p.entries.len(), 1);
        assert!(p.entries[0].is_dir);
        let res = try_accept(&mut p).expect("current folder selectable");
        assert_eq!(res.paths, vec![std::fs::canonicalize(&dir).unwrap()]);

        req.mode = PickerMode::OpenFiles;
        req.filters = vec![PickerFilter { label: "PNG".into(), rules: vec![FilterRule { kind: 0, pattern: "*.png".into() }] }];
        req.choices = vec![PickerChoice { id: "mode".into(), label: "Mode".into(), options: vec![], initial: "true".into() }];
        let mut p = PickerDialog::for_request(req);
        assert_eq!(p.entries.len(), 2); // folder + a.png
        p.multi_selected = vec![std::fs::canonicalize(dir.join("a.png")).unwrap()];
        let res = try_accept(&mut p).unwrap();
        assert_eq!(res.paths.len(), 1);
        assert_eq!(res.choices, vec![("mode".to_string(), "true".to_string())]);
        assert_eq!(PickerChoice { id: "x".into(), label: "X".into(), options: vec![("a".into(), "A".into()), ("b".into(), "B".into())], initial: "b".into() }.default_value(), "b");
        assert_eq!(PickerChoice { id: "x".into(), label: "X".into(), options: vec![], initial: String::new() }.default_value(), "false");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
