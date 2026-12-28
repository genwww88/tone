// D-Bus-бэкенд xdg-desktop-portal для FileChooser.
// Запускается как `ton --portal-service` и для каждого запроса открывает
// встроенное окно выбора файла отдельным процессом `ton --pick-request <json>`.

use crate::chooser::{file_uri, FilterRule, PickerChoice, PickerFilter, PickerMode, PickerRequest, PickerResult};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use zbus::blocking::connection;
use zbus::interface;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

struct FileChooser;

type Options = HashMap<String, OwnedValue>;
type Results = HashMap<String, OwnedValue>;
type RawFilters = Vec<(String, Vec<(u32, String)>)>;
type RawChoices = Vec<(String, String, Vec<(String, String)>, String)>;

fn opt_string(options: &Options, key: &str) -> Option<String> {
    let v = options.get(key)?.clone();
    String::try_from(v).ok()
}

fn opt_bool(options: &Options, key: &str) -> Option<bool> {
    let v = options.get(key)?.clone();
    bool::try_from(v).ok()
}

fn opt_bytes(options: &Options, key: &str) -> Option<Vec<u8>> {
    let v = options.get(key)?.clone();
    Vec::<u8>::try_from(v).ok()
}

fn opt_filters(options: &Options, key: &str) -> Option<RawFilters> {
    let v = options.get(key)?.clone();
    RawFilters::try_from(v).ok()
}

fn opt_current_filter(options: &Options, key: &str) -> Option<(String, Vec<(u32, String)>)> {
    let v = options.get(key)?.clone();
    <(String, Vec<(u32, String)>)>::try_from(v).ok()
}

fn opt_choices(options: &Options, key: &str) -> Option<RawChoices> {
    let v = options.get(key)?.clone();
    RawChoices::try_from(v).ok()
}

fn opt_file_list(options: &Options, key: &str) -> Option<Vec<String>> {
    let v = options.get(key)?.clone();
    let raw = Vec::<Vec<u8>>::try_from(v).ok()?;
    Some(
        raw.into_iter()
            .filter_map(|b| {
                let trimmed = b.strip_suffix(&[0]).unwrap_or(&b);
                if trimmed.is_empty() {
                    None
                } else {
                    Some(OsString::from_vec(trimmed.to_vec()).to_string_lossy().to_string())
                }
            })
            .collect(),
    )
}

/// Путь из `ay` (байты в файловой кодировке, с завершающим NUL).
fn path_from_bytes(bytes: &[u8]) -> Option<PathBuf> {
    let trimmed = bytes.strip_suffix(&[0]).unwrap_or(bytes);
    if trimmed.is_empty() {
        return None;
    }
    Some(PathBuf::from(OsString::from_vec(trimmed.to_vec())))
}

fn rules_from_raw(raw: Vec<(u32, String)>) -> Vec<FilterRule> {
    raw.into_iter().map(|(kind, pattern)| FilterRule { kind, pattern }).collect()
}

fn filter_from_raw(label: String, raw: Vec<(u32, String)>) -> PickerFilter {
    PickerFilter {
        label: if label.trim().is_empty() { "Files".to_string() } else { label },
        rules: rules_from_raw(raw),
    }
}

fn choices_from_raw(raw: RawChoices) -> Vec<PickerChoice> {
    raw.into_iter()
        .filter(|(id, _, _, _)| !id.is_empty())
        .map(|(id, label, options, initial)| PickerChoice { id, label, options, initial })
        .collect()
}

