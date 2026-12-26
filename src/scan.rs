// Подсчёт размеров папок и содержимого для Properties.
// Обход идёт по метаданным, без чтения файлов и без перехода по ссылкам.

use eframe::egui::Context;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub bytes: u64,
    pub files: u64,
    pub folders: u64,
    pub links: u64,
    pub other: u64,
    /// true, если часть папок не удалось прочитать (тогда размер — «≥»).
    pub incomplete: bool,
}

impl Stats {
    pub fn size_text(&self) -> String {
        let s = crate::model::format_iec_size(self.bytes);
        if self.incomplete {
            format!("≥ {}", s)
        } else {
            s
        }
    }
}

fn cancelled(cancel: &AtomicU64, gen: u64) -> bool {
    cancel.load(Ordering::Relaxed) != gen
}

/// Обойти дерево и вернуть статистику. `None` — если обход отменён (устарел).
pub fn scan_tree(root: &Path, cancel: &AtomicU64, gen: u64, progress: &mut dyn FnMut(&Stats)) -> Option<Stats> {
    let meta = fs::symlink_metadata(root).ok()?;
    let mut stats = Stats::default();
    let ft = meta.file_type();
    if ft.is_symlink() {
        stats.links = 1;
        return Some(stats);
    }
    if !ft.is_dir() {
        if ft.is_file() {
            stats.files = 1;
            stats.bytes = meta.len();
        } else {
            stats.other = 1;
        }
        return Some(stats);
    }

    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    let mut counter: u64 = 0;
    while let Some(dir) = stack.pop() {
        if cancelled(cancel, gen) {
            return None;
        }
        let rd = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(_) => {
                stats.incomplete = true;
                continue;
            }
        };
        for ent in rd {
            counter += 1;
            if counter % 1024 == 0 {
                if cancelled(cancel, gen) {
                    return None;
                }
                if counter % 8192 == 0 {
                    progress(&stats);
                }
            }
            let ent = match ent {
                Ok(e) => e,
                Err(_) => {
                    stats.incomplete = true;
                    continue;
                }
            };
            let ft = match ent.file_type() {
                Ok(t) => t,
                Err(_) => {
                    stats.incomplete = true;
                    continue;
                }
            };
            if ft.is_symlink() {
                stats.links += 1;
            } else if ft.is_dir() {
                stats.folders += 1;
                stack.push(ent.path());
            } else if ft.is_file() {
                stats.files += 1;
                match ent.metadata() {
                    Ok(m) => stats.bytes = stats.bytes.saturating_add(m.len()),
                    Err(_) => stats.incomplete = true,
                }
            } else {
                stats.other += 1;
            }
        }
    }
    Some(stats)
}

pub enum ScanJob {
    /// Размер папки для колонки Size.
    Dir { cancel: Arc<AtomicU64>, gen: u64, path: PathBuf },
    /// Содержимое для диалога Properties (с промежуточными обновлениями).
    Contents { cancel: Arc<AtomicU64>, gen: u64, path: PathBuf },
}

#[derive(Debug)]
pub enum ScanMsg {
    Dir { gen: u64, path: PathBuf, stats: Stats },
    Contents { gen: u64, path: PathBuf, stats: Stats, done: bool },
}

pub struct ScanPool {
    pub jobs: Sender<ScanJob>,
    pub msgs: Receiver<ScanMsg>,
}

/// Пул фоновых сканеров: параллельно считает размеры папок и содержимое для Properties.
pub fn spawn_pool(ctx: Context, workers: usize) -> ScanPool {
    let (job_tx, job_rx) = mpsc::channel::<ScanJob>();
    let job_rx = Arc::new(std::sync::Mutex::new(job_rx));
    let (msg_tx, msg_rx) = mpsc::channel::<ScanMsg>();

    for _ in 0..workers.max(1) {
        let job_rx = job_rx.clone();
        let msg_tx = msg_tx.clone();
        let ctx = ctx.clone();
        thread::spawn(move || loop {
            let job = {
                let guard = match job_rx.lock() {
                    Ok(g) => g,
                    Err(_) => break,
                };
                match guard.recv() {
                    Ok(j) => j,
                    Err(_) => break,
                }
            };
            match job {
                ScanJob::Dir { cancel, gen, path } => {
                    if cancelled(&cancel, gen) {
                        continue;
                    }
                    let mut noop = |_: &Stats| {};
                    if let Some(stats) = scan_tree(&path, &cancel, gen, &mut noop) {
                        if !cancelled(&cancel, gen) {
                            let _ = msg_tx.send(ScanMsg::Dir { gen, path, stats });
                            ctx.request_repaint();
                        }
                    }
                }
                ScanJob::Contents { cancel, gen, path } => {
                    if cancelled(&cancel, gen) {
                        continue;
                    }
                    let mut progress = |stats: &Stats| {
                        if !cancelled(&cancel, gen) {
                            let _ = msg_tx.send(ScanMsg::Contents { gen, path: path.clone(), stats: *stats, done: false });
                            ctx.request_repaint();
                        }
                    };
                    if let Some(stats) = scan_tree(&path, &cancel, gen, &mut progress) {
                        if !cancelled(&cancel, gen) {
                            let _ = msg_tx.send(ScanMsg::Contents { gen, path, stats, done: true });
                            ctx.request_repaint();
                        }
                    }
                }
            }
        });
    }
    ScanPool { jobs: job_tx, msgs: msg_rx }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;

    static N: AtomicU32 = AtomicU32::new(1);

    #[test]
    fn scans_files_folders_and_links_without_following() {
        let dir = std::env::temp_dir().join(format!("ton-scan-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub/deep")).unwrap();
        fs::write(dir.join("a.bin"), vec![1u8; 1000]).unwrap();
        fs::write(dir.join("sub/b.bin"), vec![2u8; 24]).unwrap();
        fs::write(dir.join(".hidden"), vec![3u8; 6]).unwrap();
        std::os::unix::fs::symlink(dir.join("a.bin"), dir.join("link")).unwrap();
        std::os::unix::fs::symlink(&dir, dir.join("sub/loop")).unwrap();

        let cancel = AtomicU64::new(7);
        let mut noop = |_: &Stats| {};
        let stats = scan_tree(&dir, &cancel, 7, &mut noop).unwrap();
        assert_eq!(stats.files, 3);
        assert_eq!(stats.folders, 2);
        assert_eq!(stats.links, 2);
        assert_eq!(stats.bytes, 1030);
        assert!(!stats.incomplete);
        assert_eq!(stats.size_text(), "1.0 KiB");

        // Устаревшая задача отменяется.
        assert!(scan_tree(&dir, &cancel, 8, &mut noop).is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
