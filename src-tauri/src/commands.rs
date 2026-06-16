use std::sync::OnceLock;

use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::crawler::{parse, Engine};
use crate::db::{self, Db};
use crate::models::*;
use crate::settings::{self, Settings};
use crate::SharedSettings;

type CmdResult<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

/// Pushes the current engine status (with fresh queue counts) to the UI. Manual
/// queue edits change the counts while the crawler may be idle or paused — and
/// thus not emitting on its own — so the download button/dropdown would
/// otherwise show stale numbers until the next crawl tick.
fn emit_engine(app: &AppHandle, engine: &Engine, conn: &Connection) {
    let (running, current) = engine.snapshot();
    let counts = db::queue_counts(conn).unwrap_or_default();
    let _ = app.emit(
        "engine",
        EngineState {
            running,
            current,
            counts,
        },
    );
}

fn activate_engine(engine: &Engine) {
    engine.set_running(true);
    engine.wake();
}

#[tauri::command]
pub fn get_settings(shared: State<SharedSettings>) -> Settings {
    shared.0.read().expect("settings lock").clone()
}

#[tauri::command]
pub fn set_settings(
    new_settings: Settings,
    db: State<Db>,
    shared: State<SharedSettings>,
) -> CmdResult<Settings> {
    let clamped = new_settings.clamped();
    let conn = db.0.lock().expect("db lock");
    settings::save(&conn, &clamped).map_err(err)?;
    *shared.0.write().expect("settings lock") = clamped.clone();
    Ok(clamped)
}

/// Lightweight reachability probe for the forum: fetches its `robots.txt`
/// (the politest possible target) and reports whether the site answered at
/// all. Powers the status bar's ONLINE/OFFLINE light.
#[tauri::command]
pub async fn site_online(shared: State<'_, SharedSettings>) -> CmdResult<bool> {
    let (base, ua) = {
        let s = shared.0.read().expect("settings lock");
        (s.base_url.clone(), s.user_agent.clone())
    };
    let url = format!("{}/robots.txt", base.trim_end_matches('/'));
    let client = match reqwest::Client::builder()
        .user_agent(ua)
        .timeout(std::time::Duration::from_secs(12))
        .build()
    {
        Ok(c) => c,
        Err(_) => return Ok(false),
    };
    // Any HTTP response (even an error status) means the host is reachable.
    Ok(client.get(url).send().await.is_ok())
}

#[tauri::command]
pub fn get_stats(
    db: State<Db>,
    shared: State<SharedSettings>,
    db_path: State<crate::DbPath>,
) -> CmdResult<Stats> {
    let archive_dir = shared.0.read().expect("settings lock").archive_dir.clone();
    let (db_bytes, assets_bytes, raw_bytes) = storage_breakdown(&db_path.0, &archive_dir);

    let conn = db.0.lock().expect("db lock");
    let count = |sql: &str| -> i64 {
        conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0)
    };
    Ok(Stats {
        categories: count("SELECT COUNT(*) FROM categories"),
        forums: count("SELECT COUNT(*) FROM forums"),
        threads: count("SELECT COUNT(*) FROM threads"),
        posts: count("SELECT COUNT(*) FROM posts"),
        members: count("SELECT COUNT(*) FROM members"),
        misc: count(
            "SELECT (SELECT COUNT(*) FROM smilies) + (SELECT COUNT(*) FROM reactions)
                  + (SELECT COUNT(*) FROM medals) + (SELECT COUNT(*) FROM trophies)
                  + (SELECT COUNT(*) FROM banners)",
        ),
        assets_done: count("SELECT COUNT(*) FROM assets WHERE status = 'done'"),
        assets_total: count("SELECT COUNT(*) FROM assets"),
        db_bytes,
        assets_bytes,
        raw_bytes,
        archive_bytes: db_bytes + assets_bytes + raw_bytes,
        archive_dir,
    })
}

/// On-disk usage of everything the app stores. Directory walks are cached
/// briefly because stats refresh after every crawl job.
fn storage_breakdown(db_path: &std::path::Path, archive_dir: &str) -> (i64, i64, i64) {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    static CACHE: OnceLock<Mutex<Option<(Instant, (i64, i64, i64))>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(None));
    {
        let cached = cache.lock().expect("storage cache lock");
        if let Some((at, sizes)) = *cached {
            if at.elapsed() < Duration::from_secs(15) {
                return sizes;
            }
        }
    }

    // SQLite keeps sidecar WAL/SHM files next to the database.
    let mut db_bytes = 0;
    for suffix in ["", "-wal", "-shm"] {
        let p = std::path::PathBuf::from(format!("{}{}", db_path.display(), suffix));
        if let Ok(md) = std::fs::metadata(&p) {
            db_bytes += md.len() as i64;
        }
    }
    let base = std::path::Path::new(archive_dir);
    let sizes = (
        db_bytes,
        dir_size(&base.join("assets")),
        dir_size(&base.join("raw")),
    );
    *cache.lock().expect("storage cache lock") = Some((Instant::now(), sizes));
    sizes
}

fn dir_size(path: &std::path::Path) -> i64 {
    let mut total = 0;
    if let Ok(entries) = std::fs::read_dir(path) {
        for entry in entries.flatten() {
            match entry.metadata() {
                Ok(md) if md.is_dir() => total += dir_size(&entry.path()),
                Ok(md) => total += md.len() as i64,
                Err(_) => {}
            }
        }
    }
    total
}

#[tauri::command]
pub fn get_activity(limit: Option<i64>, db: State<Db>) -> CmdResult<Vec<LogEntry>> {
    let conn = db.0.lock().expect("db lock");
    db::recent_log(&conn, limit.unwrap_or(60)).map_err(err)
}

