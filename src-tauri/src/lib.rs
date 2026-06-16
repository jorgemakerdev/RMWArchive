mod commands;
mod crawler;
mod db;
mod models;
mod settings;

use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_opener::OpenerExt;

use settings::Settings;

/// Settings shared between commands and the `archive` URI scheme handler.
/// The crawl engine reads its own fresh copy from the database per job.
pub struct SharedSettings(pub Arc<RwLock<Settings>>);

/// Location of the SQLite database, used for storage accounting.
pub struct DbPath(pub PathBuf);

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let data_dir = app
                .path()
                .app_data_dir()
                .expect("resolve app data dir");
            std::fs::create_dir_all(&data_dir)?;
            let db_path = data_dir.join("rmw-archive.sqlite3");

            let conn = db::open(&db_path)?;
            db::backup_if_outdated(&conn, &db_path);
            db::init_schema(&conn)?;

            let mut loaded = settings::load(&conn);
            if loaded.archive_dir.trim().is_empty() {
                loaded.archive_dir = data_dir.join("archive").to_string_lossy().to_string();
                settings::save(&conn, &loaded)?;
            }
            std::fs::create_dir_all(&loaded.archive_dir).ok();

            let shared = Arc::new(RwLock::new(loaded));
            app.manage(SharedSettings(shared));
            app.manage(db::Db(Mutex::new(conn)));
            app.manage(DbPath(db_path.clone()));

            let engine = crawler::start(app.handle().clone(), db_path);
            app.manage(engine);

            // External top-level navigation is redirected to the OS browser without
            // blocking iframe navigation inside the WebView.
            let opener_handle = app.handle().clone();
            WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                .title("RMW Archive")
                .inner_size(1440.0, 900.0)
                .min_inner_size(1080.0, 680.0)
                .center()
                .on_navigation(move |url| {
                    if is_internal_nav(url) {
                        return true;
                    }
                    let _ = opener_handle.opener().open_url(url.as_str(), None::<&str>);
                    false
                })
                .build()?;
            Ok(())
        })
        .register_uri_scheme_protocol("archive", |ctx, request| {
            let shared = ctx.app_handle().state::<SharedSettings>();
            let archive_dir = shared.0.read().expect("settings lock").archive_dir.clone();
            match serve_archive_file(&archive_dir, request.uri().path()) {
                Some((bytes, mime)) => tauri::http::Response::builder()
                    .status(200)
                    .header("Content-Type", mime)
                    .header("Access-Control-Allow-Origin", "*")
                    .body(bytes)
                    .unwrap(),
                None => tauri::http::Response::builder()
                    .status(404)
                    .header("Access-Control-Allow-Origin", "*")
                    .body(Vec::new())
                    .unwrap(),
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::set_settings,
            commands::site_online,
            commands::get_stats,
            commands::get_activity,
            commands::open_folder,
            commands::engine_status,
            commands::engine_set_running,
            commands::discover_root,
            commands::archive_forum,
            commands::archive_all,
            commands::archive_thread,
            commands::archive_member,
            commands::refresh_member,
            commands::queue_list,
            commands::queue_retry_failed,
            commands::queue_clear_done,
            commands::queue_clear_pending,
            commands::queue_clear_failed,
            commands::queue_remove,
            commands::list_categories,
            commands::list_forums,
            commands::list_threads,
            commands::thread_posts,
            commands::list_members,
            commands::get_member,
            commands::get_member_about,
            commands::member_posts,
            commands::member_profile_posts,
            commands::profile_post_comments,
            commands::reaction_list,
            commands::get_smilies,
            commands::get_misc,
            commands::export_emotes,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

/// Whether a navigation target should stay inside the app webview. Everything
/// served locally (the SPA, custom schemes, the dev server) is internal; any
/// other http(s) origin is treated as an external link.
fn is_internal_nav(url: &tauri::Url) -> bool {
    match url.scheme() {
        "tauri" | "asset" | "archive" | "ipc" | "about" | "blob" | "data" => true,
        "http" | "https" => {
            let host = url.host_str().unwrap_or("");
            host == "localhost" || host == "tauri.localhost" || host.ends_with(".localhost")
        }
        _ => false,
    }
}

/// Resolves a request path against the archive directory, refusing anything
/// that would escape it.
fn serve_archive_file(archive_dir: &str, uri_path: &str) -> Option<(Vec<u8>, &'static str)> {
    if archive_dir.is_empty() {
        return None;
    }
    let decoded = percent_decode(uri_path.trim_start_matches('/'));
    let rel = Path::new(&decoded);
    if rel
        .components()
        .any(|c| !matches!(c, Component::Normal(_)))
    {
        return None;
    }
    let full: PathBuf = Path::new(archive_dir).join(rel);
    let bytes = std::fs::read(&full).ok()?;
    Some((bytes, mime_for(&decoded)))
}

fn percent_decode(s: &str) -> String {
    let mut out = Vec::with_capacity(s.len());
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn mime_for(path: &str) -> &'static str {
    let lower = path.to_lowercase();
    match lower.rsplit('.').next().unwrap_or("") {
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "css" => "text/css",
        "html" => "text/html",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "txt" => "text/plain",
        _ => "application/octet-stream",
    }
}
