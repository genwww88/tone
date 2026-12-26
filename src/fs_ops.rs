// Файловые операции «Тона»: чтение папок, сортировка, создание, переименование,
// копирование/перемещение, корзина freedesktop и запуск системных приложений.

use crate::model::*;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::UNIX_EPOCH;

pub const MAX_ITEMS: usize = 6000;

/* ---------- Настройки ---------- */

pub fn config_dir() -> PathBuf {
    dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("ton")
}

pub fn load_prefs() -> Prefs {
    let path = config_dir().join("prefs.json");
    match fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str::<Prefs>(&text).unwrap_or_default(),
        Err(_) => Prefs::default(),
    }
}

pub fn save_prefs(prefs: &Prefs) {
    let dir = config_dir();
    let _ = fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string_pretty(prefs) {
        let tmp = dir.join("prefs.json.tmp");
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(tmp, dir.join("prefs.json"));
        }
    }
}

/* ---------- Чтение папок ---------- */

pub struct DirListing {
    pub items: Vec<FileItem>,
    pub hidden_count: usize,
    pub truncated: bool,
}

fn mtime_of(meta: &fs::Metadata) -> f64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn item_from_path(path: &Path) -> io::Result<FileItem> {
    let lmeta = fs::symlink_metadata(path)?;
    let is_symlink = lmeta.file_type().is_symlink();
    let is_dir = path.is_dir();
    let meta = if is_symlink { fs::metadata(path).unwrap_or(lmeta) } else { lmeta };
    let name = if path == Path::new("/") {
        "/".to_string()
    } else {
        path.file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| path.to_string_lossy().to_string())
    };
    let ext = if is_dir { String::new() } else { ext_of(&name) };
    Ok(FileItem {
        path: path.to_path_buf(),
        is_dir,
        is_symlink,
        size: if is_dir { 0 } else { meta.len() },
        mtime: mtime_of(&meta),
        ext,
        name,
    })
}

pub fn friendly_error(e: &io::Error) -> String {
    match e.kind() {
        io::ErrorKind::PermissionDenied => "Permission denied".to_string(),
        io::ErrorKind::NotFound => "File or folder not found".to_string(),
        io::ErrorKind::AlreadyExists => "Already exists".to_string(),
        io::ErrorKind::StorageFull => "Not enough free space".to_string(),
        _ => e.to_string(),
    }
}

pub fn list_dir(path: &Path, show_hidden: bool) -> Result<DirListing, String> {
    let meta = fs::metadata(path).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => "Permission denied".to_string(),
        io::ErrorKind::NotFound => "Folder not found".to_string(),
        _ => friendly_error(&e),
    })?;
    if !meta.is_dir() {
        return Err("Not a folder".to_string());
    }
    let rd = fs::read_dir(path).map_err(|e| match e.kind() {
        io::ErrorKind::PermissionDenied => "Permission denied".to_string(),
        _ => friendly_error(&e),
    })?;
    let mut items = Vec::new();
    let mut hidden_count = 0usize;
    let mut truncated = false;
    for ent in rd.flatten() {
        let p = ent.path();
        let name = ent.file_name().to_string_lossy().to_string();
        let hidden = name.starts_with('.');
        if hidden {
            hidden_count += 1;
        }
        if hidden && !show_hidden {
            continue;
        }
        if items.len() >= MAX_ITEMS {
            truncated = true;
            break;
        }
        if let Ok(it) = item_from_path(&p) {
            items.push(it);
        }
    }
    Ok(DirListing { items, hidden_count, truncated })
}

/* ---------- Сортировка ---------- */

fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let a = a.to_lowercase();
    let b = b.to_lowercase();
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    let (mut i, mut j) = (0usize, 0usize);
    while i < ab.len() && j < bb.len() {
        let ca = ab[i];
        let cb = bb[j];
        if ca.is_ascii_digit() && cb.is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < ab.len() && ab[i].is_ascii_digit() {
                i += 1;
            }
            while j < bb.len() && bb[j].is_ascii_digit() {
                j += 1;
            }
            let na = a[si..i].trim_start_matches('0');
            let nb = b[sj..j].trim_start_matches('0');
            let ord = na.len().cmp(&nb.len()).then_with(|| na.cmp(nb)).then_with(|| (i - si).cmp(&(j - sj)));
            if ord != Ordering::Equal {
                return ord;
            }
        } else {
            if ca != cb {
                return ca.cmp(&cb);
            }
            i += 1;
            j += 1;
        }
    }
    i.cmp(&j)
}

