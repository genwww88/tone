// Состояние приложения «Тон»: навигация, таблица файлов, свойства,
// синхронизация с обоями и фоновые задачи.

mod overlays;
mod paint;
mod picker;
mod places;
mod table;

use crate::fs_ops::{self, FsMsg};
use crate::mime::{self, MimeMsg};
use crate::model::*;
use crate::scan::{self, ScanJob, ScanMsg, Stats};
use crate::theme::{self, Theme};
use crate::wallpaper::{self, ImageSnap, WallpaperMsg};
use eframe::egui::{self, Context, Key, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub enum PromptKind {
    NewFolder,
    NewFile,
    Rename(PathBuf),
    Path,
}

pub struct Prompt {
    pub kind: PromptKind,
    pub title: String,
    pub hint: String,
    pub label: String,
    pub value: String,
    pub error: String,
    pub confirm: String,
}

pub struct PropsData {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: f64,
    pub created: f64,
    pub accessed: f64,
    pub mode: u32,
    pub owner: String,
    pub group: String,
    pub mime: String,
    pub type_label: String,
    pub location: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PropsTab {
    General,
    Permissions,
}

pub struct PropsDialog {
    pub data: PropsData,
    pub tab: PropsTab,
    pub contents: Option<Stats>,
    pub contents_done: bool,
    pub perm_bits: u32,
    pub perm_error: String,
    pub icon_error: String,
}

pub struct DiskEntry {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub done: bool,
    pub incomplete: bool,
}

pub struct DiskUsageDialog {
    pub path: PathBuf,
    pub title: String,
    pub entries: Vec<DiskEntry>,
    pub pending: usize,
    pub truncated: bool,
}

pub enum Dialog {
    Prompt(Prompt),
    Properties(PropsDialog),
    Tone,
    DiskUsage(DiskUsageDialog),
    Settings,
    Picker(picker::PickerDialog),
}

#[derive(Clone)]
pub struct Toast {
    pub text: String,
    pub error: bool,
    pub born: Instant,
}

#[derive(Clone)]
pub struct Clip {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

pub struct TonApp {
    prefs: Prefs,
    home: PathBuf,
    places: Vec<Place>,
    current: PathBuf,
    items: Vec<FileItem>,
    /// Индексы `items` в порядке показа (с учётом поиска).
    order: Vec<usize>,
    hidden_count: usize,
    truncated: bool,
    list_error: Option<String>,

    // Размеры папок
    size_ready: HashMap<PathBuf, Stats>,
    size_pending: HashSet<PathBuf>,
    size_cache: HashMap<PathBuf, (u64, Stats)>,

    history: Vec<PathBuf>,
    hist_pos: usize,

    selected: HashSet<PathBuf>,
    anchor: Option<PathBuf>,

    search_open: bool,
    search: String,
    search_focus: bool,

    clipboard: Option<Clip>,

    dialog: Option<Dialog>,
    dialog_focus: bool,
    toast: Option<Toast>,

    // Фоновые задачи
    scan_jobs: Sender<ScanJob>,
    scan_msgs: Receiver<ScanMsg>,
    dir_gen: Arc<AtomicU64>,
    props_gen: Arc<AtomicU64>,
    disk_gen: Arc<AtomicU64>,
    mime_tx: Sender<PathBuf>,
    mime_rx: Receiver<MimeMsg>,
    mime_over: HashMap<PathBuf, String>,
    mime_pending: HashSet<PathBuf>,
    fs_rx: Option<Receiver<FsMsg>>,
    busy: Option<String>,

    // Свои иконки
    custom_icons: HashMap<PathBuf, PathBuf>,
    icon_textures: HashMap<PathBuf, TextureHandle>,

    // Обои и тон
    wallpaper_force_tx: Sender<()>,
    wallpaper_rx: Receiver<WallpaperMsg>,
    wallpaper: Option<ImageSnap>,
    wallpaper_tex: Option<TextureHandle>,
    wallpaper_backdrop: Option<TextureHandle>,
    wallpaper_missing: bool,
    wallpaper_checked: bool,
    wallpaper_error: Option<String>,
    wallpaper_refresh_pending: bool,

    scroll_reset: bool,
    scroll_to_selected: bool,
    exit_after_picker: bool,
}

impl TonApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        paint::install_fonts(&ctx);

        let prefs = fs_ops::load_prefs();
        let home = dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"));
        let places = places();
        let cached = wallpaper::cached_snapshot();
        let wallpaper_missing = cached.is_none();

        let (force_tx, force_rx) = mpsc::channel();
        let wallpaper_rx = wallpaper::spawn_wallpaper_worker(ctx.clone(), force_rx);
        let pool = scan::spawn_pool(ctx.clone(), 6);
        let (mime_tx, mime_rx) = mime::spawn_mime_worker(ctx.clone());

        let start = initial_dir(&home);
        let dir_gen = Arc::new(AtomicU64::new(1));
        let props_gen = Arc::new(AtomicU64::new(1));
        let disk_gen = Arc::new(AtomicU64::new(1));
        let custom_icons = load_custom_icons();
        let mut icon_textures: HashMap<PathBuf, TextureHandle> = HashMap::new();
        for icon in custom_icons.values() {
            if !icon_textures.contains_key(icon) {
                if let Some(tex) = decode_icon(&ctx, icon) {
                    icon_textures.insert(icon.clone(), tex);
                }
            }
        }

        let mut app = TonApp {
            prefs,
            home: home.clone(),
            places,
            current: start.clone(),
            items: Vec::new(),
            order: Vec::new(),
            hidden_count: 0,
            truncated: false,
            list_error: None,
            size_ready: HashMap::new(),
            size_pending: HashSet::new(),
            size_cache: HashMap::new(),
            history: vec![start],
            hist_pos: 0,
            selected: HashSet::new(),
            anchor: None,
            search_open: false,
            search: String::new(),
            search_focus: false,
            clipboard: None,
            dialog: None,
            dialog_focus: false,
            toast: None,
            scan_jobs: pool.jobs,
            scan_msgs: pool.msgs,
            dir_gen,
            props_gen,
            disk_gen,
            mime_tx,
            mime_rx,
            mime_over: HashMap::new(),
            mime_pending: HashSet::new(),
            fs_rx: None,
            busy: None,
            custom_icons,
            icon_textures,
            wallpaper_force_tx: force_tx,
            wallpaper_rx,
            wallpaper: cached,
            wallpaper_tex: None,
            wallpaper_backdrop: None,
            wallpaper_missing,
            wallpaper_checked: false,
            wallpaper_error: None,
            wallpaper_refresh_pending: false,
            scroll_reset: false,
            scroll_to_selected: false,
            exit_after_picker: false,
        };
        // Кэшированный размытый фон и превью загружаем сразу, до первого кадра:
        // иначе окно на секунду-две открывается с пустым тёмным фоном, пока
        // фоновый поток декодирует обои.
        if let Some(mut snap) = app.wallpaper.take() {
            app.load_wallpaper_textures(&ctx, &mut snap);
            app.wallpaper = Some(snap);
        }
        app.load_current();
        if let Some(req) = picker::startup_request() {
            let dlg = picker::PickerDialog::for_request(req);
            let _ = cc.egui_ctx.send_viewport_cmd(egui::ViewportCommand::Title(dlg.window_title().to_string()));
            app.dialog = Some(Dialog::Picker(dlg));
            app.dialog_focus = false;
        } else if std::env::args().any(|a| a == "--pick-file" || a == "--portal-pick") {
            let start = app.home.clone();
            app.dialog = Some(Dialog::Picker(picker::PickerDialog::for_portal(start)));
            app.dialog_focus = false;
        }

        app
    }

    /* ======================= НАСТРОЙКИ И ТЕМА ======================= */

    fn save_prefs(&self) {
        fs_ops::save_prefs(&self.prefs);
    }

    pub(super) fn resolve_theme(&self) -> Theme {
        let fallback = Tone::from_manual(manual_by_id("sand"));
        let tone = if self.prefs.sync {
            self.wallpaper.as_ref().map(|w| w.tone).unwrap_or(fallback)
        } else {
            Tone::from_manual(manual_by_id(&self.prefs.manual))
        };
        theme::build_theme(&tone)
    }

    pub(super) fn active_backdrop(&self) -> Option<&TextureHandle> {
        if self.prefs.sync {
            self.wallpaper_backdrop.as_ref()
        } else {
            None
        }
    }

    fn toast(&mut self, text: impl Into<String>, error: bool) {
        self.toast = Some(Toast { text: text.into(), error, born: Instant::now() });
    }

    /* ======================= НАВИГАЦИЯ ======================= */

    fn load_current(&mut self) {
        match fs_ops::list_dir(&self.current, self.prefs.show_hidden) {
            Ok(list) => {
                self.items = list.items;
                self.hidden_count = list.hidden_count;
                self.truncated = list.truncated;
                self.list_error = None;
                // Известные размеры папок из кэша — сразу в дело.
                for it in &mut self.items {
                    if it.is_dir {
                        if let Some((key, st)) = self.size_cache.get(&it.path) {
                            if *key == it.mtime_key() {
                                it.size = st.bytes;
                            }
                        }
                    }
                }
                fs_ops::sort_items(&mut self.items, self.prefs.sort_key, self.prefs.sort_asc);
                self.start_size_scans();
                self.rebuild_order();
                self.queue_unknown_mimes();
            }
            Err(e) => {
                self.dir_gen.fetch_add(1, Ordering::Relaxed);
                self.items.clear();
                self.order.clear();
                self.hidden_count = 0;
                self.truncated = false;
                self.selected.clear();
                self.anchor = None;
                self.list_error = Some(e);
            }
        }
    }

    fn start_size_scans(&mut self) {
        let gen = self.dir_gen.fetch_add(1, Ordering::Relaxed) + 1;
        self.size_ready.clear();
        self.size_pending.clear();
        for it in &self.items {
            if !it.is_dir {
                continue;
            }
            if let Some((key, st)) = self.size_cache.get(&it.path) {
                if *key == it.mtime_key() {
                    self.size_ready.insert(it.path.clone(), *st);
                    continue;
                }
            }
            self.size_pending.insert(it.path.clone());
            let _ = self.scan_jobs.send(ScanJob::Dir { cancel: self.dir_gen.clone(), gen, path: it.path.clone() });
        }
    }

    fn queue_unknown_mimes(&mut self) {
        let db = mime::db();
        for it in &self.items {
            if it.is_dir || self.mime_over.contains_key(&it.path) || self.mime_pending.contains(&it.path) {
                continue;
            }
            if db.guess_by_name(&it.name, false).is_none() {
                self.mime_pending.insert(it.path.clone());
                let _ = self.mime_tx.send(it.path.clone());
            }
        }
    }

    fn rebuild_order(&mut self) {
        let q = self.search.trim().to_lowercase();
        self.order = (0..self.items.len())
            .filter(|&i| q.is_empty() || self.items[i].name.to_lowercase().contains(&q))
            .collect();
        self.prune_selection();
    }

    fn prune_selection(&mut self) {
        let visible: HashSet<PathBuf> = self.order.iter().map(|&i| self.items[i].path.clone()).collect();
        self.selected.retain(|p| visible.contains(p));
        if let Some(a) = &self.anchor {
            if !visible.contains(a) {
                self.anchor = None;
            }
        }
    }

    fn resort(&mut self) {
        fs_ops::sort_items(&mut self.items, self.prefs.sort_key, self.prefs.sort_asc);
        self.rebuild_order();
    }

    fn refresh_current(&mut self) {
        self.load_current();
    }

    fn navigate_to(&mut self, path: PathBuf, push: bool) {
        if !path.is_dir() {
            self.toast("Folder is not available", true);
            return;
        }
        let canon = fs::canonicalize(&path).unwrap_or(path);
        if push {
            if self.history.get(self.hist_pos) == Some(&canon) {
                self.refresh_current();
                return;
            }
            self.history.truncate(self.hist_pos + 1);
            self.history.push(canon.clone());
            self.hist_pos = self.history.len() - 1;
        }
        self.current = canon;
        self.selected.clear();
        self.anchor = None;
        self.search_open = false;
        self.search.clear();
        self.search_focus = false;
        self.scroll_reset = true;
        self.scroll_to_selected = false;
        self.load_current();
    }

    fn go_history(&mut self, delta: isize) {
        let pos = self.hist_pos as isize + delta;
        if pos < 0 || pos as usize >= self.history.len() {
            return;
        }
        self.hist_pos = pos as usize;
        self.current = self.history[self.hist_pos].clone();
        self.selected.clear();
        self.anchor = None;
        self.search_open = false;
        self.search.clear();
        self.search_focus = false;
        self.scroll_reset = true;
        self.scroll_to_selected = false;
        self.load_current();
    }

    fn go_up(&mut self) {
        if let Some(parent) = self.current.parent() {
            let p = parent.to_path_buf();
            self.navigate_to(p, true);
        }
    }

    fn folder_title(&self) -> String {
        if let Some(name) = friendly_name(&self.current, &self.home, &self.places) {
            return name;
        }
        self.current
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| self.current.display().to_string())
    }

    fn breadcrumbs(&self) -> Vec<(String, PathBuf)> {
        let mut out: Vec<(String, PathBuf)> = Vec::new();
        if self.current == self.home {
            out.push(("Home".to_string(), self.home.clone()));
            return out;
        }
        if let Ok(rel) = self.current.strip_prefix(&self.home) {
            out.push(("Home".to_string(), self.home.clone()));
            let mut acc = self.home.clone();
            for comp in rel.components() {
                acc.push(comp.as_os_str());
                let label = friendly_name(&acc, &self.home, &self.places)
                    .unwrap_or_else(|| comp.as_os_str().to_string_lossy().to_string());
                out.push((label, acc.clone()));
            }
        } else {
            out.push(("Root".to_string(), PathBuf::from("/")));
            let mut acc = PathBuf::from("/");
            for comp in self.current.components() {
                if let Component::Normal(os) = comp {
                    acc.push(os);
                    let label = friendly_name(&acc, &self.home, &self.places)
                        .unwrap_or_else(|| os.to_string_lossy().to_string());
                    out.push((label, acc.clone()));
                }
            }
        }
        out
    }

    /* ======================= ВЫДЕЛЕНИЕ ======================= */

    pub(super) fn clear_selection(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }

    pub(super) fn select_only(&mut self, path: &Path) {
        self.selected.clear();
        self.selected.insert(path.to_path_buf());
        self.anchor = Some(path.to_path_buf());
    }

    fn toggle_select(&mut self, path: &Path) {
        if !self.selected.remove(path) {
            self.selected.insert(path.to_path_buf());
        }
        self.anchor = Some(path.to_path_buf());
    }

    fn select_range(&mut self, path: &Path) {
        let Some(anchor) = self.anchor.clone() else {
            self.select_only(path);
            return;
        };
        let pos_a = self.order.iter().position(|&i| self.items[i].path == anchor);
        let pos_b = self.order.iter().position(|&i| self.items[i].path == path);
        match (pos_a, pos_b) {
            (Some(a), Some(b)) => {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                self.selected.clear();
                for &idx in &self.order[lo..=hi] {
                    self.selected.insert(self.items[idx].path.clone());
                }
            }
            _ => self.select_only(path),
        }
    }

    fn selected_items(&self) -> Vec<FileItem> {
        self.order
            .iter()
            .filter(|&&i| self.selected.contains(&self.items[i].path))
            .map(|&i| self.items[i].clone())
            .collect()
    }

    fn is_cut(&self, path: &Path) -> bool {
        self.clipboard.as_ref().map(|c| c.cut && c.paths.iter().any(|p| p == path)).unwrap_or(false)
    }

    fn move_selection(&mut self, delta: isize) {
        let len = self.order.len();
        if len == 0 {
            return;
        }
        let cur = self.order.iter().position(|&i| self.selected.contains(&self.items[i].path));
        let target = match cur {
            Some(p) => (p as isize + delta).clamp(0, len as isize - 1) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    len - 1
                }
            }
        };
        let path = self.items[self.order[target]].path.clone();
        self.select_only(&path);
        self.scroll_to_selected = true;
    }

    fn select_edge(&mut self, end: bool) {
        let len = self.order.len();
        if len == 0 {
            return;
        }
        let idx = if end { len - 1 } else { 0 };
        let path = self.items[self.order[idx]].path.clone();
        self.select_only(&path);
        self.scroll_to_selected = true;
    }

    /* ======================= ПОИСК ======================= */

    fn open_search(&mut self) {
        self.search_open = true;
        self.search_focus = true;
        self.rebuild_order();
    }

    fn close_search(&mut self) {
        self.search_open = false;
        self.search.clear();
        self.search_focus = false;
        self.rebuild_order();
        self.scroll_reset = true;
    }

    fn toggle_search(&mut self) {
        if self.search_open {
            self.close_search();
        } else {
            self.open_search();
        }
    }

    fn toggle_hidden(&mut self) {
        self.prefs.show_hidden = !self.prefs.show_hidden;
        self.save_prefs();
        self.load_current();
        self.scroll_reset = true;
    }

    /* ======================= ФАЙЛОВЫЕ ДЕЙСТВИЯ ======================= */

    fn open_item(&mut self, item: &FileItem, _ctx: &Context) {
        if item.is_dir {
            self.navigate_to(item.path.clone(), true);
        } else if let Err(e) = fs_ops::open_with_system(&item.path) {
            self.toast(e, true);
        }
    }

    fn copy_selection(&mut self, cut: bool) {
        let sel = self.selected_items();
        if sel.is_empty() {
            return;
        }
        let n = sel.len();
        let paths: Vec<PathBuf> = sel.into_iter().map(|i| i.path).collect();
        self.clipboard = Some(Clip { paths, cut });
        let verb = if cut { "Cut" } else { "Copied" };
        self.toast(format!("{}: {}", verb, count_en(n as u64, "item", "items")), false);
    }

    fn paste_into(&mut self, ctx: &Context, dest_override: Option<PathBuf>) {
        if self.busy.is_some() {
            self.toast("Please wait for the current operation", false);
            return;
        }
        let Some(clip) = self.clipboard.clone() else {
            return;
        };
        if clip.paths.is_empty() {
            return;
        }
        let dest = dest_override.unwrap_or_else(|| self.current.clone());
        if !dest.is_dir() {
            self.toast("Destination folder is not available", true);
            return;
        }
        self.busy = Some(if clip.cut { "Moving…" } else { "Copying…" }.to_string());
        let rx = fs_ops::spawn_paste(ctx.clone(), clip.paths, dest, clip.cut);
        self.fs_rx = Some(rx);
    }

    fn trash_selection(&mut self) {
        let sel = self.selected_items();
        if sel.is_empty() {
            return;
        }
        let paths: Vec<PathBuf> = sel.into_iter().map(|i| i.path).collect();
        let (done, errors) = fs_ops::trash_paths(&paths, &self.home);
        if done > 0 {
            let icons_before = self.custom_icons.len();
            self.custom_icons.retain(|p, _| fs::symlink_metadata(p).is_ok());
            if self.custom_icons.len() != icons_before {
                save_custom_icons(&self.custom_icons);
            }
            if let Some(clip) = &mut self.clipboard {
                clip.paths.retain(|p| !paths.contains(p) && fs::symlink_metadata(p).is_ok());
                if clip.paths.is_empty() {
                    self.clipboard = None;
                }
            }
            self.refresh_current();
        }
        if errors.is_empty() {
            self.toast(format!("Moved to Trash: {}", count_en(done as u64, "item", "items")), false);
        } else if done > 0 {
            self.toast(format!("Moved to Trash: {} · errors: {}", done, errors.len()), true);
        } else {
            self.toast(errors.into_iter().next().unwrap_or_else(|| "Could not move to Trash".to_string()), true);
        }
    }

    fn handle_dropped(&mut self, paths: Vec<PathBuf>, ctx: &Context) {
        let files: Vec<PathBuf> = paths.into_iter().filter(|p| fs::symlink_metadata(p).is_ok()).collect();
        if files.is_empty() {
            return;
        }
        if self.busy.is_some() {
            self.toast("Please wait for the current operation", false);
            return;
        }
        self.busy = Some("Copying…".to_string());
        let rx = fs_ops::spawn_paste(ctx.clone(), files, self.current.clone(), false);
        self.fs_rx = Some(rx);
    }

    /* ======================= ДИАЛОГИ ======================= */

    fn fail_prompt(&mut self, mut p: Prompt, error: String) {
        p.error = error;
        self.dialog = Some(Dialog::Prompt(p));
        self.dialog_focus = true;
    }

    pub(super) fn open_new_folder_dialog(&mut self) {
        self.dialog = Some(Dialog::Prompt(overlays::make_prompt(
            PromptKind::NewFolder,
            "New Folder",
            "The folder will be created in the current folder",
            "Folder name",
            "New folder",
            "Create",
        )));
        self.dialog_focus = true;
    }

    pub(super) fn open_new_file_dialog(&mut self) {
        self.dialog = Some(Dialog::Prompt(overlays::make_prompt(
            PromptKind::NewFile,
            "New File",
            "An empty file will be created in the current folder",
            "File name",
            "New file.txt",
            "Create",
        )));
        self.dialog_focus = true;
    }

    pub(super) fn open_rename_dialog(&mut self, path: &Path) {
        if fs_ops::is_protected(path, &self.home) {
            self.toast("This folder cannot be renamed", true);
            return;
        }
        let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let parent_name = path
            .parent()
            .and_then(|p| friendly_name(p, &self.home, &self.places).or_else(|| p.file_name().map(|n| n.to_string_lossy().to_string())))
            .unwrap_or_else(|| "current folder".to_string());
        let hint = format!("New name in “{}”", parent_name);
        self.dialog = Some(Dialog::Prompt(overlays::make_prompt(
            PromptKind::Rename(path.to_path_buf()),
            "Rename",
            &hint,
            "New name",
            &name,
            "Save",
        )));
        self.dialog_focus = true;
    }

    fn open_path_dialog(&mut self) {
        let value = self.current.display().to_string();
        self.dialog = Some(Dialog::Prompt(overlays::make_prompt(
            PromptKind::Path,
            "Go to Folder",
            "Enter a folder or file path — ~ is allowed",
            "Path",
            &value,
            "Go",
        )));
        self.dialog_focus = true;
    }

    pub(super) fn open_tone_dialog(&mut self) {
        self.dialog = Some(Dialog::Tone);
        self.dialog_focus = false;
    }

    pub(super) fn open_settings_dialog(&mut self) {
        self.dialog = Some(Dialog::Settings);
        self.dialog_focus = false;
    }

    pub(super) fn toggle_places_panel(&mut self) {
        self.prefs.places_enabled = !self.prefs.places_enabled;
        self.save_prefs();
    }

    fn custom_icon_tex(&self, path: &Path) -> Option<TextureHandle> {
        self.custom_icons.get(path).and_then(|icon| self.icon_textures.get(icon)).cloned()
    }

    fn apply_icon_file(&mut self, ctx: &Context, target: &Path, icon_file: &Path) -> bool {
        if !self.icon_textures.contains_key(icon_file) {
            match decode_icon(ctx, icon_file) {
                Some(tex) => {
                    self.icon_textures.insert(icon_file.to_path_buf(), tex);
                }
                None => return false,
            }
        }
        self.custom_icons.insert(target.to_path_buf(), icon_file.to_path_buf());
        save_custom_icons(&self.custom_icons);
        true
    }

    fn reopen_properties_for(&mut self, target: &Path) -> bool {
        if let Ok(item) = fs_ops::item_from_path(target) {
            self.open_properties(&item);
            true
        } else {
            self.dialog = None;
            self.toast("This item no longer exists", true);
            false
        }
    }

    pub(super) fn open_icon_picker(&mut self, target: &Path) {
        let start = if self.current.is_dir() { self.current.clone() } else { self.home.clone() };
        self.dialog = Some(Dialog::Picker(picker::PickerDialog::for_icon(start, target.to_path_buf())));
        self.dialog_focus = false;
    }

    fn picker_purpose(&self) -> Option<picker::PickerPurpose> {
        match &self.dialog {
            Some(Dialog::Picker(p)) => Some(p.purpose().clone()),
            _ => None,
        }
    }

    pub(super) fn cancel_picker(&mut self) {
        let purpose = self.picker_purpose();
        self.props_gen.fetch_add(1, Ordering::Relaxed);
        self.dialog = None;
        match purpose {
            Some(picker::PickerPurpose::IconFor(t)) => {
                self.reopen_properties_for(&t);
            }
            Some(picker::PickerPurpose::Portal) => {
                self.exit_after_picker = true;
            }
            None => {}
        }
    }

    pub(super) fn finish_picker_pick(&mut self, ctx: &Context, result: &crate::chooser::PickerResult) {
        let purpose = self.picker_purpose();
        self.props_gen.fetch_add(1, Ordering::Relaxed);
        self.dialog = None;
        match purpose {
            Some(picker::PickerPurpose::IconFor(t)) => {
                let Some(picked) = result.paths.first().cloned() else {
                    self.reopen_properties_for(&t);
                    return;
                };
                let ok = self.apply_icon_file(ctx, &t, &picked);
                if self.reopen_properties_for(&t) && !ok {
                    if let Some(Dialog::Properties(p)) = &mut self.dialog {
                        p.icon_error = "Cannot read this image as an icon".to_string();
                    }
                }
            }
            Some(picker::PickerPurpose::Portal) => {
                use std::io::Write;
                let mut out = std::io::stdout();
                // `ton --pick-file` печатает пути построчно; бэкенд портала
                // получает полный JSON (пути, выбранный фильтр, choices).
                let plain = std::env::args().any(|a| a == "--pick-file" || a == "--portal-pick");
                if plain {
                    for path in &result.paths {
                        let _ = writeln!(out, "{}", path.display());
                    }
                } else if let Ok(text) = serde_json::to_string(result) {
                    let _ = writeln!(out, "{}", text);
                }
                let _ = out.flush();
                self.exit_after_picker = true;
            }
            None => {}
        }
    }

    fn reset_icon_for(&mut self, target: &Path) {
        if self.custom_icons.remove(target).is_some() {
            save_custom_icons(&self.custom_icons);
        }
        if let Some(Dialog::Properties(p)) = &mut self.dialog {
            if p.data.path == target {
                p.icon_error.clear();
            }
        }
    }

    pub(super) fn open_disk_usage_dialog(&mut self, path: &Path, title: &str) {
        let gen = self.disk_gen.fetch_add(1, Ordering::Relaxed) + 1;
        self.props_gen.fetch_add(1, Ordering::Relaxed);
        match fs_ops::list_dir(path, true) {
            Ok(list) => {
                let mut entries: Vec<DiskEntry> = Vec::new();
                let mut pending = 0usize;
                for it in list.items {
                    if it.is_dir && !it.is_symlink {
                        if let Some((key, st)) = self.size_cache.get(&it.path) {
                            if *key == it.mtime_key() {
                                entries.push(DiskEntry { name: it.name, path: it.path, size: st.bytes, done: true, incomplete: st.incomplete });
                                continue;
                            }
                        }
                        pending += 1;
                        let _ = self.scan_jobs.send(ScanJob::Dir { cancel: self.disk_gen.clone(), gen, path: it.path.clone() });
                        entries.push(DiskEntry { name: it.name, path: it.path, size: 0, done: false, incomplete: false });
                    } else {
                        let size = if it.is_dir {
                            fs::symlink_metadata(&it.path).map(|m| m.len()).unwrap_or(0)
                        } else {
                            it.size
                        };
                        entries.push(DiskEntry { name: it.name, path: it.path, size, done: true, incomplete: false });
                    }
                }
                sort_disk_entries(&mut entries);
                self.dialog = Some(Dialog::DiskUsage(DiskUsageDialog {
                    path: path.to_path_buf(),
                    title: title.to_string(),
                    entries,
                    pending,
                    truncated: list.truncated,
                }));
            }
            Err(e) => self.toast(e, true),
        }
    }

    pub(super) fn open_properties(&mut self, item: &FileItem) {
        let path = &item.path;
        let Ok(meta) = fs::metadata(path) else {
            self.toast("Cannot read properties", true);
            return;
        };
        let name = item.name.clone();
        let is_dir = meta.is_dir();
        let mime = mime::mime_for_path(path, is_dir, &name);
        let type_label = mime::db().describe(&mime);
        let data = PropsData {
            path: path.clone(),
            name,
            is_dir,
            size: meta.len(),
            modified: meta_time(meta.modified().ok()),
            created: meta_time(meta.created().ok()),
            accessed: meta_time(meta.accessed().ok()),
            mode: meta.mode() & 0o7777,
            owner: user_name(meta.uid()),
            group: group_name(meta.gid()),
            mime,
            type_label,
            location: path.display().to_string(),
        };
        let perm_bits = data.mode & 0o777;
        let (contents, contents_done) = if is_dir {
            let gen = self.props_gen.fetch_add(1, Ordering::Relaxed) + 1;
            let _ = self.scan_jobs.send(ScanJob::Contents { cancel: self.props_gen.clone(), gen, path: path.clone() });
            (None, false)
        } else {
            (Some(Stats { bytes: data.size, files: 1, ..Stats::default() }), true)
        };
        self.dialog = Some(Dialog::Properties(PropsDialog {
            data,
            tab: PropsTab::General,
            contents,
            contents_done,
            perm_bits,
            perm_error: String::new(),
            icon_error: String::new(),
        }));
        self.dialog_focus = false;
    }

    pub(super) fn apply_permissions(&mut self) {
        if let Some(Dialog::Properties(p)) = &mut self.dialog {
            let new_mode = (p.data.mode & !0o777) | (p.perm_bits & 0o777);
            match fs::set_permissions(&p.data.path, fs::Permissions::from_mode(new_mode)) {
                Ok(()) => {
                    p.data.mode = new_mode & 0o7777;
                    p.perm_error.clear();
                }
                Err(e) => {
                    p.perm_error = fs_ops::friendly_error(&e);
                }
            }
        }
    }

    pub(super) fn submit_prompt(&mut self, _ctx: &Context) {
        let Some(Dialog::Prompt(p)) = self.dialog.take() else {
            return;
        };
        match p.kind.clone() {
            PromptKind::NewFolder => match fs_ops::create_dir(&self.current, &p.value) {
                Ok(path) => {
                    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    self.finish_search_after_create();
                    self.refresh_current();
                    self.selected.clear();
                    self.selected.insert(path.clone());
                    self.anchor = Some(path);
                    self.scroll_to_selected = true;
                    self.toast(format!("Folder “{}” created", name), false);
                }
                Err(e) => self.fail_prompt(p, e),
            },
            PromptKind::NewFile => match fs_ops::create_file(&self.current, &p.value) {
                Ok(path) => {
                    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    self.finish_search_after_create();
                    self.refresh_current();
                    self.selected.clear();
                    self.selected.insert(path.clone());
                    self.anchor = Some(path);
                    self.scroll_to_selected = true;
                    self.toast(format!("File “{}” created", name), false);
                }
                Err(e) => self.fail_prompt(p, e),
            },
            PromptKind::Rename(old) => {
                if fs_ops::is_protected(&old, &self.home) {
                    self.fail_prompt(p, "This folder cannot be renamed".to_string());
                    return;
                }
                match fs_ops::rename_path(&old, &p.value) {
                    Ok(new_path) => {
                        let name = new_path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                        if let Some(icon) = self.custom_icons.remove(&old) {
                            self.custom_icons.insert(new_path.clone(), icon);
                            save_custom_icons(&self.custom_icons);
                        }
                        self.refresh_current();
                        self.selected.clear();
                        self.selected.insert(new_path.clone());
                        self.anchor = Some(new_path);
                        self.scroll_to_selected = true;
                        self.toast(format!("Renamed to “{}”", name), false);
                    }
                    Err(e) => self.fail_prompt(p, e),
                }
            }
            PromptKind::Path => {
                let raw = p.value.trim().to_string();
                if raw.is_empty() {
                    self.fail_prompt(p, "Enter a path".to_string());
                    return;
                }
                let expanded = if raw == "~" {
                    self.home.clone()
                } else if let Some(rest) = raw.strip_prefix("~/") {
                    self.home.join(rest)
                } else if let Some(rest) = raw.strip_prefix("$HOME/") {
                    self.home.join(rest)
                } else {
                    let path = PathBuf::from(&raw);
                    if path.is_absolute() {
                        path
                    } else {
                        self.current.join(path)
                    }
                };
                match fs::canonicalize(&expanded) {
                    Ok(target) if target.is_dir() => self.navigate_to(target, true),
                    Ok(target) if target.is_file() => {
                        let parent = target.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| self.current.clone());
                        let file_path = target.clone();
                        self.navigate_to(parent, true);
                        if self.items.iter().any(|i| i.path == file_path) {
                            self.select_only(&file_path);
                            self.scroll_to_selected = true;
                        }
                    }
                    _ => self.fail_prompt(p, "Folder or file not found".to_string()),
                }
            }
        }
    }

    fn finish_search_after_create(&mut self) {
        if self.search_open || !self.search.is_empty() {
            self.search_open = false;
            self.search.clear();
            self.search_focus = false;
        }
    }

    /* ======================= КЛАВИАТУРА ======================= */

    fn handle_shortcuts(&mut self, ctx: &Context) {
        if self.dialog.is_some() {
            return;
        }
        if !self.prefs.shortcuts_enabled {
            return;
        }
        let (ctrl, shift, alt) = ctx.input(|i| (i.modifiers.ctrl || i.modifiers.command, i.modifiers.shift, i.modifiers.alt));
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));

        if pressed(Key::Escape) {
            if self.search_open {
                self.close_search();
            } else if !self.selected.is_empty() {
                self.clear_selection();
            }
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }

        if ctrl && pressed(Key::Q) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if ctrl && pressed(Key::L) {
            self.open_path_dialog();
            return;
        }
        if (ctrl && pressed(Key::F)) || (!ctrl && !alt && pressed(Key::Slash)) {
            self.open_search();
            return;
        }
        if ctrl && shift && pressed(Key::N) {
            self.open_new_folder_dialog();
            return;
        }
        if ctrl && alt && pressed(Key::N) {
            self.open_new_file_dialog();
            return;
        }
        if pressed(Key::F5) {
            self.size_cache.clear();
            self.refresh_current();
            self.toast("Refreshed", false);
            return;
        }
        if pressed(Key::F9) {
            self.toggle_places_panel();
            return;
        }
        if alt && pressed(Key::Enter) {
            let sel = self.selected_items();
            if let Some(first) = sel.first() {
                let item = first.clone();
                self.open_properties(&item);
            }
            return;
        }
        if pressed(Key::F2) {
            let sel = self.selected_items();
            if sel.len() == 1 {
                let path = sel[0].path.clone();
                self.open_rename_dialog(&path);
            }
            return;
        }
        if pressed(Key::Delete) {
            self.trash_selection();
            return;
        }
        if pressed(Key::Enter) {
            let sel = self.selected_items();
            if let Some(first) = sel.first() {
                let item = first.clone();
                self.open_item(&item, ctx);
            }
            return;
        }
        if ctrl && pressed(Key::A) {
            let paths: Vec<PathBuf> = self.order.iter().map(|&i| self.items[i].path.clone()).collect();
            self.selected = paths.into_iter().collect();
            self.anchor = None;
            return;
        }
        if ctrl && pressed(Key::C) {
            self.copy_selection(false);
            return;
        }
        if ctrl && pressed(Key::X) {
            self.copy_selection(true);
            return;
        }
        if ctrl && pressed(Key::V) {
            self.paste_into(ctx, None);
            return;
        }
        if ctrl && pressed(Key::H) {
            self.toggle_hidden();
            return;
        }
        if alt && pressed(Key::ArrowLeft) {
            self.go_history(-1);
            return;
        }
        if alt && pressed(Key::ArrowRight) {
            self.go_history(1);
            return;
        }
        if (alt && pressed(Key::ArrowUp)) || (!ctrl && !alt && pressed(Key::Backspace)) {
            self.go_up();
            return;
        }
        if ctrl || alt {
            return;
        }
        if pressed(Key::ArrowUp) {
            self.move_selection(-1);
        } else if pressed(Key::ArrowDown) {
            self.move_selection(1);
        } else if pressed(Key::Home) {
            self.select_edge(false);
        } else if pressed(Key::End) {
            self.select_edge(true);
        } else if pressed(Key::ArrowRight) {
            let sel = self.selected_items();
            if let Some(first) = sel.first() {
                if first.is_dir {
                    let item = first.clone();
                    self.open_item(&item, ctx);
                }
            }
        } else if pressed(Key::ArrowLeft) {
            self.go_up();
        }
    }

    /* ======================= ФОН ======================= */

    fn load_wallpaper_textures(&mut self, ctx: &Context, snap: &mut ImageSnap) {
        self.wallpaper_tex = snap
            .thumb
            .take()
            .map(|img| ctx.load_texture(format!("ton_wallpaper_{}", fresh_id()), img, TextureOptions::LINEAR));
        self.wallpaper_backdrop = snap
            .backdrop
            .take()
            .map(|img| ctx.load_texture(format!("ton_wallpaper_bg_{}", fresh_id()), img, TextureOptions::LINEAR));
    }

    fn poll_background(&mut self, ctx: &Context) {
        // --- Обои ---
        while let Ok(msg) = self.wallpaper_rx.try_recv() {
            match msg {
                WallpaperMsg::Found(mut snap) => {
                    let old_tone = self.wallpaper.as_ref().map(|w| w.tone);
                    let was_checked = self.wallpaper_checked;
                    // Если снимок из кэша уже дал те же самые текстуры, не
                    // перезагружаем их повторно после фонового анализа.
                    let same_ready = self
                        .wallpaper
                        .as_ref()
                        .map(|w| w.key == snap.key && self.wallpaper_tex.is_some() && self.wallpaper_backdrop.is_some())
                        .unwrap_or(false);
                    if same_ready {
                        snap.thumb = None;
                        snap.backdrop = None;
                    } else {
                        self.load_wallpaper_textures(ctx, &mut snap);
                    }
                    let changed = old_tone
                        .map(|t| {
                            (t.accent_hue - snap.tone.accent_hue).abs() > 1.5
                                || (t.base_hue - snap.tone.base_hue).abs() > 1.5
                                || (t.accent_sat - snap.tone.accent_sat).abs() > 0.025
                                || (t.base_sat - snap.tone.base_sat).abs() > 0.025
                                || t.is_dark != snap.tone.is_dark
                        })
                        .unwrap_or(false);
                    self.wallpaper = Some(snap);
                    self.wallpaper_missing = false;
                    self.wallpaper_error = None;
                    self.wallpaper_checked = true;
                    if self.wallpaper_refresh_pending {
                        self.wallpaper_refresh_pending = false;
                        self.toast("Wallpaper tone refreshed", false);
                    } else if was_checked && changed && self.prefs.sync {
                        self.toast("Wallpaper changed — tone updated", false);
                    }
                }
                WallpaperMsg::NotFound => {
                    let had = self.wallpaper.is_some();
                    let was_checked = self.wallpaper_checked;
                    self.wallpaper = None;
                    self.wallpaper_tex = None;
                    self.wallpaper_backdrop = None;
                    self.wallpaper_missing = true;
                    self.wallpaper_error = None;
                    self.wallpaper_checked = true;
                    if self.wallpaper_refresh_pending {
                        self.wallpaper_refresh_pending = false;
                        self.toast("No wallpaper found", true);
                    } else if was_checked && had && self.prefs.sync {
                        self.toast("Wallpaper not found — using a preset tone", false);
                    }
                }
                WallpaperMsg::Error(path, err) => {
                    let had = self.wallpaper.is_some();
                    let was_checked = self.wallpaper_checked;
                    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    self.wallpaper = None;
                    self.wallpaper_tex = None;
                    self.wallpaper_backdrop = None;
                    self.wallpaper_missing = false;
                    self.wallpaper_error = Some(err);
                    self.wallpaper_checked = true;
                    if self.wallpaper_refresh_pending {
                        self.wallpaper_refresh_pending = false;
                        self.toast(format!("Cannot read wallpaper “{}”", name), true);
                    } else if was_checked && had && self.prefs.sync {
                        self.toast("Cannot read the new wallpaper — using a preset tone", true);
                    }
                }
            }
        }

        // --- Сканер: размеры папок и содержимое Properties ---
        while let Ok(msg) = self.scan_msgs.try_recv() {
            match msg {
                ScanMsg::Dir { gen, path, stats } => {
                    if gen == self.disk_gen.load(Ordering::Relaxed) {
                        if let Some(Dialog::DiskUsage(d)) = &mut self.dialog {
                            if let Some(e) = d.entries.iter_mut().find(|e| e.path == path) {
                                e.size = stats.bytes;
                                e.done = true;
                                e.incomplete = stats.incomplete;
                            }
                            d.pending = d.pending.saturating_sub(1);
                            sort_disk_entries(&mut d.entries);
                        }
                        continue;
                    }
                    if gen != self.dir_gen.load(Ordering::Relaxed) {
                        continue;
                    }
                    self.size_pending.remove(&path);
                    self.size_ready.insert(path.clone(), stats);
                    let mut found_key = None;
                    if let Some(i) = self.items.iter().position(|it| it.path == path) {
                        self.items[i].size = stats.bytes;
                        found_key = Some((self.items[i].mtime_key(), stats));
                    }
                    if let Some((key, stats)) = found_key {
                        self.size_cache.insert(path, (key, stats));
                    }
                    if self.prefs.sort_key == SortKey::Size {
                        self.resort();
                    }
                }
                ScanMsg::Contents { gen, path, stats, done } => {
                    if gen != self.props_gen.load(Ordering::Relaxed) {
                        continue;
                    }
                    if let Some(Dialog::Properties(p)) = &mut self.dialog {
                        if p.data.path == path {
                            p.contents = Some(stats);
                            p.contents_done = done;
                        }
                    }
                }
            }
        }

        // --- MIME для файлов без расширения ---
        while let Ok(msg) = self.mime_rx.try_recv() {
            self.mime_pending.remove(&msg.path);
            self.mime_over.insert(msg.path, msg.mime);
            if self.prefs.sort_key == SortKey::Type {
                self.resort();
            }
        }

        // --- Копирование/перемещение ---
        let fs_res = match &self.fs_rx {
            Some(rx) => match rx.try_recv() {
                Ok(m) => Some(Ok(m)),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => Some(Err(())),
            },
            None => None,
        };
        if let Some(res) = fs_res {
            self.fs_rx = None;
            self.busy = None;
            match res {
                Ok(FsMsg::Paste { cut, done, errors }) => {
                    if cut && done > 0 {
                        if let Some(clip) = &mut self.clipboard {
                            clip.paths.retain(|p| fs::symlink_metadata(p).is_ok());
                            if clip.paths.is_empty() {
                                self.clipboard = None;
                            }
                        }
                    }
                    if done > 0 {
                        if cut {
                            let before = self.custom_icons.len();
                            self.custom_icons.retain(|p, _| fs::symlink_metadata(p).is_ok());
                            if self.custom_icons.len() != before {
                                save_custom_icons(&self.custom_icons);
                            }
                        }
                        self.refresh_current();
                    }
                    let verb = if cut { "Moved" } else { "Copied" };
                    if errors.is_empty() {
                        self.toast(format!("{}: {}", verb, count_en(done as u64, "item", "items")), false);
                    } else if done > 0 {
                        self.toast(format!("{}: {} · errors: {}", verb, done, errors.len()), true);
                    } else {
                        self.toast(errors.into_iter().next().unwrap_or_else(|| "Operation failed".to_string()), true);
                    }
                }
                Err(()) => self.toast("Background operation was interrupted", true),
            }
        }

        if let Some(t) = &self.toast {
            if t.born.elapsed().as_secs_f32() > 3.0 {
                self.toast = None;
            }
        }
    }


}