/// Собрать запрос для встроенного окна из аргументов и options портала.
fn build_request(mode: PickerMode, title: &str, options: &Options) -> PickerRequest {
    let mut req = PickerRequest {
        mode,
        title: title.to_string(),
        accept_label: opt_string(options, "accept_label").unwrap_or_default(),
        start_dir: None,
        name: String::new(),
        filters: Vec::new(),
        filter_index: 0,
        files: Vec::new(),
        choices: Vec::new(),
    };

    if let Some(folder) = opt_bytes(options, "current_folder").as_deref().and_then(path_from_bytes) {
        if folder.is_dir() {
            req.start_dir = Some(folder);
        } else if folder.is_file() {
            req.start_dir = folder.parent().map(|p| p.to_path_buf());
        } else if let Some(parent) = folder.parent() {
            // Несуществующую конечную папку тоже можно предложить, если её родитель есть.
            if parent.is_dir() {
                req.start_dir = Some(folder);
            }
        }
    }

    match mode {
        PickerMode::OpenFile => {
            let multiple = opt_bool(options, "multiple").unwrap_or(false);
            let directory = opt_bool(options, "directory").unwrap_or(false);
            req.mode = if directory {
                PickerMode::OpenFolder
            } else if multiple {
                PickerMode::OpenFiles
            } else {
                PickerMode::OpenFile
            };
        }
        PickerMode::SaveFile => {
            let mut from_file: Option<String> = None;
            if let Some(file) = opt_bytes(options, "current_file").as_deref().and_then(path_from_bytes) {
                if file.is_dir() {
                    if req.start_dir.is_none() {
                        req.start_dir = Some(file);
                    }
                } else {
                    if req.start_dir.is_none() {
                        req.start_dir = file.parent().map(|p| p.to_path_buf());
                    }
                    from_file = file.file_name().map(|s| s.to_string_lossy().to_string());
                }
            }
            if let Some(name) = opt_string(options, "current_name") {
                if !name.trim().is_empty() {
                    req.name = name;
                }
            }
            if req.name.is_empty() {
                if let Some(name) = from_file {
                    req.name = name;
                }
            }
        }
        PickerMode::SaveFiles => {
            req.files = opt_file_list(options, "files").unwrap_or_default();
        }
        PickerMode::OpenFiles | PickerMode::OpenFolder => {}
    }

    // Фильтры и фильтр по умолчанию.
    let mut filters: Vec<PickerFilter> = opt_filters(options, "filters")
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(label, raw)| {
            if label.trim().is_empty() && raw.is_empty() {
                None
            } else {
                Some(filter_from_raw(label, raw))
            }
        })
        .collect();
    let current = opt_current_filter(options, "current_filter");

    if filters.is_empty() {
        if let Some((label, raw)) = current.clone() {
            filters.push(filter_from_raw(label, raw));
            req.filter_index = 0;
        } else {
            filters.push(PickerFilter::all());
        }
    } else if let Some((label, raw)) = current {
        let cur_rules = rules_from_raw(raw);
        req.filter_index = filters
            .iter()
            .position(|f| f.label == label || f.rules == cur_rules)
            .unwrap_or(0);
    }
    req.filters = filters;

    req.choices = choices_from_raw(opt_choices(options, "choices").unwrap_or_default());
    req
}

/// Запустить встроенное окно выбора файла и дождаться результата.
fn run_picker(req: &PickerRequest) -> Option<PickerResult> {
    let exe = std::env::current_exe().ok()?;
    let json = serde_json::to_string(req).ok()?;
    let out = Command::new(exe)
        .arg("--pick-request")
        .arg(json)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    match serde_json::from_str::<PickerResult>(trimmed) {
        Ok(res) => Some(res),
        Err(_) => {
            // Совместимость с простым построчным выводом путей.
            let paths: Vec<PathBuf> = trimmed.lines().map(PathBuf::from).collect();
            if paths.is_empty() {
                None
            } else {
                let choices = req.choices.iter().map(|c| (c.id.clone(), c.default_value())).collect();
                Some(PickerResult { paths, filter_index: req.filter_index, choices })
            }
        }
    }
}

fn insert_uris(results: &mut Results, paths: &[PathBuf]) {
    let uris: Vec<String> = paths.iter().map(|p| file_uri(p)).collect();
    if let Ok(val) = OwnedValue::try_from(Value::from(uris)) {
        results.insert("uris".to_string(), val);
    }
}

fn insert_choices(results: &mut Results, choices: &[(String, String)]) {
    if choices.is_empty() {
        return;
    }
    let pairs: Vec<(String, String)> = choices.to_vec();
    if let Ok(val) = OwnedValue::try_from(Value::from(pairs)) {
        results.insert("choices".to_string(), val);
    }
}

fn insert_current_filter(results: &mut Results, req: &PickerRequest, filter_index: usize, include: bool) {
    if !include || req.filters.is_empty() {
        return;
    }
    let idx = filter_index.min(req.filters.len() - 1);
    let f = &req.filters[idx];
    let rules: Vec<(u32, String)> = f.rules.iter().map(|r| (r.kind, r.pattern.clone())).collect();
    let val: (String, Vec<(u32, String)>) = (f.label.clone(), rules);
    if let Ok(v) = OwnedValue::try_from(Value::from(val)) {
        results.insert("current_filter".to_string(), v);
    }
}