/// Opens a folder in the OS file manager. Done in Rust (rather than the opener
/// plugin) so it works reliably on Windows without a path scope grant.
#[tauri::command]
pub fn open_folder(path: String) -> CmdResult<()> {
    if path.trim().is_empty() || !std::path::Path::new(&path).exists() {
        return Err("Folder does not exist".into());
    }
    #[cfg(target_os = "windows")]
    let spawned = std::process::Command::new("explorer").arg(&path).spawn();
    #[cfg(target_os = "macos")]
    let spawned = std::process::Command::new("open").arg(&path).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let spawned = std::process::Command::new("xdg-open").arg(&path).spawn();
    // explorer.exe may return a non-zero code after launching successfully.
    spawned.map(|_| ()).map_err(|e| format!("Could not open folder: {e}"))
}

#[tauri::command]
pub fn engine_status(db: State<Db>, engine: State<Engine>) -> CmdResult<EngineState> {
    let conn = db.0.lock().expect("db lock");
    let (running, current) = engine.snapshot();
    Ok(EngineState {
        running,
        current,
        counts: db::queue_counts(&conn).map_err(err)?,
    })
}

#[tauri::command]
pub fn engine_set_running(run: bool, engine: State<Engine>, db: State<Db>, app: AppHandle) {
    engine.set_running(run);
    // Reflect the request immediately so the UI reacts without waiting for the
    // in-flight job to finish. Keeping `current` means a pause taken mid-job
    // reads as "pausing" (running=false with a job still running) until the loop
    // reports the job done and settles on "paused".
    let (_, current) = engine.snapshot();
    engine.mark(run, current.clone());
    let conn = db.0.lock().expect("db lock");
    let counts = db::queue_counts(&conn).unwrap_or_default();
    let _ = app.emit(
        "engine",
        EngineState {
            running: run,
            current,
            counts,
        },
    );
}

#[tauri::command]
pub fn discover_root(
    db: State<Db>,
    engine: State<Engine>,
    shared: State<SharedSettings>,
) -> CmdResult<()> {
    let base = shared.0.read().expect("settings lock").base_url.clone();
    let conn = db.0.lock().expect("db lock");
    db::enqueue(
        &conn,
        &format!("{base}/"),
        "root",
        "Discover forum root",
        10,
        true,
    )
    .map_err(err)?;
    activate_engine(&engine);
    Ok(())
}

#[tauri::command]
pub fn archive_forum(
    forum_id: i64,
    db: State<Db>,
    engine: State<Engine>,
    shared: State<SharedSettings>,
) -> CmdResult<()> {
    let base = shared.0.read().expect("settings lock").base_url.clone();
    let conn = db.0.lock().expect("db lock");
    enqueue_forum_inner(&conn, &base, forum_id)?;
    // Child forums are archived along with their parent.
    let mut stmt = conn
        .prepare("SELECT id FROM forums WHERE parent_forum_id = ?1")
        .map_err(err)?;
    let children: Vec<i64> = stmt
        .query_map([forum_id], |r| r.get(0))
        .map_err(err)?
        .filter_map(|r| r.ok())
        .collect();
    for child in children {
        enqueue_forum_inner(&conn, &base, child)?;
    }
    activate_engine(&engine);
    Ok(())
}

fn enqueue_forum_inner(conn: &Connection, base: &str, forum_id: i64) -> CmdResult<()> {
    let title: String = conn
        .query_row("SELECT title FROM forums WHERE id = ?1", [forum_id], |r| {
            r.get(0)
        })
        .unwrap_or_else(|_| format!("forum {forum_id}"));
    db::enqueue(
        conn,
        &format!("{base}/forums/{forum_id}/"),
        "forum",
        &format!("Forum: {title}"),
        6,
        true,
    )
    .map_err(err)?;
    Ok(())
}

#[tauri::command]
pub fn archive_all(
    db: State<Db>,
    engine: State<Engine>,
    shared: State<SharedSettings>,
) -> CmdResult<i64> {
    let base = shared.0.read().expect("settings lock").base_url.clone();
    let conn = db.0.lock().expect("db lock");
    let mut stmt = conn.prepare("SELECT id FROM forums").map_err(err)?;
    let ids: Vec<i64> = stmt
        .query_map([], |r| r.get(0))
        .map_err(err)?
        .filter_map(|r| r.ok())
        .collect();
    let n = ids.len() as i64;
    for id in ids {
        enqueue_forum_inner(&conn, &base, id)?;
    }
    activate_engine(&engine);
    Ok(n)
}

#[tauri::command]
pub fn archive_thread(
    url: String,
    db: State<Db>,
    engine: State<Engine>,
    shared: State<SharedSettings>,
) -> CmdResult<()> {
    let base = shared.0.read().expect("settings lock").base_url.clone();
    if !url.starts_with(&base) {
        return Err(format!("URL must start with {base}"));
    }
    let id = parse::thread_id_from_url(&url).ok_or("Not a thread URL")?;
    let conn = db.0.lock().expect("db lock");
    db::enqueue(
        &conn,
        &format!("{base}/threads/{id}/"),
        "thread",
        &format!("Thread {id}"),
        7,
        true,
    )
    .map_err(err)?;
    activate_engine(&engine);
    Ok(())
}

#[derive(serde::Serialize)]
struct MemberOpts {
    /// Profile-post crawl depth: 0 = none, 1 = posts only, 2 = posts + comments.
    profile_posts: u8,
    want_posts: bool,
}

#[tauri::command]
pub fn archive_member(
    url: String,
    profile_posts: u8,
    want_posts: bool,
    db: State<Db>,
    engine: State<Engine>,
    shared: State<SharedSettings>,
) -> CmdResult<()> {
    let base = shared.0.read().expect("settings lock").base_url.clone();
    let trimmed = url.trim();
    if !trimmed.starts_with(&base) {
        return Err(format!("URL must start with {base}"));
    }
    let id = parse::member_id_from_url(trimmed).ok_or(
        "Not a member profile URL (expected …/members/name.12345/)",
    )?;
    static RE_SLUG: OnceLock<Regex> = OnceLock::new();
    let re = RE_SLUG.get_or_init(|| Regex::new(r"/members/([^/?#]+)").unwrap());
    let slug = re
        .captures(trimmed)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_else(|| id.to_string());
    let profile_url = format!("{base}/members/{slug}/");

    let meta = serde_json::to_string(&MemberOpts {
        profile_posts: profile_posts.min(2),
        want_posts,
    })
    .unwrap_or_else(|_| "{}".into());

    let conn = db.0.lock().expect("db lock");
    db::enqueue_meta(
        &conn,
        &profile_url,
        "member",
        &format!("Member profile: {slug}"),
        Some(&meta),
        10,
        true,
    )
    .map_err(err)?;
    activate_engine(&engine);
    Ok(())
}