/// Небольшие обёртки, чтобы дочерние модули отрисовки не зависели от приватных методов.
impl TonApp {
    pub(super) fn rebuild_order_public(&mut self) {
        self.rebuild_order();
    }
    pub(super) fn resort_public(&mut self) {
        self.resort();
    }
    pub(super) fn save_prefs_public(&self) {
        self.save_prefs();
    }
    pub(super) fn scroll_reset_public(&mut self) {
        self.scroll_reset = true;
    }
    pub(super) fn is_cut_public(&self, path: &Path) -> bool {
        self.is_cut(path)
    }
    pub(super) fn select_only_public(&mut self, path: &Path) {
        self.select_only(path);
    }
    pub(super) fn toggle_select_public(&mut self, path: &Path) {
        self.toggle_select(path);
    }
    pub(super) fn select_range_public(&mut self, path: &Path) {
        self.select_range(path);
    }
    pub(super) fn close_search_public(&mut self) {
        self.close_search();
    }
    pub(super) fn navigate_public(&mut self, path: PathBuf) {
        self.navigate_to(path, true);
    }
    pub(super) fn navigate_to_public(&mut self, path: PathBuf) {
        self.navigate_to(path, true);
    }
    pub(super) fn open_item_public(&mut self, item: &FileItem, ctx: &Context) {
        self.open_item(item, ctx);
    }
    pub(super) fn rename_public(&mut self, path: &Path) {
        self.open_rename_dialog(path);
    }
    pub(super) fn copy_selection_public(&mut self, cut: bool) {
        self.copy_selection(cut);
    }
    pub(super) fn paste_into_public(&mut self, ctx: &Context, dest: Option<PathBuf>) {
        self.paste_into(ctx, dest);
    }
    pub(super) fn trash_selection_public(&mut self) {
        self.trash_selection();
    }
    pub(super) fn open_properties_public(&mut self, item: &FileItem) {
        self.open_properties(item);
    }
    pub(super) fn toggle_hidden_public(&mut self) {
        self.toggle_hidden();
    }
    pub(super) fn refresh_with_rescan(&mut self) {
        self.size_cache.clear();
        self.refresh_current();
        self.toast("Refreshed", false);
    }
    pub(super) fn toast_public(&mut self, text: impl Into<String>, error: bool) {
        self.toast(text, error);
    }
    pub(super) fn custom_icon_tex_public(&self, path: &Path) -> Option<TextureHandle> {
        self.custom_icon_tex(path)
    }
    pub(super) fn reset_icon_public(&mut self, target: &Path) {
        self.reset_icon_for(target);
    }
    pub(super) fn has_custom_icon_public(&self, target: &Path) -> bool {
        self.custom_icons.contains_key(target)
    }
}