/// Папки всегда выше файлов; внутри групп — по выбранному ключу.
pub fn sort_items(items: &mut [FileItem], key: SortKey, asc: bool) {
    items.sort_by(|a, b| {
        let dir_ord = b.is_dir.cmp(&a.is_dir);
        if dir_ord != std::cmp::Ordering::Equal {
            return dir_ord;
        }
        let ord = match key {
            SortKey::Name => natural_cmp(&a.name, &b.name),
            SortKey::Type => a.ext.cmp(&b.ext).then_with(|| natural_cmp(&a.name, &b.name)),
            SortKey::Size => a.size.cmp(&b.size),
            SortKey::Modified => a.mtime.partial_cmp(&b.mtime).unwrap_or(std::cmp::Ordering::Equal),
        };
        let ord = if asc { ord } else { ord.reverse() };
        if ord != std::cmp::Ordering::Equal {
            ord
        } else {
            natural_cmp(&a.name, &b.name)
        }
    });
}

/* ---------- Имена и проверки ---------- */

pub fn validate_name(raw: &str) -> Result<String, String> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Name cannot be empty".to_string());
    }
    if name == "." || name == ".." {
        return Err("This name is not allowed".to_string());
    }
    if name.contains('/') || name.contains('\0') {
        return Err("Name cannot contain /".to_string());
    }
    if name.len() > 255 {
        return Err("Name is too long".to_string());
    }
    Ok(name.to_string())
}

pub fn is_protected(path: &Path, home: &Path) -> bool {
    path == Path::new("/") || path == home || home.starts_with(path)
}

fn exists_no_follow(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

pub fn create_dir(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let name = validate_name(name)?;
    let dest = parent.join(&name);
    if exists_no_follow(&dest) {
        return Err("A file or folder with this name already exists".to_string());
    }
    fs::create_dir(&dest).map_err(|e| friendly_error(&e))?;
    Ok(dest)
}

pub fn create_file(parent: &Path, name: &str) -> Result<PathBuf, String> {
    let name = validate_name(name)?;
    let dest = parent.join(&name);
    if exists_no_follow(&dest) {
        return Err("A file or folder with this name already exists".to_string());
    }
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&dest)
        .map_err(|e| friendly_error(&e))?;
    Ok(dest)
}

pub fn rename_path(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let new_name = validate_name(new_name)?;
    let parent = path.parent().ok_or_else(|| "This folder cannot be renamed".to_string())?;
    if path.file_name().map(|n| n.to_string_lossy() == new_name.as_str()).unwrap_or(false) {
        return Ok(path.to_path_buf());
    }
    let dest = parent.join(&new_name);
    if exists_no_follow(&dest) {
        return Err("This name is already taken".to_string());
    }
    fs::rename(path, &dest).map_err(|e| friendly_error(&e))?;
    Ok(dest)
}

/* ---------- Копирование и перемещение ---------- */

fn is_cross_device(e: &io::Error) -> bool {
    e.raw_os_error() == Some(libc::EXDEV)
}

fn remove_any(path: &Path) {
    if let Ok(m) = fs::symlink_metadata(path) {
        if m.is_dir() {
            let _ = fs::remove_dir_all(path);
        } else {
            let _ = fs::remove_file(path);
        }
    }
}

fn copy_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    let ft = meta.file_type();
    if ft.is_symlink() {
        let target = fs::read_link(src)?;
        std::os::unix::fs::symlink(target, dst)?;
    } else if ft.is_dir() {
        fs::create_dir(dst)?;
        for ent in fs::read_dir(src)? {
            let ent = ent?;
            copy_recursive(&ent.path(), &dst.join(ent.file_name()))?;
        }
        let _ = fs::set_permissions(dst, fs::Permissions::from_mode(meta.permissions().mode()));
    } else {
        fs::copy(src, dst)?;
    }
    Ok(())
}