fn finish_file_result(
    req: &PickerRequest,
    result: Option<PickerResult>,
    options: &Options,
) -> (u32, Results) {
    let Some(res) = result else {
        return (1, Results::new());
    };
    if res.paths.is_empty() {
        return (1, Results::new());
    }
    let mut results = Results::new();
    insert_uris(&mut results, &res.paths);
    insert_choices(&mut results, &res.choices);
    let include_filter = options.contains_key("filters") || options.contains_key("current_filter");
    insert_current_filter(&mut results, req, res.filter_index, include_filter);
    (0, results)
}

/// Уникальное имя в папке для SaveFiles: `name (1).ext`, `name (2).ext`…
fn unique_destination(dir: &Path, name: &str, used: &mut HashSet<String>) -> PathBuf {
    let raw_path = Path::new(name);
    let file_name = raw_path
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "file".to_string());
    let candidate = dir.join(&file_name);
    if !candidate.exists() && !used.contains(&file_name) {
        used.insert(file_name);
        return candidate;
    }
    let base = Path::new(&file_name);
    let stem = base.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "file".to_string());
    let ext = base.extension().map(|s| s.to_string_lossy().to_string());
    for n in 1u32.. {
        let candidate_name = match &ext {
            Some(ext) => format!("{} ({}).{}", stem, n, ext),
            None => format!("{} ({})", stem, n),
        };
        if !dir.join(&candidate_name).exists() && !used.contains(&candidate_name) {
            used.insert(candidate_name.clone());
            return dir.join(candidate_name);
        }
    }
    unreachable!()
}