fn fresh_id() -> u64 {
    use std::sync::atomic::AtomicU64;
    static N: AtomicU64 = AtomicU64::new(1);
    N.fetch_add(1, Ordering::Relaxed)
}

fn meta_time(t: Option<SystemTime>) -> f64 {
    t.and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

fn user_name(uid: u32) -> String {
    fs::read_to_string("/etc/passwd")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let mut p = line.split(':');
                let name = p.next()?;
                let _ = p.next()?;
                let id: u32 = p.next()?.parse().ok()?;
                (id == uid).then(|| name.to_string())
            })
        })
        .unwrap_or_else(|| uid.to_string())
}

fn group_name(gid: u32) -> String {
    fs::read_to_string("/etc/group")
        .ok()
        .and_then(|text| {
            text.lines().find_map(|line| {
                let mut p = line.split(':');
                let name = p.next()?;
                let _ = p.next()?;
                let id: u32 = p.next()?.parse().ok()?;
                (id == gid).then(|| name.to_string())
            })
        })
        .unwrap_or_else(|| gid.to_string())
}

fn sort_disk_entries(entries: &mut [DiskEntry]) {
    entries.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
}

fn custom_icons_path() -> PathBuf {
    fs_ops::config_dir().join("icons.json")
}

fn load_custom_icons() -> HashMap<PathBuf, PathBuf> {
    let mut out = HashMap::new();
    let Ok(text) = fs::read_to_string(custom_icons_path()) else {
        return out;
    };
    let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&text) else {
        return out;
    };
    for (target, icon) in map {
        let icon = PathBuf::from(icon);
        if icon.is_file() {
            out.insert(PathBuf::from(target), icon);
        }
    }
    out
}