fn move_path(src: &Path, dst: &Path) -> io::Result<()> {
    match fs::rename(src, dst) {
        Ok(()) => Ok(()),
        Err(e) if is_cross_device(&e) => {
            copy_recursive(src, dst)?;
            let meta = fs::symlink_metadata(src)?;
            if meta.is_dir() {
                fs::remove_dir_all(src)?;
            } else {
                fs::remove_file(src)?;
            }
            Ok(())
        }
        Err(e) => Err(e),
    }
}

fn split_name(name: &str) -> (String, String) {
    match name.rfind('.') {
        Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()),
        _ => (name.to_string(), String::new()),
    }
}

fn numbered_name(base: &str, n: usize) -> String {
    let (stem, ext) = split_name(base);
    format!("{} {}{}", stem, n, ext)
}

fn unique_dest(dest_dir: &Path, name: &str, copy_style: bool) -> PathBuf {
    let first = dest_dir.join(name);
    if !exists_no_follow(&first) {
        return first;
    }
    let (stem, ext) = split_name(name);
    let mut n = 1usize;
    loop {
        let label = if copy_style {
            if n == 1 {
                " (copy)".to_string()
            } else {
                format!(" (copy {})", n)
            }
        } else {
            format!(" {}", n + 1)
        };
        let candidate = dest_dir.join(format!("{}{}{}", stem, label, ext));
        if !exists_no_follow(&candidate) {
            return candidate;
        }
        n += 1;
        if n > 9999 {
            return candidate;
        }
    }
}

pub struct PasteOutcome {
    pub done: usize,
    pub errors: Vec<String>,
}

/// Вставить файлы в `dest_dir`. Конфликты имён не затирают существующие файлы.
pub fn paste_paths(sources: &[PathBuf], dest_dir: &Path, cut: bool) -> PasteOutcome {
    let mut done = 0usize;
    let mut errors = Vec::new();
    let dest_canon = fs::canonicalize(dest_dir).unwrap_or_else(|_| dest_dir.to_path_buf());
    for src in sources {
        if !exists_no_follow(src) {
            errors.push(format!("{} — not found", src.display()));
            continue;
        }
        let Some(name) = src.file_name().map(|s| s.to_string_lossy().to_string()) else {
            errors.push(format!("{} — cannot paste", src.display()));
            continue;
        };
        let src_is_dir = fs::symlink_metadata(src).map(|m| m.is_dir()).unwrap_or(false);
        let src_canon = fs::canonicalize(src).unwrap_or_else(|_| src.clone());
        if src_is_dir && (dest_canon == src_canon || dest_canon.starts_with(&src_canon)) {
            errors.push(format!("{} — cannot paste a folder into itself", name));
            continue;
        }
        if cut && src.parent().map(|p| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())) == Some(dest_canon.clone()) {
            continue;
        }
        let dest = unique_dest(dest_dir, &name, true);
        let result = if cut { move_path(src, &dest) } else { copy_recursive(src, &dest) };
        match result {
            Ok(()) => done += 1,
            Err(e) => {
                if exists_no_follow(&dest) {
                    remove_any(&dest);
                }
                errors.push(format!("{} — {}", name, friendly_error(&e)));
            }
        }
    }
    PasteOutcome { done, errors }
}

#[derive(Debug)]
pub enum FsMsg {
    Paste { cut: bool, done: usize, errors: Vec<String> },
}

pub fn spawn_paste(ctx: eframe::egui::Context, sources: Vec<PathBuf>, dest_dir: PathBuf, cut: bool) -> Receiver<FsMsg> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let out = paste_paths(&sources, &dest_dir, cut);
        let _ = tx.send(FsMsg::Paste { cut, done: out.done, errors: out.errors });
        ctx.request_repaint();
    });
    rx
}

/* ---------- Корзина freedesktop ---------- */