fn save_files_result(
    req: &PickerRequest,
    result: Option<PickerResult>,
) -> (u32, Results) {
    let Some(res) = result else {
        return (1, Results::new());
    };
    let Some(dir) = res.paths.first() else {
        return (1, Results::new());
    };
    if !dir.is_dir() {
        return (1, Results::new());
    }
    let mut used: HashSet<String> = HashSet::new();
    let paths: Vec<PathBuf> = req
        .files
        .iter()
        .map(|name| unique_destination(dir, name, &mut used))
        .collect();
    let mut results = Results::new();
    insert_uris(&mut results, &paths);
    insert_choices(&mut results, &res.choices);
    (0, results)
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
        title: String,
        options: Options,
    ) -> (u32, Results) {
        let req = build_request(PickerMode::OpenFile, &title, &options);
        let result = run_picker(&req);
        finish_file_result(&req, result, &options)
    }

    #[allow(clippy::too_many_arguments)]
    fn save_file(
        &self,
        _handle: OwnedObjectPath,
        _app_id: String,
        _parent_window: String,
        title: String,
        options: Options,
    ) -> (u32, Results) {
        let req = build_request(PickerMode::SaveFile, &title, &options);
        let result = run_picker(&req);
        finish_file_result(&req, result, &options)
    }

    #[allow(clippy::too_many_arguments)]
    fn save_files(
        &self,
        _handle: OwnedObjectPath,
        _app_id: String,
        _parent_window: String,
        title: String,
        options: Options,
    ) -> (u32, Results) {
        let req = build_request(PickerMode::SaveFiles, &title, &options);
        let result = run_picker(&req);
        save_files_result(&req, result)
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

    fn opt(value: impl Into<Value<'static>>) -> OwnedValue {
        OwnedValue::try_from(value.into()).unwrap()
    }

    #[test]
    fn parses_portal_filters_choices_and_paths() {
        let mut options = Options::new();
        options.insert(
            "filters".to_string(),
            opt(vec![
                ("Images".to_string(), vec![(0u32, "*.png".to_string()), (1u32, "image/*".to_string())]),
                ("Text".to_string(), vec![(0u32, "*.txt".to_string())]),
            ]),
        );
        options.insert("current_filter".to_string(), opt(("Text".to_string(), vec![(0u32, "*.txt".to_string())])));
        options.insert("accept_label".to_string(), opt("_Save".to_string()));
        options.insert("choices".to_string(), opt(vec![(
            "enc".to_string(),
            "Encoding".to_string(),
            vec![("utf8".to_string(), "UTF-8".to_string())],
            "utf8".to_string(),
        )]));
        options.insert("files".to_string(), opt(vec![b"a.txt\0".to_vec(), b"b.txt\0".to_vec()]));
        options.insert("current_folder".to_string(), opt(b"/tmp\0".to_vec()));

        let req = build_request(PickerMode::SaveFiles, "Save Files", &options);
        assert_eq!(req.mode, PickerMode::SaveFiles);
        assert_eq!(req.filters.len(), 2);
        assert_eq!(req.filters[0].label, "Images");
        assert_eq!(req.filters[0].rules[1], FilterRule { kind: 1, pattern: "image/*".to_string() });
        assert_eq!(req.filter_index, 1);
        assert_eq!(req.choices.len(), 1);
        assert_eq!(req.choices[0].default_value(), "utf8");
        assert_eq!(req.files, vec!["a.txt", "b.txt"]);
        assert_eq!(req.start_dir, Some(PathBuf::from("/tmp")));

        // OpenFile: directory и multiple превращаются в нужный режим.
        let mut open_opts = Options::new();
        open_opts.insert("directory".to_string(), opt(true));
        open_opts.insert("multiple".to_string(), opt(true));
        let open = build_request(PickerMode::OpenFile, "Open", &open_opts);
        assert_eq!(open.mode, PickerMode::OpenFolder);
        assert_eq!(open.filters, vec![PickerFilter::all()]);
        open_opts.insert("directory".to_string(), opt(false));
        let open = build_request(PickerMode::OpenFile, "Open", &open_opts);
        assert_eq!(open.mode, PickerMode::OpenFiles);

        // SaveFile: current_name имеет приоритет над именем из current_file.
        let mut save_opts = Options::new();
        save_opts.insert("current_file".to_string(), opt(b"/tmp/old.txt\0".to_vec()));
        let save = build_request(PickerMode::SaveFile, "Save", &save_opts);
        assert_eq!(save.name, "old.txt");
        assert_eq!(save.start_dir, Some(PathBuf::from("/tmp")));
        save_opts.insert("current_name".to_string(), opt("new.txt".to_string()));
        let save = build_request(PickerMode::SaveFile, "Save", &save_opts);
        assert_eq!(save.name, "new.txt");
    }

    #[test]
    fn builds_results_for_file_and_save_files() {
        let mut options = Options::new();
        options.insert(
            "filters".to_string(),
            opt(vec![("Images".to_string(), vec![(0u32, "*.png".to_string())])]),
        );
        let mut req = PickerRequest::open_file();
        req.filters = vec![PickerFilter { label: "Images".into(), rules: vec![FilterRule { kind: 0, pattern: "*.png".into() }] }];
        let res = PickerResult {
            paths: vec![PathBuf::from("/tmp/a b.png")],
            filter_index: 0,
            choices: vec![("enc".into(), "utf8".into())],
        };
        let (code, results) = finish_file_result(&req, Some(res), &options);
        assert_eq!(code, 0);
        assert!(results.contains_key("uris"));
        assert!(results.contains_key("current_filter"));
        assert!(results.contains_key("choices"));
        let uris = Vec::<String>::try_from(results.get("uris").unwrap().clone()).unwrap();
        assert_eq!(uris, vec!["file:///tmp/a%20b.png"]);
        let filter = <(String, Vec<(u32, String)>)>::try_from(results.get("current_filter").unwrap().clone()).unwrap();
        assert_eq!(filter.0, "Images");

        let (code, results) = finish_file_result(&req, None, &options);
        assert_eq!(code, 1);
        assert!(results.is_empty());

        let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("ton-portal-savefiles-{}-{}", std::process::id(), n));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), b"old").unwrap();
        let req = PickerRequest { mode: PickerMode::SaveFiles, files: vec!["a.txt".into(), "a.txt".into(), "b.txt".into()], ..req };
        let res = PickerResult { paths: vec![dir.clone()], filter_index: 0, choices: vec![] };
        let (code, results) = save_files_result(&req, Some(res));
        assert_eq!(code, 0);
        let uris = Vec::<String>::try_from(results.get("uris").unwrap().clone()).unwrap();
        assert_eq!(uris.len(), 3);
        assert!(uris[0].ends_with("/a%20%281%29.txt"), "{:?}", uris);
        assert!(uris[1].ends_with("/a%20%282%29.txt"), "{:?}", uris);
        assert!(uris[2].ends_with("/b.txt"), "{:?}", uris);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