#[tauri::command]
pub fn refresh_member(
    member_id: i64,
    profile_posts: u8,
    want_posts: bool,
    db: State<Db>,
    engine: State<Engine>,
    shared: State<SharedSettings>,
) -> CmdResult<()> {
    let url: String = {
        let conn = db.0.lock().expect("db lock");
        conn.query_row(
            "SELECT url FROM members WHERE id = ?1",
            [member_id],
            |r| r.get(0),
        )
        .map_err(|_| "Member not found".to_string())?
    };
    archive_member(url, profile_posts, want_posts, db, engine, shared)
}

#[tauri::command]
pub fn queue_list(
    status: Option<String>,
    limit: Option<i64>,
    db: State<Db>,
) -> CmdResult<Vec<QueueItem>> {
    let conn = db.0.lock().expect("db lock");
    db::queue_items(&conn, status.as_deref(), limit.unwrap_or(100)).map_err(err)
}

#[tauri::command]
pub fn queue_retry_failed(
    db: State<Db>,
    engine: State<Engine>,
    app: AppHandle,
) -> CmdResult<i64> {
    let conn = db.0.lock().expect("db lock");
    let n = conn
        .execute(
            "UPDATE crawl_queue SET status = 'pending', retries = 0, updated_at = ?1
             WHERE status = 'failed'",
            [db::now()],
        )
        .map_err(err)?;
    engine.wake();
    emit_engine(&app, &engine, &conn);
    Ok(n as i64)
}

#[tauri::command]
pub fn queue_clear_done(db: State<Db>, engine: State<Engine>, app: AppHandle) -> CmdResult<i64> {
    let conn = db.0.lock().expect("db lock");
    let n = conn
        .execute("DELETE FROM crawl_queue WHERE status = 'done'", [])
        .map_err(err)?;
    emit_engine(&app, &engine, &conn);
    Ok(n as i64)
}

#[tauri::command]
pub fn queue_clear_pending(db: State<Db>, engine: State<Engine>, app: AppHandle) -> CmdResult<i64> {
    let conn = db.0.lock().expect("db lock");
    let n = conn
        .execute("DELETE FROM crawl_queue WHERE status = 'pending'", [])
        .map_err(err)?;
    emit_engine(&app, &engine, &conn);
    Ok(n as i64)
}

#[tauri::command]
pub fn queue_clear_failed(db: State<Db>, engine: State<Engine>, app: AppHandle) -> CmdResult<i64> {
    let conn = db.0.lock().expect("db lock");
    let n = conn
        .execute("DELETE FROM crawl_queue WHERE status = 'failed'", [])
        .map_err(err)?;
    emit_engine(&app, &engine, &conn);
    Ok(n as i64)
}

#[tauri::command]
pub fn queue_remove(id: i64, db: State<Db>, engine: State<Engine>, app: AppHandle) -> CmdResult<()> {
    let conn = db.0.lock().expect("db lock");
    conn.execute("DELETE FROM crawl_queue WHERE id = ?1", [id])
        .map_err(err)?;
    emit_engine(&app, &engine, &conn);
    Ok(())
}

#[tauri::command]
pub fn list_categories(db: State<Db>) -> CmdResult<Vec<Category>> {
    let conn = db.0.lock().expect("db lock");
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {} FROM categories c ORDER BY c.position",
            db::CATEGORY_COLS
        ))
        .map_err(err)?;
    let rows = stmt
        .query_map([], db::map_category)
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(rows)
}