fn trash_root() -> PathBuf {
    dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Trash")
}

fn percent_encode_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut out = String::with_capacity(raw.len() + 16);
    for b in raw.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(*b as char),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn deletion_stamp() -> String {
    chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

pub fn trash_paths(paths: &[PathBuf], home: &Path) -> (usize, Vec<String>) {
    let files_dir = trash_root().join("files");
    let info_dir = trash_root().join("info");
    if let Err(e) = fs::create_dir_all(&files_dir).and_then(|_| fs::create_dir_all(&info_dir)) {
        return (0, vec![format!("Cannot open Trash: {}", friendly_error(&e))]);
    }
    let mut done = 0usize;
    let mut errors = Vec::new();
    for src in paths {
        if is_protected(src, home) {
            errors.push(format!("{} — protected folder", src.display()));
            continue;
        }
        if !exists_no_follow(src) {
            errors.push(format!("{} — no longer exists", src.display()));
            continue;
        }
        let Some(base) = src.file_name().map(|s| s.to_string_lossy().to_string()) else {
            errors.push(format!("{} — cannot move to Trash", src.display()));
            continue;
        };
        let mut candidate = base.clone();
        let mut n = 2usize;
        while exists_no_follow(&files_dir.join(&candidate)) || info_dir.join(format!("{}.trashinfo", candidate)).exists() {
            candidate = numbered_name(&base, n);
            n += 1;
        }
        let info_path = info_dir.join(format!("{}.trashinfo", candidate));
        let info = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", percent_encode_path(src), deletion_stamp());
        if let Err(e) = fs::write(&info_path, info) {
            errors.push(format!("{} — {}", base, friendly_error(&e)));
            continue;
        }
        match move_path(src, &files_dir.join(&candidate)) {
            Ok(()) => done += 1,
            Err(e) => {
                let _ = fs::remove_file(&info_path);
                errors.push(format!("{} — {}", base, friendly_error(&e)));
            }
        }
    }
    (done, errors)
}

/* ---------- Системные приложения ---------- */

pub fn open_with_system(path: &Path) -> Result<(), String> {
    if std::env::var("TON_NO_OPEN").ok().as_deref() == Some("1") {
        return Ok(());
    }
    Command::new("xdg-open")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Cannot open: {}", e))
}

fn run_image_dialog() -> Result<Option<PathBuf>, String> {
    let zenity = Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Choose an icon image",
            "--file-filter=Images | *.png *.jpg *.jpeg *.webp *.ico *.bmp *.gif",
            "--file-filter=All files | *",
        ])
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .output();
    match zenity {
        Ok(out) => {
            if !out.status.success() {
                return Ok(None);
            }
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Ok(if s.is_empty() { None } else { Some(PathBuf::from(s)) });
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e.to_string()),
    }
    let kdialog = Command::new("kdialog")
        .args(["--getopenfilename", ".", "Images (*.png *.jpg *.jpeg *.webp *.ico *.bmp *.gif)"])
        .stderr(Stdio::null())
        .stdin(Stdio::null())
        .output();
    match kdialog {
        Ok(out) => {
            if !out.status.success() {
                return Ok(None);
            }
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(if s.is_empty() { None } else { Some(PathBuf::from(s)) })
        }
        Err(_) => Err("zenity or kdialog is required to choose an icon".to_string()),
    }
}

