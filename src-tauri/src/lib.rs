use std::path::{Path, PathBuf};
use std::sync::Mutex;

use std::io::{Read, Write};

use tauri::{Emitter, Manager};
use tauri_plugin_dialog::{DialogExt, FilePath};
use tauri_plugin_fs::{FsExt, OpenOptions};

/// Folder of a file the app already knows, used as the starting point of a dialog.
fn folder_of(path: &Option<String>) -> Option<PathBuf> {
    let dir = Path::new(path.as_deref()?).parent()?;
    dir.is_dir().then(|| dir.to_path_buf())
}

#[derive(serde::Serialize)]
struct OpenedFile {
    path: String,
    name: String,
    contents: String,
}

/// Name to show for a file picked in a dialog. On Android the dialog returns a `content://`
/// URI whose last segment is an opaque document id, so the name is taken from the open file
/// itself when the system exposes it, and from the URI otherwise.
fn picked_name(file: &FilePath, _opened: &std::fs::File) -> String {
    #[cfg(target_os = "android")]
    {
        use std::os::fd::AsRawFd;
        let link = std::fs::read_link(format!("/proc/self/fd/{}", _opened.as_raw_fd()));
        // Another app may hand over a pipe, whose link reads like `pipe:[1234]`.
        if let Some(name) = link.ok().as_deref().and_then(Path::file_name) {
            let name = name.to_string_lossy();
            if name.contains('.') {
                return name.into_owned();
            }
        }
    }
    match file {
        FilePath::Path(p) => p
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        // e.g. `primary%3ADownload%2Fnotes.md`
        FilePath::Url(u) => {
            let last = u.path_segments().and_then(|s| s.last()).unwrap_or("");
            let id = percent_decode(last);
            let name = id.rsplit(['/', ':']).next().unwrap_or("");
            if name.contains('.') { name.to_string() } else { "document.md".to_string() }
        }
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok());
        match (bytes[i], hex.and_then(|h| u8::from_str_radix(h, 16).ok())) {
            (b'%', Some(b)) => {
                out.push(b);
                i += 3;
            }
            (b, _) => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Read a file from a dialog or the system: a path on desktop, a `content://` URI on Android.
fn read_picked(app: &tauri::AppHandle, file: FilePath) -> Result<OpenedFile, String> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    let mut contents = String::new();
    let opened = app
        .fs()
        .open(file.clone(), opts)
        .and_then(|mut f| f.read_to_string(&mut contents).map(|_| f))
        .map_err(|e| format!("{}: {}", file, e))?;
    Ok(OpenedFile {
        name: picked_name(&file, &opened),
        path: file.to_string(),
        contents,
    })
}

/// Files the system asked the app to open (double click, "Open With", command line),
/// kept until the window takes them with `pending_files`.
#[derive(Default)]
struct Pending(Mutex<Vec<FilePath>>);

fn queue_files(app: &tauri::AppHandle, files: Vec<FilePath>) {
    if files.is_empty() {
        return;
    }
    app.state::<Pending>().0.lock().unwrap().extend(files);
    // The window may not be listening yet; it also asks once when it starts.
    let _ = app.emit("files-pending", ());
}

/// Hand over the files queued by the system, emptying the queue.
#[tauri::command]
fn pending_files(
    app: tauri::AppHandle,
    pending: tauri::State<Pending>,
) -> Result<Vec<OpenedFile>, String> {
    let files = std::mem::take(&mut *pending.0.lock().unwrap());
    files.into_iter().map(|f| read_picked(&app, f)).collect()
}

/// Let the user pick one or more files and return their contents with their paths.
/// `path` is the file in the current tab; the dialog starts in its folder.
#[tauri::command]
async fn open_markdown(
    app: tauri::AppHandle,
    path: Option<String>,
) -> Result<Vec<OpenedFile>, String> {
    let mut dialog = app.dialog().file();
    // Android filters by MIME type, and many file managers report .md files as
    // application/octet-stream, so a filter there would hide them.
    #[cfg(desktop)]
    {
        dialog = dialog.add_filter("Markdown", &["md", "markdown", "mdown", "txt"]);
    }
    if let Some(dir) = folder_of(&path) {
        dialog = dialog.set_directory(dir);
    }

    dialog
        .blocking_pick_files()
        .unwrap_or_default()
        .into_iter()
        .map(|picked| read_picked(&app, picked))
        .collect()
}

/// Extensions offered by the save dialog. Android takes a single MIME type instead, used as
/// the type of the new document.
#[cfg(desktop)]
const MARKDOWN_SAVE_TYPES: &[&str] = &["md", "markdown", "txt"];
#[cfg(mobile)]
const MARKDOWN_SAVE_TYPES: &[&str] = &["text/markdown"];

#[derive(serde::Serialize)]
struct SavedFile {
    path: String,
    name: String,
}

/// Write `contents` over `file`, creating it if needed.
fn write_file(app: &tauri::AppHandle, file: FilePath, contents: &str) -> Result<SavedFile, String> {
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    let saved = app
        .fs()
        .open(file.clone(), opts)
        .and_then(|mut f| f.write_all(contents.as_bytes()).map(|_| f))
        .map_err(|e| format!("{}: {}", file, e))?;
    Ok(SavedFile {
        name: picked_name(&file, &saved),
        path: file.to_string(),
    })
}

/// Save the document. `path` is where the file was opened from or last saved: unless
/// `save_as` is set, the file is written there directly, like Save in any editor. Otherwise,
/// or when that write fails (e.g. Android revoked access to the document), a dialog asks
/// where to save, starting in that folder. Returns where it was saved, or None if the dialog
/// was cancelled. The webview cannot download blobs reliably on every platform, so saving
/// goes through here.
#[tauri::command]
async fn save_markdown(
    app: tauri::AppHandle,
    name: String,
    path: Option<String>,
    contents: String,
    save_as: Option<bool>,
) -> Result<Option<SavedFile>, String> {
    if let (Some(p), false) = (&path, save_as.unwrap_or(false)) {
        let Ok(file) = p.parse::<FilePath>();
        if let Ok(saved) = write_file(&app, file, &contents) {
            return Ok(Some(saved));
        }
    }

    let mut dialog = app
        .dialog()
        .file()
        .set_file_name(name)
        .add_filter("Markdown", MARKDOWN_SAVE_TYPES);
    if let Some(dir) = folder_of(&path) {
        dialog = dialog.set_directory(dir);
    }

    match dialog.blocking_save_file() {
        Some(file) => write_file(&app, file, &contents).map(Some),
        None => Ok(None),
    }
}

/// A newer version found by `check_update`.
#[derive(serde::Serialize)]
struct UpdateInfo {
    version: String,
    notes: Option<String>,
}

/// The update found by the last `check_update`, kept for `install_update`.
#[cfg(desktop)]
#[derive(Default)]
struct PendingUpdate(Mutex<Option<tauri_plugin_updater::Update>>);

/// Ask the release server whether a newer version exists. Desktop only: Android checks the
/// GitHub releases from the page, since it is updated by installing a new APK.
#[cfg(desktop)]
#[tauri::command]
async fn check_update(
    app: tauri::AppHandle,
    pending: tauri::State<'_, PendingUpdate>,
) -> Result<Option<UpdateInfo>, String> {
    use tauri_plugin_updater::UpdaterExt;
    let update = app
        .updater()
        .map_err(|e| e.to_string())?
        .check()
        .await
        .map_err(|e| e.to_string())?;
    let info = update.as_ref().map(|u| UpdateInfo {
        version: u.version.clone(),
        notes: u.body.clone(),
    });
    *pending.0.lock().unwrap() = update;
    Ok(info)
}

/// Download and install the update found by `check_update`, reporting progress as
/// `update-progress` events (bytes so far, total if known), then restart into it.
#[cfg(desktop)]
#[tauri::command]
async fn install_update(
    app: tauri::AppHandle,
    pending: tauri::State<'_, PendingUpdate>,
) -> Result<(), String> {
    let update = pending
        .0
        .lock()
        .unwrap()
        .take()
        .ok_or("no update to install")?;
    let mut done = 0;
    update
        .download_and_install(
            |chunk, total| {
                done += chunk as u64;
                let _ = app.emit("update-progress", (done, total));
            },
            || {},
        )
        .await
        .map_err(|e| e.to_string())?;
    app.restart()
}

#[cfg(mobile)]
#[tauri::command]
fn check_update() -> Result<Option<UpdateInfo>, String> {
    Err("unsupported".into())
}

#[cfg(mobile)]
#[tauri::command]
fn install_update() -> Result<(), String> {
    Err("unsupported".into())
}

/// Open a release page or download in the system browser. Android uses it to fetch the new
/// APK, which the system then offers to install; the About dialog uses it for its links.
#[tauri::command]
fn open_url(app: tauri::AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    const PAGES: [&str; 2] = [
        "https://github.com/sponsors/Ziaeemehr",
        "https://cafebazaar.ir/app/io.github.ziaeemehr.mdviewer",
    ];
    if !url.starts_with("https://github.com/Ziaeemehr/MDviewer/") && !PAGES.contains(&url.as_str()) {
        return Err(format!("refusing to open {}", url));
    }
    app.opener()
        .open_url(url, None::<&str>)
        .map_err(|e| e.to_string())
}

/// Files named on a command line, as canonical paths so a file already open in a tab is
/// recognised however it was named. `cwd` is where that command ran.
#[cfg(desktop)]
fn file_args(args: impl IntoIterator<Item = PathBuf>, cwd: &Path) -> Vec<FilePath> {
    args.into_iter()
        .filter_map(|p| std::fs::canonicalize(cwd.join(p)).ok())
        .filter(|p| p.is_file())
        .map(FilePath::Path)
        .collect()
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // Must come first: a second launch hands its files to the running window and exits.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, cwd| {
        let args = argv.into_iter().skip(1).map(PathBuf::from);
        queue_files(app, file_args(args, Path::new(&cwd)));
        if let Some(window) = app.get_webview_window("main") {
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
    }));
    // Android asks through an intent ("Open With", "Share"); the URIs arrive here.
    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_open_intent::init(|app, uris| {
        let files = uris.iter().filter_map(|u| u.parse().ok()).collect();
        queue_files(app, files);
    }));
    builder
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .manage(Pending::default())
        .invoke_handler(tauri::generate_handler![
            open_markdown,
            save_markdown,
            pending_files,
            check_update,
            install_update,
            open_url
        ])
        .setup(|_app| {
            #[cfg(desktop)]
            {
                _app.handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())?;
                _app.manage(PendingUpdate::default());
            }
            // Windows and Linux pass the double-clicked file as an argument.
            #[cfg(desktop)]
            {
                let args = std::env::args_os().skip(1).map(PathBuf::from);
                let cwd = std::env::current_dir().unwrap_or_default();
                queue_files(_app.handle(), file_args(args, &cwd));
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running MD Viewer")
        .run(|_app, _event| {
            // macOS sends the file as an event, also while the app is already running.
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Opened { urls } = _event {
                let paths = urls.iter().filter_map(|u| u.to_file_path().ok());
                queue_files(_app, paths.map(FilePath::Path).collect());
            }
        });
}