fn save_custom_icons(icons: &HashMap<PathBuf, PathBuf>) {
    let dir = fs_ops::config_dir();
    let _ = fs::create_dir_all(&dir);
    let map: HashMap<String, String> = icons
        .iter()
        .map(|(k, v)| (k.display().to_string(), v.display().to_string()))
        .collect();
    if let Ok(text) = serde_json::to_string_pretty(&map) {
        let tmp = dir.join("icons.json.tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(tmp, custom_icons_path());
        }
    }
}

fn decode_icon(ctx: &Context, path: &Path) -> Option<TextureHandle> {
    if !path.is_file() {
        return None;
    }
    let reader = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let img = reader.decode().ok()?;
    let small = img.thumbnail(128, 128).to_rgba8();
    let (w, h) = small.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    let ci = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], small.as_raw());
    Some(ctx.load_texture(format!("ton_custom_icon_{}", fresh_id()), ci, TextureOptions::LINEAR))
}

fn resolve_start(raw: &str, home: &Path) -> Option<PathBuf> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let expanded = if let Some(rest) = raw.strip_prefix("~/") {
        home.join(rest)
    } else if raw == "~" {
        home.to_path_buf()
    } else {
        PathBuf::from(raw)
    };
    let p = fs::canonicalize(&expanded).ok()?;
    if p.is_dir() {
        return Some(p);
    }
    if p.is_file() {
        return p.parent().filter(|parent| parent.is_dir()).map(|parent| parent.to_path_buf());
    }
    None
}