/// Диалог выбора картинки для иконки (в фоне).
pub fn spawn_pick_icon(ctx: eframe::egui::Context) -> Receiver<Result<Option<PathBuf>, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = run_image_dialog();
        let _ = tx.send(res);
        ctx.request_repaint();
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static N: AtomicU32 = AtomicU32::new(1);

    fn tmp_dir(tag: &str) -> PathBuf {
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("ton-test-{}-{}-{}", std::process::id(), tag, n));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn item(name: &str, is_dir: bool, size: u64, ext: &str) -> FileItem {
        FileItem { name: name.into(), path: PathBuf::from(name), is_dir, is_symlink: false, size, mtime: size as f64, ext: ext.into() }
    }

    #[test]
    fn natural_sort_orders_numbers_and_groups_folders_first() {
        let mut items = vec![
            item("file10.txt", false, 10, "txt"),
            item("folder", true, 0, ""),
            item("file2.txt", false, 2, "txt"),
            item("File1.txt", false, 1, "txt"),
            item("file02.txt", false, 22, "txt"),
        ];
        sort_items(&mut items, SortKey::Name, true);
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["folder", "File1.txt", "file2.txt", "file02.txt", "file10.txt"]);
        sort_items(&mut items, SortKey::Size, false);
        let names: Vec<&str> = items.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["folder", "file02.txt", "file10.txt", "file2.txt", "File1.txt"]);
    }

    #[test]
    fn names_are_validated() {
        assert_eq!(validate_name("  Report  ").unwrap(), "Report");
        assert!(validate_name("").is_err());
        assert!(validate_name("a/b").is_err());
        assert!(validate_name("..").is_err());
    }

    #[test]
    fn copy_paste_never_overwrites() {
        let root = tmp_dir("copy");
        let src_dir = root.join("src");
        let dst_dir = root.join("dst");
        fs::create_dir_all(src_dir.join("sub")).unwrap();
        fs::create_dir_all(&dst_dir).unwrap();
        fs::write(src_dir.join("a.txt"), "one").unwrap();
        fs::write(src_dir.join("sub/b.txt"), "two").unwrap();

        let out = paste_paths(&[src_dir.clone()], &dst_dir, false);
        assert_eq!(out.done, 1);
        assert!(out.errors.is_empty());
        assert_eq!(fs::read_to_string(dst_dir.join("src/a.txt")).unwrap(), "one");
        assert_eq!(fs::read_to_string(dst_dir.join("src/sub/b.txt")).unwrap(), "two");

        let out = paste_paths(&[src_dir.clone()], &dst_dir, false);
        assert_eq!(out.done, 1);
        assert!(dst_dir.join("src (copy)/a.txt").is_file());

        let out = paste_paths(&[dst_dir.join("src")], &dst_dir.join("src/sub"), false);
        assert_eq!(out.done, 0);
        assert!(!out.errors.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn cut_moves_and_keeps_original_intact_on_collision() {
        let root = tmp_dir("cut");
        let a = root.join("a");
        let b = root.join("b");
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        fs::write(a.join("doc.txt"), "hello").unwrap();
        let out = paste_paths(&[a.join("doc.txt")], &b, true);
        assert_eq!(out.done, 1);
        assert!(!a.join("doc.txt").exists());
        assert_eq!(fs::read_to_string(b.join("doc.txt")).unwrap(), "hello");

        fs::write(a.join("doc.txt"), "new").unwrap();
        let out = paste_paths(&[a.join("doc.txt")], &b, true);
        assert_eq!(out.done, 1);
        assert_eq!(fs::read_to_string(b.join("doc.txt")).unwrap(), "hello");
        assert_eq!(fs::read_to_string(b.join("doc (copy).txt")).unwrap(), "new");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn create_and_rename() {
        let root = tmp_dir("ops");
        let d = create_dir(&root, "New folder").unwrap();
        assert!(d.is_dir());
        assert!(create_dir(&root, "New folder").is_err());
        let f = create_file(&root, "note.txt").unwrap();
        assert!(f.is_file());
        let renamed = rename_path(&d, "Result").unwrap();
        assert!(renamed.is_dir());
        assert!(rename_path(&f, "note.txt").is_ok());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn trash_info_paths_are_encoded() {
        assert_eq!(percent_encode_path(Path::new("/home/a b/файл.txt")), "/home/a%20b/%D1%84%D0%B0%D0%B9%D0%BB.txt");
    }

    #[test]
    fn protected_paths() {
        let home = Path::new("/home/user");
        assert!(is_protected(Path::new("/"), home));
        assert!(is_protected(Path::new("/home"), home));
        assert!(is_protected(Path::new("/home/user"), home));
        assert!(!is_protected(Path::new("/home/user/file"), home));
    }
}