#[tauri::command]
pub fn list_forums(db: State<Db>) -> CmdResult<Vec<Forum>> {
    let conn = db.0.lock().expect("db lock");
    let mut stmt = conn
        .prepare(
            "SELECT f.id, f.category_id, f.parent_forum_id, f.title, f.description, f.url,
                    f.thread_count, f.message_count, f.position, f.last_crawled_at,
                    (SELECT COUNT(*) FROM threads t WHERE t.forum_id = f.id) AS threads_downloaded
             FROM forums f ORDER BY f.position",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map([], db::map_forum)
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(rows)
}

#[tauri::command]
pub fn list_threads(
    forum_id: Option<i64>,
    query: Option<String>,
    only_downloaded: bool,
    page: i64,
    per_page: i64,
    db: State<Db>,
) -> CmdResult<Page<ThreadRow>> {
    let conn = db.0.lock().expect("db lock");
    let per_page = per_page.clamp(1, 200);
    let offset = (page.max(1) - 1) * per_page;
    let like = query
        .as_deref()
        .map(|q| format!("%{}%", q.trim()))
        .filter(|q| q.len() > 2);

    let mut where_parts = vec!["1=1".to_string()];
    if forum_id.is_some() {
        where_parts.push("t.forum_id = :forum_id".into());
    }
    if like.is_some() {
        where_parts.push("t.title LIKE :q".into());
    }
    if only_downloaded {
        where_parts.push("EXISTS (SELECT 1 FROM posts p WHERE p.thread_id = t.id)".into());
    }
    let where_sql = where_parts.join(" AND ");

    let total_sql = format!("SELECT COUNT(*) FROM threads t WHERE {where_sql}");
    let list_sql = format!(
        "SELECT {} FROM threads t WHERE {where_sql}
         ORDER BY t.is_sticky DESC, COALESCE(t.last_post_id, 0) DESC, COALESCE(t.created_at, 0) DESC
         LIMIT :limit OFFSET :offset",
        db::THREAD_COLS
    );

    let mut named: Vec<(&str, &dyn rusqlite::ToSql)> = Vec::new();
    if let Some(fid) = &forum_id {
        named.push((":forum_id", fid));
    }
    if let Some(q) = &like {
        named.push((":q", q));
    }

    let total: i64 = conn
        .query_row(&total_sql, named.as_slice(), |r| r.get(0))
        .map_err(err)?;

    named.push((":limit", &per_page));
    named.push((":offset", &offset));
    let mut stmt = conn.prepare(&list_sql).map_err(err)?;
    let mut items = stmt
        .query_map(named.as_slice(), db::map_thread)
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    for t in &mut items {
        if let Some(av) = &t.author_avatar_url {
            t.author_avatar_url = Some(rewrite_asset_url(&conn, av));
        }
    }

    Ok(Page { items, total })
}

#[derive(Serialize)]
pub struct ThreadPosts {
    pub thread: ThreadRow,
    pub posts: Vec<Post>,
    pub page: i64,
    pub page_count: i64,
}

#[tauri::command]
pub fn thread_posts(
    thread_id: i64,
    page: i64,
    db: State<Db>,
    shared: State<SharedSettings>,
) -> CmdResult<ThreadPosts> {
    let settings = shared.0.read().expect("settings lock").clone();
    let per_page = settings.viewer_posts_per_page as i64;
    let conn = db.0.lock().expect("db lock");

    let mut thread = conn
        .query_row(
            &format!("SELECT {} FROM threads t WHERE t.id = ?1", db::THREAD_COLS),
            [thread_id],
            db::map_thread,
        )
        .optional()
        .map_err(err)?
        .ok_or("Thread not found in archive")?;
    if let Some(av) = &thread.author_avatar_url {
        thread.author_avatar_url = Some(rewrite_asset_url(&conn, av));
    }

    let total: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM posts WHERE thread_id = ?1",
            [thread_id],
            |r| r.get(0),
        )
        .map_err(err)?;
    let page_count = ((total + per_page - 1) / per_page).max(1);
    let page = page.clamp(1, page_count);

    let mut stmt = conn
        .prepare(&format!(
            "SELECT {} FROM posts p LEFT JOIN members m ON m.id = p.author_id
             WHERE p.thread_id = ?1
             ORDER BY p.position, p.created_at LIMIT ?2 OFFSET ?3",
            db::POST_COLS
        ))
        .map_err(err)?;
    let mut posts = stmt
        .query_map(params![thread_id, per_page, (page - 1) * per_page], db::map_post)
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;

    for post in &mut posts {
        post.bbcode = rewrite_bbcode(&conn, &settings.base_url, &post.bbcode);
        if let Some(av) = &post.author_avatar_url {
            post.author_avatar_url = Some(rewrite_asset_url(&conn, av));
        }
        post.attachments = load_post_attachments(&conn, post.id);
        post.reactions = load_post_reactions(&conn, post.id, "post_reactions", "post_id");
    }

    Ok(ThreadPosts {
        thread,
        posts,
        page,
        page_count,
    })
}

#[tauri::command]
pub fn list_members(query: Option<String>, db: State<Db>) -> CmdResult<Vec<Member>> {
    let conn = db.0.lock().expect("db lock");
    let like = format!(
        "%{}%",
        query.as_deref().map(str::trim).unwrap_or_default()
    );
    // Archived profiles first, then thread-discovered stubs; within each, the
    // most-seen members (by archived post count) lead.
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {} FROM members m WHERE m.username LIKE ?1
             ORDER BY (m.last_crawled_at IS NOT NULL) DESC,
                      posts_downloaded DESC, m.message_count DESC, m.username
             LIMIT 1000",
            db::MEMBER_COLS
        ))
        .map_err(err)?;
    let mut rows = stmt
        .query_map([like], db::map_member)
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    for m in &mut rows {
        if let Some(av) = &m.avatar_url {
            m.avatar_url = Some(rewrite_asset_url(&conn, av));
        }
        if let Some(b) = &m.banner_url {
            m.banner_url = Some(rewrite_asset_url(&conn, b));
        }
    }
    Ok(rows)
}

#[tauri::command]
pub fn get_member(member_id: i64, db: State<Db>) -> CmdResult<Member> {
    let conn = db.0.lock().expect("db lock");
    let mut member = conn
        .query_row(
            &format!("SELECT {} FROM members m WHERE m.id = ?1", db::MEMBER_COLS),
            [member_id],
            db::map_member,
        )
        .optional()
        .map_err(err)?
        .ok_or("Member not found in archive")?;
    if let Some(av) = &member.avatar_url {
        member.avatar_url = Some(rewrite_asset_url(&conn, av));
    }
    if let Some(b) = &member.banner_url {
        member.banner_url = Some(rewrite_asset_url(&conn, b));
    }
    Ok(member)
}

#[tauri::command]
pub fn get_member_about(
    member_id: i64,
    db: State<Db>,
    shared: State<SharedSettings>,
) -> CmdResult<MemberAbout> {
    let base = shared.0.read().expect("settings lock").base_url.clone();
    let conn = db.0.lock().expect("db lock");
    let mut about = conn
        .query_row(
            "SELECT about_you, signature, birthday, website, location, about_me, first_language,
                    primarily_uses, interests, gender, occupation, yahoo, skype, facebook, twitter
             FROM members WHERE id = ?1",
            [member_id],
            |r| {
                Ok(MemberAbout {
                    about_you: r.get(0)?,
                    signature: r.get(1)?,
                    birthday: r.get(2)?,
                    website: r.get(3)?,
                    location: r.get(4)?,
                    about_me: r.get(5)?,
                    first_language: r.get(6)?,
                    primarily_uses: r.get(7)?,
                    interests: r.get(8)?,
                    gender: r.get(9)?,
                    occupation: r.get(10)?,
                    yahoo: r.get(11)?,
                    skype: r.get(12)?,
                    facebook: r.get(13)?,
                    twitter: r.get(14)?,
                    following: Vec::new(),
                    followers: Vec::new(),
                    trophies: Vec::new(),
                    medals: Vec::new(),
                })
            },
        )
        .optional()
        .map_err(err)?
        .ok_or("Member not found in archive")?;

    if let Some(h) = &about.about_you {
        about.about_you = Some(rewrite_bbcode(&conn, &base, h));
    }
    if let Some(h) = &about.signature {
        about.signature = Some(rewrite_bbcode(&conn, &base, h));
    }
    about.following = load_follows(&conn, member_id, "following")?;
    about.followers = load_follows(&conn, member_id, "follower")?;
    about.trophies = load_trophies(&conn, member_id)?;
    about.medals = load_medals(&conn, member_id)?;
    Ok(about)
}