fn initial_dir(home: &Path) -> PathBuf {
    let fallback = fs::canonicalize(home).unwrap_or_else(|_| PathBuf::from("/"));
    if let Ok(raw) = std::env::var("TON_START_DIR") {
        if let Some(p) = resolve_start(&raw, home) {
            return p;
        }
    }
    if let Some(arg) = std::env::args().nth(1) {
        if let Some(p) = resolve_start(&arg, home) {
            return p;
        }
    }
    fallback
}

impl eframe::App for TonApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.poll_background(ctx);
        self.handle_shortcuts(ctx);

        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !dropped.is_empty() && self.dialog.is_none() {
            self.handle_dropped(dropped, ctx);
        }

        let theme = self.resolve_theme();
        ctx.set_style(theme::style_for(&theme));

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(theme.bg))
            .show(ctx, |ui| self.draw_main(ui, ctx, &theme));

        let theme = self.resolve_theme();
        self.draw_dialog_layer(ctx, &theme);
        self.draw_toast(ctx, &theme);

        if self.exit_after_picker {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        let wait = if self.toast.is_some() { 80 } else { 380 };
        ctx.request_repaint_after(Duration::from_millis(wait));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_entries_are_sorted_by_size_then_name() {
        let mk = |name: &str, size: u64| DiskEntry { name: name.to_string(), path: PathBuf::from(name), size, done: true, incomplete: false };
        let mut entries = vec![mk("small", 10), mk("big", 1000), mk("alpha", 10), mk("beta", 10)];
        sort_disk_entries(&mut entries);
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, vec!["big", "alpha", "beta", "small"]);
    }

    #[test]
    fn custom_icons_store_uses_config_dir() {
        assert!(custom_icons_path().ends_with("ton/icons.json"));
    }
}