fn load_follows(conn: &Connection, member_id: i64, kind: &str) -> CmdResult<Vec<MemberRef>> {
    let mut stmt = conn
        .prepare(
            "SELECT f.target_id, COALESCE(m.username, f.target_name), m.avatar_url
             FROM member_follows f LEFT JOIN members m ON m.id = f.target_id
             WHERE f.member_id = ?1 AND f.kind = ?2 ORDER BY f.position",
        )
        .map_err(err)?;
    let mut rows = stmt
        .query_map(params![member_id, kind], |r| {
            Ok(MemberRef {
                id: r.get(0)?,
                username: r.get(1)?,
                avatar_url: r.get(2)?,
            })
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    for mr in &mut rows {
        if let Some(av) = &mr.avatar_url {
            mr.avatar_url = Some(rewrite_asset_url(conn, av));
        }
    }
    Ok(rows)
}

fn load_trophies(conn: &Connection, member_id: i64) -> CmdResult<Vec<TrophyRow>> {
    let mut stmt = conn
        .prepare(
            "SELECT mt.trophy_id, t.name, t.value, t.description, mt.awarded_at
             FROM member_trophies mt JOIN trophies t ON t.id = mt.trophy_id
             WHERE mt.member_id = ?1 ORDER BY mt.awarded_at DESC, t.value DESC",
        )
        .map_err(err)?;
    let rows = stmt
        .query_map([member_id], |r| {
            Ok(TrophyRow {
                trophy_id: r.get(0)?,
                name: r.get(1)?,
                value: r.get(2)?,
                description: r.get(3)?,
                awarded_at: r.get(4)?,
            })
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    Ok(rows)
}

fn load_medals(conn: &Connection, member_id: i64) -> CmdResult<Vec<MedalRow>> {
    let mut stmt = conn
        .prepare(
            "SELECT mm.medal_id, md.name, md.image_url, md.description, mm.awarded_at
             FROM member_medals mm JOIN medals md ON md.id = mm.medal_id
             WHERE mm.member_id = ?1 ORDER BY mm.awarded_at DESC, md.name",
        )
        .map_err(err)?;
    let mut rows = stmt
        .query_map([member_id], |r| {
            Ok(MedalRow {
                medal_id: r.get(0)?,
                name: r.get(1)?,
                image_url: r.get(2)?,
                description: r.get(3)?,
                awarded_at: r.get(4)?,
            })
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    for md in &mut rows {
        if let Some(u) = &md.image_url {
            md.image_url = Some(rewrite_asset_url(conn, u));
        }
    }
    Ok(rows)
}

#[tauri::command]
pub fn member_posts(
    member_id: i64,
    page: i64,
    per_page: i64,
    db: State<Db>,
    shared: State<SharedSettings>,
) -> CmdResult<Page<PostWithThread>> {
    let base = shared.0.read().expect("settings lock").base_url.clone();
    let conn = db.0.lock().expect("db lock");
    let per_page = per_page.clamp(1, 100);
    let offset = (page.max(1) - 1) * per_page;

    let total: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM posts WHERE author_id = ?1",
            [member_id],
            |r| r.get(0),
        )
        .map_err(err)?;

    let mut stmt = conn
        .prepare(&format!(
            "SELECT {}, COALESCE(t.title, '') FROM posts p
             LEFT JOIN threads t ON t.id = p.thread_id
             LEFT JOIN members m ON m.id = p.author_id
             WHERE p.author_id = ?1
             ORDER BY p.created_at DESC LIMIT ?2 OFFSET ?3",
            db::POST_COLS_P
        ))
        .map_err(err)?;
    let mut items = stmt
        .query_map(params![member_id, per_page, offset], |r| {
            Ok(PostWithThread {
                post: db::map_post(r)?,
                thread_title: r.get(11)?,
            })
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;

    for item in &mut items {
        item.post.bbcode = rewrite_bbcode(&conn, &base, &item.post.bbcode);
        item.post.attachments = load_post_attachments(&conn, item.post.id);
        item.post.reactions = load_post_reactions(&conn, item.post.id, "post_reactions", "post_id");
    }
    Ok(Page { items, total })
}

fn load_post_attachments(conn: &Connection, post_id: i64) -> Vec<Attachment> {
    load_attachments(conn, post_id, "post_attachments", "post_id")
}

fn load_attachments(conn: &Connection, owner_id: i64, table: &str, id_col: &str) -> Vec<Attachment> {
    let sql = format!(
        "SELECT {} FROM attachments a
         JOIN {table} pa ON pa.attachment_id = a.id
         WHERE pa.{id_col} = ?1 ORDER BY pa.position",
        db::ATTACHMENT_COLS
    );
    let Ok(mut stmt) = conn.prepare(&sql) else {
        return Vec::new();
    };
    let rows = stmt
        .query_map([owner_id], db::map_attachment)
        .map(|it| it.filter_map(|r| r.ok()).collect::<Vec<_>>())
        .unwrap_or_default();
    rows.into_iter()
        .map(|mut a| {
            a.url = rewrite_asset_url(conn, &a.url);
            if let Some(t) = &a.thumb_url {
                a.thumb_url = Some(rewrite_asset_url(conn, t));
            }
            a
        })
        .collect()
}

/// Aggregated reactions for a post/profile post: distinct reaction types with
/// counts (sprite images resolved to local assets), the total and a capped list
/// of reactor names for the "A, B and N others" footer summary.
fn load_post_reactions(conn: &Connection, target_id: i64, table: &str, id_col: &str) -> ReactionInfo {
    let mut info = ReactionInfo::default();
    let types_sql = format!(
        "SELECT r.id, r.name, r.image_url, r.x, r.y, r.w, r.h, r.sized, COUNT(*) AS cnt
         FROM {table} pr JOIN reactions r ON r.id = pr.reaction_id
         WHERE pr.{id_col} = ?1 GROUP BY r.id ORDER BY cnt DESC, r.id"
    );
    if let Ok(mut stmt) = conn.prepare(&types_sql) {
        if let Ok(it) = stmt.query_map([target_id], |r| {
            Ok(ReactionType {
                reaction_id: r.get(0)?,
                name: r.get(1)?,
                image_url: r.get(2)?,
                x: r.get(3)?,
                y: r.get(4)?,
                w: r.get(5)?,
                h: r.get(6)?,
                sized: r.get::<_, i64>(7)? != 0,
                count: r.get(8)?,
            })
        }) {
            info.types = it.filter_map(|r| r.ok()).collect();
        }
    }
    for t in &mut info.types {
        if let Some(u) = &t.image_url {
            t.image_url = Some(rewrite_asset_url(conn, u));
        }
        info.total += t.count;
    }
    let reactors_sql = format!(
        "SELECT m.username FROM {table} pr JOIN members m ON m.id = pr.member_id
         WHERE pr.{id_col} = ?1 ORDER BY pr.reacted_at DESC, pr.member_id LIMIT 12"
    );
    if let Ok(mut stmt) = conn.prepare(&reactors_sql) {
        if let Ok(it) = stmt.query_map([target_id], |r| r.get::<_, String>(0)) {
            info.reactors = it.filter_map(|r| r.ok()).collect();
        }
    }
    info
}

#[tauri::command]
pub fn member_profile_posts(
    member_id: i64,
    page: i64,
    per_page: i64,
    db: State<Db>,
    shared: State<SharedSettings>,
) -> CmdResult<Page<ProfilePost>> {
    let base = shared.0.read().expect("settings lock").base_url.clone();
    let conn = db.0.lock().expect("db lock");
    let per_page = per_page.clamp(1, 100);
    let offset = (page.max(1) - 1) * per_page;

    let total: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM profile_posts WHERE wall_member_id = ?1",
            [member_id],
            |r| r.get(0),
        )
        .map_err(err)?;

    let mut stmt = conn
        .prepare(&format!(
            "SELECT {} FROM profile_posts pp
             LEFT JOIN members m ON m.id = pp.author_id
             WHERE pp.wall_member_id = ?1
             ORDER BY pp.created_at DESC, pp.id DESC LIMIT ?2 OFFSET ?3",
            db::PROFILE_POST_COLS
        ))
        .map_err(err)?;
    let mut items = stmt
        .query_map(params![member_id, per_page, offset], db::map_profile_post)
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    for item in &mut items {
        item.bbcode = rewrite_bbcode(&conn, &base, &item.bbcode);
        if let Some(av) = &item.author_avatar_url {
            item.author_avatar_url = Some(rewrite_asset_url(&conn, av));
        }
        item.attachments =
            load_attachments(&conn, item.id, "profile_post_attachments", "profile_post_id");
        item.reactions =
            load_post_reactions(&conn, item.id, "profile_post_reactions", "profile_post_id");
    }
    Ok(Page { items, total })
}

#[tauri::command]
pub fn reaction_list(
    kind: String,
    target_id: i64,
    db: State<Db>,
) -> CmdResult<Vec<ReactionEntry>> {
    let (table, id_col) = match kind.as_str() {
        "post" => ("post_reactions", "post_id"),
        "profile_post" => ("profile_post_reactions", "profile_post_id"),
        "comment" => ("profile_post_comment_reactions", "comment_id"),
        _ => return Err("Unknown reaction kind".into()),
    };
    let conn = db.0.lock().expect("db lock");
    let sql = format!(
        "SELECT pr.member_id, m.username, m.avatar_url,
                r.id, r.name, r.image_url, r.x, r.y, r.w, r.h, r.sized, pr.reacted_at
         FROM {table} pr JOIN reactions r ON r.id = pr.reaction_id
         LEFT JOIN members m ON m.id = pr.member_id
         WHERE pr.{id_col} = ?1 ORDER BY pr.reacted_at DESC, pr.member_id"
    );
    let mut stmt = conn.prepare(&sql).map_err(err)?;
    let mut rows = stmt
        .query_map([target_id], |r| {
            Ok(ReactionEntry {
                member_id: r.get(0)?,
                member_name: r.get(1)?,
                member_avatar_url: r.get(2)?,
                reaction_id: r.get(3)?,
                reaction_name: r.get(4)?,
                image_url: r.get(5)?,
                x: r.get(6)?,
                y: r.get(7)?,
                w: r.get(8)?,
                h: r.get(9)?,
                sized: r.get::<_, i64>(10)? != 0,
                reacted_at: r.get(11)?,
            })
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    for e in &mut rows {
        if let Some(u) = &e.image_url {
            e.image_url = Some(rewrite_asset_url(&conn, u));
        }
        if let Some(av) = &e.member_avatar_url {
            e.member_avatar_url = Some(rewrite_asset_url(&conn, av));
        }
    }
    Ok(rows)
}

#[tauri::command]
pub fn profile_post_comments(
    profile_post_id: i64,
    db: State<Db>,
    shared: State<SharedSettings>,
) -> CmdResult<Vec<ProfilePostComment>> {
    let base = shared.0.read().expect("settings lock").base_url.clone();
    let conn = db.0.lock().expect("db lock");
    let mut stmt = conn
        .prepare(
            "SELECT c.id, c.profile_post_id, c.author_id, m.username, m.avatar_url,
                    c.created_at, c.bbcode
             FROM profile_post_comments c LEFT JOIN members m ON m.id = c.author_id
             WHERE c.profile_post_id = ?1 ORDER BY c.created_at, c.id",
        )
        .map_err(err)?;
    let mut items = stmt
        .query_map([profile_post_id], |r| {
            Ok(ProfilePostComment {
                id: r.get(0)?,
                profile_post_id: r.get(1)?,
                author_id: r.get(2)?,
                author_name: r.get(3)?,
                author_avatar_url: r.get(4)?,
                created_at: r.get(5)?,
                bbcode: r.get(6)?,
                attachments: Vec::new(),
                reactions: ReactionInfo::default(),
            })
        })
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    for c in &mut items {
        c.bbcode = rewrite_bbcode(&conn, &base, &c.bbcode);
        if let Some(av) = &c.author_avatar_url {
            c.author_avatar_url = Some(rewrite_asset_url(&conn, av));
        }
        c.attachments =
            load_attachments(&conn, c.id, "profile_post_comment_attachments", "comment_id");
        c.reactions =
            load_post_reactions(&conn, c.id, "profile_post_comment_reactions", "comment_id");
    }
    Ok(items)
}

fn rewrite_asset_url(conn: &Connection, url: &str) -> String {
    let local: Option<String> = conn
        .query_row(
            "SELECT local_path FROM assets WHERE url = ?1 AND status = 'done'",
            [url],
            |r| r.get(0),
        )
        .optional()
        .ok()
        .flatten();
    match local {
        Some(path) => format!("asset://local/{}", path.replace('\\', "/")),
        None => url.to_string(),
    }
}

/// Serve-time resolution for stored BBCode: turns `[ATTACH]id[/ATTACH]` into an
/// `[IMG]` of the attachment image, and rewrites `[IMG]` URLs to downloaded
/// local assets (falling back to the absolute remote URL). Smilies are resolved
/// on the frontend via the smilie catalog.
pub fn rewrite_bbcode(conn: &Connection, base: &str, bbcode: &str) -> String {
    static RE_ATTACH: OnceLock<Regex> = OnceLock::new();
    static RE_IMG: OnceLock<Regex> = OnceLock::new();
    let re_attach =
        RE_ATTACH.get_or_init(|| Regex::new(r"\[ATTACH[^\]]*\](\d+)\[/ATTACH\]").unwrap());
    let re_img = RE_IMG.get_or_init(|| Regex::new(r"\[IMG\]([^\[\]]+)\[/IMG\]").unwrap());

    let step1 = re_attach.replace_all(bbcode, |caps: &regex::Captures| {
        let id: i64 = caps[1].parse().unwrap_or(0);
        let url: Option<String> = conn
            .query_row("SELECT url FROM attachments WHERE id = ?1", [id], |r| r.get(0))
            .optional()
            .ok()
            .flatten();
        match url {
            Some(u) => format!("[IMG]{}[/IMG]", rewrite_asset_url(conn, &u)),
            None => caps[0].to_string(),
        }
    });
    re_img
        .replace_all(&step1, |caps: &regex::Captures| {
            let raw = &caps[1];
            if raw.starts_with("asset://local/") {
                return format!("[IMG]{raw}[/IMG]");
            }
            let abs = parse::absolutize(base, raw).unwrap_or_else(|| raw.to_string());
            format!("[IMG]{}[/IMG]", rewrite_asset_url(conn, &abs))
        })
        .to_string()
}

#[tauri::command]
pub fn get_smilies(db: State<Db>) -> CmdResult<Vec<Smilie>> {
    let conn = db.0.lock().expect("db lock");
    let mut stmt = conn
        .prepare(&format!("SELECT {} FROM smilies", db::SMILIE_COLS))
        .map_err(err)?;
    let mut rows = stmt
        .query_map([], db::map_smilie)
        .map_err(err)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(err)?;
    for sm in &mut rows {
        if let Some(u) = &sm.image_url {
            sm.image_url = Some(rewrite_asset_url(&conn, u));
        }
    }
    Ok(rows)
}

#[tauri::command]
pub fn get_misc(db: State<Db>) -> CmdResult<MiscData> {
    let conn = db.0.lock().expect("db lock");
    let mut misc = MiscData::default();

    {
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {} FROM smilies ORDER BY shortname",
                db::SMILIE_COLS
            ))
            .map_err(err)?;
        misc.smilies = stmt
            .query_map([], db::map_smilie)
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        for sm in &mut misc.smilies {
            if let Some(u) = &sm.image_url {
                sm.image_url = Some(rewrite_asset_url(&conn, u));
            }
        }
    }

    {
        let mut stmt = conn
            .prepare(
                "SELECT r.id, r.name, r.image_url, r.x, r.y, r.w, r.h, r.sized,
                        (SELECT COUNT(*) FROM post_reactions pr WHERE pr.reaction_id = r.id)
                      + (SELECT COUNT(*) FROM profile_post_reactions ppr WHERE ppr.reaction_id = r.id)
                      + (SELECT COUNT(*) FROM profile_post_comment_reactions ppcr WHERE ppcr.reaction_id = r.id)
                        AS used_count
                 FROM reactions r ORDER BY used_count DESC, r.id",
            )
            .map_err(err)?;
        misc.reactions = stmt
            .query_map([], |r| {
                Ok(ReactionDef {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    image_url: r.get(2)?,
                    x: r.get(3)?,
                    y: r.get(4)?,
                    w: r.get(5)?,
                    h: r.get(6)?,
                    sized: r.get::<_, i64>(7)? != 0,
                    used_count: r.get(8)?,
                })
            })
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        for rx in &mut misc.reactions {
            if let Some(u) = &rx.image_url {
                rx.image_url = Some(rewrite_asset_url(&conn, u));
            }
        }
    }

    {
        let mut stmt = conn
            .prepare(
                "SELECT md.id, md.name, md.image_url, md.description,
                        (SELECT COUNT(*) FROM member_medals mm WHERE mm.medal_id = md.id) AS awarded
                 FROM medals md ORDER BY awarded DESC, md.name",
            )
            .map_err(err)?;
        misc.medals = stmt
            .query_map([], |r| {
                Ok(MedalCatalog {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    image_url: r.get(2)?,
                    description: r.get(3)?,
                    awarded_count: r.get(4)?,
                })
            })
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        for md in &mut misc.medals {
            if let Some(u) = &md.image_url {
                md.image_url = Some(rewrite_asset_url(&conn, u));
            }
        }
    }

    {
        let mut stmt = conn
            .prepare(
                "SELECT t.id, t.name, t.value, t.description,
                        (SELECT COUNT(*) FROM member_trophies mt WHERE mt.trophy_id = t.id) AS awarded
                 FROM trophies t ORDER BY t.value DESC, awarded DESC, t.name",
            )
            .map_err(err)?;
        misc.trophies = stmt
            .query_map([], |r| {
                Ok(TrophyCatalog {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    value: r.get(2)?,
                    description: r.get(3)?,
                    awarded_count: r.get(4)?,
                })
            })
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
    }

    {
        let mut stmt = conn
            .prepare(
                "SELECT b.id, b.image_url,
                        (SELECT COUNT(*) FROM members m WHERE m.banner_id = b.id) AS members
                 FROM banners b ORDER BY members DESC, b.id",
            )
            .map_err(err)?;
        misc.banners = stmt
            .query_map([], |r| {
                Ok(BannerCatalog {
                    id: r.get(0)?,
                    image_url: r.get(1)?,
                    member_count: r.get(2)?,
                })
            })
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        for b in &mut misc.banners {
            if let Some(u) = &b.image_url {
                b.image_url = Some(rewrite_asset_url(&conn, u));
            }
        }
    }

    Ok(misc)
}

#[derive(Serialize)]
pub struct EmoteExport {
    pub emotes: i64,
    pub images: i64,
    pub missing: i64,
    pub path: String,
}

struct EmoteRow {
    shortname: String,
    name: Option<String>,
    is_sprite: bool,
    x: i64,
    y: i64,
    w: i64,
    h: i64,
    sized: bool,
    local_path: Option<String>,
}

/// Writes every catalogued emote to a zip at `dest`: an `images/` folder with
/// the artwork (direct images and the shared sprite sheets, each stored once)
/// and a `manifest.json` mapping each shortcode to its image and — for sprite
/// emotes — the slice coordinates into that sheet. Emotes whose image was never
/// downloaded are still listed, with a null image.
#[tauri::command]
pub fn export_emotes(
    dest: String,
    db: State<Db>,
    shared: State<SharedSettings>,
) -> CmdResult<EmoteExport> {
    use std::io::Write;

    let archive_dir = shared.0.read().expect("settings lock").archive_dir.clone();

    // Read the catalog, then release the db lock before the (slower) file I/O.
    let rows: Vec<EmoteRow> = {
        let conn = db.0.lock().expect("db lock");
        let mut stmt = conn
            .prepare(
                "SELECT s.shortname, s.name, s.is_sprite, s.x, s.y, s.w, s.h, s.sized,
                        (SELECT a.local_path FROM assets a
                         WHERE a.url = s.image_url AND a.status = 'done') AS local_path
                 FROM smilies s ORDER BY s.shortname",
            )
            .map_err(err)?;
        let out = stmt
            .query_map([], |r| {
                Ok(EmoteRow {
                    shortname: r.get(0)?,
                    name: r.get(1)?,
                    is_sprite: r.get::<_, i64>(2)? != 0,
                    x: r.get(3)?,
                    y: r.get(4)?,
                    w: r.get(5)?,
                    h: r.get(6)?,
                    sized: r.get::<_, i64>(7)? != 0,
                    local_path: r.get(8)?,
                })
            })
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        out
    };

    let file = std::fs::File::create(&dest).map_err(err)?;
    let mut zip = zip::ZipWriter::new(file);
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

    // Each distinct source file is written once (sprite emotes share a sheet);
    // `added` maps a local path to the zip entry it was stored as.
    let mut added: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut entries: Vec<serde_json::Value> = Vec::new();
    let mut images = 0i64;
    let mut missing = 0i64;

    for row in &rows {
        let image = match &row.local_path {
            Some(rel) if added.contains_key(rel) => added.get(rel).cloned(),
            Some(rel) => match std::fs::read(std::path::Path::new(&archive_dir).join(rel)) {
                Ok(bytes) => {
                    let base = std::path::Path::new(rel)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("image.bin");
                    let entry = format!("images/{base}");
                    zip.start_file(&entry, opts).map_err(err)?;
                    zip.write_all(&bytes).map_err(err)?;
                    added.insert(rel.clone(), entry.clone());
                    images += 1;
                    Some(entry)
                }
                Err(_) => {
                    missing += 1;
                    None
                }
            },
            None => {
                missing += 1;
                None
            }
        };

        let sprite = if row.is_sprite {
            serde_json::json!({ "x": row.x, "y": row.y, "w": row.w, "h": row.h, "sized": row.sized })
        } else {
            serde_json::Value::Null
        };
        entries.push(serde_json::json!({
            "shortcode": row.shortname,
            "name": row.name,
            "image": image,
            "sprite": sprite,
        }));
    }

    let manifest = serde_json::json!({
        "generator": "RMW Archive",
        "generated_at": db::now(),
        "count": rows.len(),
        "note": "Sprite emotes are slices of a shared sheet: `image` is the sheet, \
                 x/y are the CSS background-position, w/h the cell size, and \
                 sized=true means background-size:100%. Direct-image emotes map 1:1.",
        "emotes": entries,
    });
    zip.start_file("manifest.json", opts).map_err(err)?;
    zip.write_all(serde_json::to_string_pretty(&manifest).map_err(err)?.as_bytes())
        .map_err(err)?;

    let readme = "RMW Archive - emote export\n\n\
        images/        the emote artwork (direct images and the shared sprite sheets)\n\
        manifest.json  every catalogued emote: its shortcode, name, image file, and\n\
                       - for sprite emotes - the slice coordinates into that sheet.\n\n\
        Emotes whose artwork was not downloaded locally are listed with a null image.\n";
    zip.start_file("README.txt", opts).map_err(err)?;
    zip.write_all(readme.as_bytes()).map_err(err)?;

    zip.finish().map_err(err)?;

    Ok(EmoteExport {
        emotes: rows.len() as i64,
        images,
        missing,
        path: dest,
    })
}
