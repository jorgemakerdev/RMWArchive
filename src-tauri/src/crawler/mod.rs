//! Crawl engine: a single background worker that drains the persistent
//! `crawl_queue` table one job at a time, with a politeness gap between every
//! HTTP request. Jobs re-enter the queue on failure (up to `max_retries`).

pub mod assets;
pub mod bbcode;
pub mod client;
pub mod parse;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use rusqlite::{params, Connection};
use tauri::{AppHandle, Emitter};
use tokio::sync::mpsc;

use crate::db;
use crate::models::{EngineState, QueueItem};
use crate::settings::{self, Settings};

#[derive(Debug)]
pub enum EngineCmd {
    SetRunning(bool),
    Wake,
}

#[derive(Clone)]
pub struct Engine {
    pub tx: mpsc::UnboundedSender<EngineCmd>,
    pub status: Arc<Mutex<(bool, Option<String>)>>,
}

impl Engine {
    pub fn set_running(&self, run: bool) {
        let _ = self.tx.send(EngineCmd::SetRunning(run));
    }
    pub fn wake(&self) {
        let _ = self.tx.send(EngineCmd::Wake);
    }
    pub fn snapshot(&self) -> (bool, Option<String>) {
        self.status.lock().expect("engine status lock").clone()
    }
    /// Overwrites the reported status. The `engine_set_running` command uses this
    /// to reflect a pause/resume the instant it's requested — before the loop,
    /// which may be blocked on the in-flight job, gets to process it.
    pub fn mark(&self, running: bool, current: Option<String>) {
        *self.status.lock().expect("engine status lock") = (running, current);
    }
}

pub fn start(app: AppHandle, db_path: PathBuf) -> Engine {
    let (tx, rx) = mpsc::unbounded_channel();
    let status = Arc::new(Mutex::new((false, None::<String>)));
    let engine = Engine {
        tx,
        status: status.clone(),
    };
    // The engine keeps a rusqlite Connection (not Sync) alive across awaits,
    // so it runs on its own thread with a single-threaded runtime.
    std::thread::Builder::new()
        .name("crawl-engine".into())
        .spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("engine runtime");
            rt.block_on(run_loop(app, db_path, rx, status));
        })
        .expect("spawn engine thread");
    engine
}

fn set_status(status: &Arc<Mutex<(bool, Option<String>)>>, running: bool, current: Option<String>) {
    *status.lock().expect("engine status lock") = (running, current);
}

fn emit_state(app: &AppHandle, conn: &Connection, running: bool, current: Option<String>) {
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

fn log(app: &AppHandle, conn: &Connection, level: &str, message: &str) {
    db::add_log(conn, level, message);
    let _ = app.emit(
        "log",
        crate::models::LogEntry {
            id: 0,
            at: db::now(),
            level: level.to_string(),
            message: message.to_string(),
        },
    );
}

async fn run_loop(
    app: AppHandle,
    db_path: PathBuf,
    mut rx: mpsc::UnboundedReceiver<EngineCmd>,
    status: Arc<Mutex<(bool, Option<String>)>>,
) {
    let conn = match db::open(&db_path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Crawler engine could not open the database: {e}");
            return;
        }
    };
    let mut http = client::PoliteClient::new(&Settings::default().user_agent);
    let mut running = false;

    loop {
        // Apply any queued commands without blocking.
        loop {
            match rx.try_recv() {
                Ok(EngineCmd::SetRunning(r)) => running = r,
                Ok(EngineCmd::Wake) => {}
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return,
            }
        }

        if !running {
            set_status(&status, false, None);
            emit_state(&app, &conn, false, None);
            match rx.recv().await {
                Some(EngineCmd::SetRunning(r)) => {
                    running = r;
                    if running {
                        log(&app, &conn, "info", "Crawler resumed.");
                        emit_state(&app, &conn, true, None);
                    }
                }
                Some(EngineCmd::Wake) => {}
                None => return,
            }
            continue;
        }

        let job = match db::next_job(&conn) {
            Ok(Some(job)) => job,
            Ok(None) => {
                set_status(&status, true, None);
                emit_state(&app, &conn, true, None);
                tokio::select! {
                    cmd = rx.recv() => match cmd {
                        Some(EngineCmd::SetRunning(r)) => running = r,
                        Some(EngineCmd::Wake) => {}
                        None => return,
                    },
                    _ = tokio::time::sleep(std::time::Duration::from_secs(3)) => {}
                }
                continue;
            }
            Err(e) => {
                log(&app, &conn, "error", &format!("Queue read failed: {e}"));
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                continue;
            }
        };

        let label = job
            .label
            .clone()
            .unwrap_or_else(|| format!("{} {}", job.kind, job.url));
        let _ = db::mark_job(&conn, job.id, "in_progress", None);
        set_status(&status, true, Some(label.clone()));
        emit_state(&app, &conn, true, Some(label.clone()));

        let settings = settings::load(&conn);
        match run_job(&conn, &mut http, &settings, &job).await {
            Ok(summary) => {
                let _ = db::mark_job(&conn, job.id, "done", None);
                log(&app, &conn, "info", &format!("{label}: {summary}"));
            }
            Err(e) => {
                if (job.retries as u32) + 1 >= settings.max_retries.max(1) {
                    let _ = db::mark_job(&conn, job.id, "failed", Some(&e));
                    log(&app, &conn, "error", &format!("{label}: failed — {e}"));
                } else {
                    let _ = db::requeue_job(&conn, job.id, &e);
                    log(
                        &app,
                        &conn,
                        "warn",
                        &format!("{label}: retrying ({}) — {e}", job.retries + 1),
                    );
                }
                // Avoid a hot loop when the same job keeps failing fast.
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            }
        }
        // Apply a pause/resume requested while the job ran before reporting the
        // post-job state, so the UI settles straight on "paused" instead of
        // briefly flashing back to "running".
        loop {
            match rx.try_recv() {
                Ok(EngineCmd::SetRunning(r)) => running = r,
                Ok(EngineCmd::Wake) => {}
                Err(mpsc::error::TryRecvError::Empty) => break,
                Err(mpsc::error::TryRecvError::Disconnected) => return,
            }
        }
        emit_state(&app, &conn, running, None);
        let _ = app.emit("data-changed", ());
    }
}

async fn run_job(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    match job.kind.as_str() {
        "root" => job_root(conn, http, s, job).await,
        "category" => job_category(conn, http, s, job).await,
        "forum" => job_forum(conn, http, s, job).await,
        "thread" => job_thread(conn, http, s, job).await,
        "member" => job_member(conn, http, s, job).await,
        "member_about" => job_member_about(conn, http, s, job).await,
        "member_medals" => job_member_medals(conn, http, s, job).await,
        "member_profileposts" => job_member_profileposts(conn, http, s, job).await,
        "ppcomments" => job_ppcomments(conn, http, s, job).await,
        "member_search" => job_member_search(conn, http, s, job).await,
        "reactions" => job_reactions(conn, http, s, job).await,
        "asset" => job_asset(conn, http, s, job).await,
        other => Err(format!("Unknown job kind '{other}'")),
    }
}

#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Default)]
struct MemberOpts {
    /// Profile-post crawl depth: 0 = none, 1 = posts only, 2 = posts + comments.
    #[serde(default)]
    profile_posts: u8,
    #[serde(default)]
    want_posts: bool,
}

impl MemberOpts {
    fn from_job(job: &QueueItem) -> Self {
        job.meta
            .as_deref()
            .and_then(|m| serde_json::from_str(m).ok())
            .unwrap_or_default()
    }
    fn json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{}".into())
    }
    fn want_profile_posts(&self) -> bool {
        self.profile_posts >= 1
    }

    fn want_comments(&self) -> bool {
        self.profile_posts >= 2
    }
}

fn upsert_category(conn: &Connection, c: &parse::ParsedCategory, t: i64) -> Result<(), String> {
    conn.execute(
        "INSERT INTO categories(id, parent_category_id, title, description, url, position,
                                last_crawled_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET
             parent_category_id = COALESCE(excluded.parent_category_id, categories.parent_category_id),
             title = excluded.title,
             description = COALESCE(excluded.description, categories.description),
             url = excluded.url, position = excluded.position,
             last_crawled_at = excluded.last_crawled_at",
        params![
            c.id,
            c.parent_category_id,
            c.title,
            c.description,
            c.url,
            c.position,
            t
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

fn upsert_forum(conn: &Connection, f: &parse::ParsedForum) -> Result<(), String> {
    conn.execute(
        "INSERT INTO forums(id, category_id, parent_forum_id, title, description, url,
                            thread_count, message_count, position)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(id) DO UPDATE SET
             category_id = COALESCE(excluded.category_id, forums.category_id),
             parent_forum_id = COALESCE(excluded.parent_forum_id, forums.parent_forum_id),
             title = excluded.title,
             description = COALESCE(excluded.description, forums.description),
             url = excluded.url, thread_count = excluded.thread_count,
             message_count = excluded.message_count, position = excluded.position",
        params![
            f.id,
            f.category_id,
            f.parent_forum_id,
            f.title,
            f.description,
            f.url,
            f.thread_count,
            f.message_count,
            f.position
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Fills missing member data without overwriting an archived profile.
fn upsert_member_stub(
    conn: &Connection,
    base: &str,
    id: i64,
    name: Option<&str>,
    user_title: Option<&str>,
    avatar_url: Option<&str>,
) -> Result<(), String> {
    let Some(name) = name else { return Ok(()) };
    let url = format!("{base}/members/{id}/");
    conn.execute(
        "INSERT INTO members(id, username, user_title, avatar_url, url, discovered_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET
             username = excluded.username,
             user_title = COALESCE(members.user_title, excluded.user_title),
             avatar_url = COALESCE(members.avatar_url, excluded.avatar_url)",
        params![id, name, user_title, avatar_url, url, db::now()],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

async fn job_root(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    let html = http
        .get_text(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    let list = parse::parse_root(&html, &s.base_url);
    if list.forums.is_empty() && list.categories.is_empty() {
        return Err("No forum or category nodes found on root page".into());
    }
    if s.save_raw_html && !s.archive_dir.is_empty() {
        assets::save_raw_page(&s.archive_dir, "raw/root.html", &html);
    }
    let t = db::now();
    for c in &list.categories {
        upsert_category(conn, c, t)?;
    }
    for f in &list.forums {
        upsert_forum(conn, f)?;
    }
    // Crawl each category's own page so its full forum list (including those
    // only shown as flat links on the root) is captured.
    let mut queued_cats = 0;
    for c in &list.categories {
        if parse::category_id_from_url(&c.url).is_some() {
            let url = format!("{}/categories/{}/", s.base_url, c.id);
            if db::enqueue(conn, &url, "category", &format!("Category: {}", c.title), 9, true)
                .map_err(|e| e.to_string())?
            {
                queued_cats += 1;
            }
        }
    }
    Ok(format!(
        "discovered {} categories, {} forums ({} category pages queued)",
        list.categories.len(),
        list.forums.len(),
        queued_cats
    ))
}

async fn job_category(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    let category_id =
        parse::category_id_from_url(&job.url).ok_or_else(|| "No category ID in URL".to_string())?;
    let html = http
        .get_text(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    let list = parse::parse_node_list(&html, &s.base_url, Some(category_id));
    if s.save_raw_html && !s.archive_dir.is_empty() {
        assets::save_raw_page(
            &s.archive_dir,
            &format!("raw/categories/{category_id}.html"),
            &html,
        );
    }
    let t = db::now();
    for c in &list.categories {
        upsert_category(conn, c, t)?;
    }
    for f in &list.forums {
        upsert_forum(conn, f)?;
    }
    let mut queued_cats = 0;
    for c in &list.categories {
        if c.id != category_id && parse::category_id_from_url(&c.url).is_some() {
            let url = format!("{}/categories/{}/", s.base_url, c.id);
            if db::enqueue(conn, &url, "category", &format!("Category: {}", c.title), 9, true)
                .map_err(|e| e.to_string())?
            {
                queued_cats += 1;
            }
        }
    }
    conn.execute(
        "UPDATE categories SET last_crawled_at = ?2 WHERE id = ?1",
        params![category_id, t],
    )
    .map_err(|e| e.to_string())?;
    Ok(format!(
        "category {category_id}: {} forums, {} sub-categories queued",
        list.forums.len(),
        queued_cats
    ))
}

async fn job_forum(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    let forum_id =
        parse::forum_id_from_url(&job.url).ok_or_else(|| "No forum ID in URL".to_string())?;
    let page = parse::page_from_url(&job.url);
    let html = http
        .get_text(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    let parsed = parse::parse_forum_page(&html, &s.base_url);
    if s.save_raw_html && !s.archive_dir.is_empty() {
        assets::save_raw_page(
            &s.archive_dir,
            &format!("raw/forums/{forum_id}/page-{page}.html"),
            &html,
        );
    }

    let mut new_threads = 0;
    for item in &parsed.items {
        if let Some(aid) = item.author_id {
            upsert_member_stub(conn, &s.base_url, aid, item.author_name.as_deref(), None, None)?;
        }
        conn.execute(
            "INSERT INTO threads(id, forum_id, title, prefix, url, author_id, created_at,
                                 reply_count, view_count, is_sticky, is_locked)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT(id) DO UPDATE SET forum_id = excluded.forum_id, title = excluded.title,
                 prefix = COALESCE(excluded.prefix, threads.prefix),
                 url = excluded.url, author_id = COALESCE(excluded.author_id, threads.author_id),
                 reply_count = excluded.reply_count, view_count = excluded.view_count,
                 is_sticky = excluded.is_sticky, is_locked = excluded.is_locked",
            params![
                item.id,
                forum_id,
                item.title,
                item.prefix,
                item.url,
                item.author_id,
                item.created_at,
                item.reply_count,
                item.view_count,
                item.is_sticky as i64,
                item.is_locked as i64
            ],
        )
        .map_err(|e| e.to_string())?;

        // Crawl threads not yet archived (last-post timestamps are no longer
        // stored, so re-crawl for updates is a manual re-archive).
        let needs_crawl: bool = conn
            .query_row(
                "SELECT last_crawled_at IS NULL FROM threads WHERE id = ?1",
                [item.id],
                |r| r.get(0),
            )
            .unwrap_or(true);
        if needs_crawl {
            let url = format!("{}/threads/{}/", s.base_url, item.id);
            if db::enqueue(conn, &url, "thread", &format!("Thread: {}", item.title), 7, true)
                .map_err(|e| e.to_string())?
            {
                new_threads += 1;
            }
        }
    }

    if let Some(title) = &parsed.forum_title {
        conn.execute(
            "UPDATE forums SET title = ?2, last_crawled_at = ?3 WHERE id = ?1",
            params![forum_id, title, db::now()],
        )
        .map_err(|e| e.to_string())?;
    } else {
        conn.execute(
            "UPDATE forums SET last_crawled_at = ?2 WHERE id = ?1",
            params![forum_id, db::now()],
        )
        .map_err(|e| e.to_string())?;
    }

    // Subforums (forums nested inside this forum) are only listed on the
    // forum's own page, so discover them here — the root/category passes never
    // see them. They inherit the parent's category and are queued for crawling,
    // which recurses to any depth.
    let mut new_subforums = 0;
    if page == 1 {
        let parent_category: Option<i64> = conn
            .query_row(
                "SELECT category_id FROM forums WHERE id = ?1",
                [forum_id],
                |r| r.get::<_, Option<i64>>(0),
            )
            .ok()
            .flatten();
        for sf in parse::parse_subforums(&html, &s.base_url, forum_id) {
            let sub = parse::ParsedForum {
                category_id: parent_category,
                ..sf
            };
            upsert_forum(conn, &sub)?;
            let url = format!("{}/forums/{}/", s.base_url, sub.id);
            if db::enqueue(conn, &url, "forum", &format!("Forum: {}", sub.title), 8, true)
                .map_err(|e| e.to_string())?
            {
                new_subforums += 1;
            }
        }
    }

    if parsed.has_next {
        let next = format!("{}/forums/{}/page-{}", s.base_url, forum_id, page + 1);
        let label = parsed
            .forum_title
            .clone()
            .unwrap_or_else(|| format!("forum {forum_id}"));
        db::enqueue(
            conn,
            &next,
            "forum",
            &format!("Forum: {} — page {}", label, page + 1),
            6,
            true,
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(format!(
        "page {page}: {} threads listed, {} queued{}",
        parsed.items.len(),
        new_threads,
        if new_subforums > 0 {
            format!(", {new_subforums} subforums")
        } else {
            String::new()
        }
    ))
}

async fn job_thread(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    let thread_id =
        parse::thread_id_from_url(&job.url).ok_or_else(|| "No thread ID in URL".to_string())?;
    let page = parse::page_from_url(&job.url);
    let html = http
        .get_text(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    let parsed = parse::parse_thread_page(&html, &s.base_url);
    if parsed.posts.is_empty() {
        return Err("No posts found on page".into());
    }
    if s.save_raw_html && !s.archive_dir.is_empty() {
        assets::save_raw_page(
            &s.archive_dir,
            &format!("raw/threads/{thread_id}/page-{page}.html"),
            &html,
        );
    }

    // Direct thread crawls seed the forum and thread rows needed by the viewer.
    if let (Some(fid), Some(ftitle)) = (parsed.forum_id, parsed.forum_title.as_ref()) {
        conn.execute(
            "INSERT OR IGNORE INTO forums(id, title, url) VALUES(?1, ?2, ?3)",
            params![fid, ftitle, format!("{}/forums/{}/", s.base_url, fid)],
        )
        .map_err(|e| e.to_string())?;
    }
    conn.execute(
        "INSERT INTO threads(id, forum_id, title, prefix, url, author_id, created_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET
             title = COALESCE(excluded.title, threads.title),
             prefix = COALESCE(excluded.prefix, threads.prefix),
             forum_id = COALESCE(excluded.forum_id, threads.forum_id),
             author_id = COALESCE(excluded.author_id, threads.author_id),
             created_at = COALESCE(excluded.created_at, threads.created_at)",
        params![
            thread_id,
            parsed.forum_id,
            parsed.title.clone().unwrap_or_else(|| format!("Thread {thread_id}")),
            parsed.prefix,
            format!("{}/threads/{}/", s.base_url, thread_id),
            parsed.starter_id,
            parsed.started_at
        ],
    )
    .map_err(|e| e.to_string())?;

    if !parsed.tags.is_empty() {
        conn.execute("DELETE FROM thread_tags WHERE thread_id = ?1", [thread_id])
            .map_err(|e| e.to_string())?;
        for (pos, tag) in parsed.tags.iter().enumerate() {
            conn.execute(
                "INSERT OR IGNORE INTO thread_tags(thread_id, tag, position) VALUES(?1, ?2, ?3)",
                params![thread_id, tag, pos as i64],
            )
            .map_err(|e| e.to_string())?;
        }
    }

    if let Some(sid) = parsed.starter_id {
        upsert_member_stub(conn, &s.base_url, sid, parsed.starter_name.as_deref(), None, None)?;
    }

    let t = db::now();
    let css_url = first_css_url(&html, &s.base_url);
    for post in &parsed.posts {
        if let Some(aid) = post.author_id {
            upsert_member_stub(
                conn,
                &s.base_url,
                aid,
                post.author_name.as_deref(),
                post.author_title.as_deref(),
                post.avatar_url.as_deref(),
            )?;
        }
        // Reconstruct unavailable source BBCode while collecting referenced assets.
        let bbcode = process_bbwrapper(conn, http, s, css_url.as_deref(), &post.bbwrapper_html).await;
        conn.execute(
            "INSERT INTO posts(id, thread_id, position, author_id, created_at, edited_at,
                               bbcode, fetched_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET position = excluded.position,
                 author_id = excluded.author_id,
                 created_at = excluded.created_at, edited_at = excluded.edited_at,
                 bbcode = excluded.bbcode, fetched_at = excluded.fetched_at",
            params![
                post.id,
                thread_id,
                post.position,
                post.author_id,
                post.created_at,
                post.edited_at,
                bbcode,
                t
            ],
        )
        .map_err(|e| e.to_string())?;

        store_attachments(conn, s, post.id, &post.attachments);

        // Queue the post's reaction list (only when it actually has reactions).
        // Mode: 0 = never, 1 = only the thread's first post, 2 = every post.
        let want_post_reactions = match s.post_reactions_mode {
            0 => false,
            1 => post.position == 1,
            _ => true,
        };
        if want_post_reactions {
            if let Some(rurl) = &post.reactions_url {
                db::enqueue(
                    conn,
                    rurl,
                    "reactions",
                    &format!("Reactions: post #{}", post.position),
                    1,
                    false,
                )
                .map_err(|e| e.to_string())?;
            }
        }

        if s.download_avatars {
            if let Some(av) = &post.avatar_url {
                enqueue_asset(conn, s, av, "avatar");
            }
        }
    }

    let done_pages = if parsed.has_next { page } else { parsed.page_count.max(page) };
    conn.execute(
        "UPDATE threads SET page_count = ?2, pages_crawled = MAX(pages_crawled, ?3),
             last_crawled_at = CASE WHEN ?4 THEN ?5 ELSE last_crawled_at END
         WHERE id = ?1",
        params![
            thread_id,
            parsed.page_count.max(page) as i64,
            done_pages as i64,
            !parsed.has_next,
            t
        ],
    )
    .map_err(|e| e.to_string())?;

    // last_post_id = highest-position post crawled so far (the real last post
    // once the final page is reached). Cheaper than following /latest per thread.
    conn.execute(
        "UPDATE threads SET last_post_id =
             (SELECT id FROM posts WHERE thread_id = ?1 ORDER BY position DESC, id DESC LIMIT 1)
         WHERE id = ?1",
        params![thread_id],
    )
    .map_err(|e| e.to_string())?;

    // Derive a reply count from the highest post number seen (XenForo numbers
    // posts #1..#N). Only raises the value, so the forum-listing count wins if
    // it is already higher.
    conn.execute(
        "UPDATE threads SET reply_count = MAX(reply_count,
             (SELECT MAX(position) - 1 FROM posts WHERE thread_id = ?1))
         WHERE id = ?1",
        params![thread_id],
    )
    .map_err(|e| e.to_string())?;

    if s.auto_archive_thread_members {
        let mut ids: Vec<i64> = parsed.posts.iter().filter_map(|p| p.author_id).collect();
        if let Some(sid) = parsed.starter_id {
            ids.push(sid);
        }
        ids.sort_unstable();
        ids.dedup();
        for aid in ids {
            let archived: bool = conn
                .query_row(
                    "SELECT last_crawled_at IS NOT NULL FROM members WHERE id = ?1",
                    [aid],
                    |r| r.get(0),
                )
                .unwrap_or(false);
            if !archived {
                let url = format!("{}/members/{}/", s.base_url, aid);
                db::enqueue(conn, &url, "member", &format!("Member #{aid} (auto)"), 2, false)
                    .map_err(|e| e.to_string())?;
            }
        }
    }

    if parsed.has_next {
        let next = format!("{}/threads/{}/page-{}", s.base_url, thread_id, page + 1);
        let label = parsed
            .title
            .clone()
            .unwrap_or_else(|| format!("thread {thread_id}"));
        db::enqueue(
            conn,
            &next,
            "thread",
            &format!("Thread: {} — page {}", label, page + 1),
            8,
            true,
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(format!(
        "page {page}/{}: {} posts saved",
        parsed.page_count.max(page),
        parsed.posts.len()
    ))
}

async fn job_member(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    let html = http
        .get_text(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    let member = parse::parse_member_page(&html, &s.base_url, &job.url)
        .ok_or_else(|| "Member page could not be parsed (private or removed)".to_string())?;
    if s.save_raw_html && !s.archive_dir.is_empty() {
        assets::save_raw_page(
            &s.archive_dir,
            &format!("raw/members/{}/profile.html", member.id),
            &html,
        );
    }
    let banner_id = store_banner(conn, s, member.banner.as_ref());

    conn.execute(
        "INSERT INTO members(id, username, user_title, location, joined_at, last_seen_at,
                             message_count, reaction_score, points, avatar_url, url,
                             is_staff, banner_id, medal_count, last_crawled_at)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT(id) DO UPDATE SET username = excluded.username,
             user_title = excluded.user_title, location = excluded.location,
             joined_at = COALESCE(excluded.joined_at, members.joined_at),
             last_seen_at = COALESCE(excluded.last_seen_at, members.last_seen_at),
             message_count = excluded.message_count, reaction_score = excluded.reaction_score,
             points = excluded.points, avatar_url = excluded.avatar_url, url = excluded.url,
             is_staff = excluded.is_staff, banner_id = excluded.banner_id,
             medal_count = excluded.medal_count, last_crawled_at = excluded.last_crawled_at",
        params![
            member.id,
            member.username,
            member.user_title,
            member.location,
            member.joined_at,
            member.last_seen_at,
            member.message_count,
            member.reaction_score,
            member.points,
            member.avatar_url,
            job.url,
            member.is_staff as i64,
            banner_id,
            member.medal_count,
            db::now()
        ],
    )
    .map_err(|e| e.to_string())?;

    if s.download_avatars {
        if let Some(av) = &member.avatar_url {
            enqueue_asset(conn, s, av, "avatar");
        }
    }

    // Medal details are exposed on a separate page.
    if member.medal_count > 0 {
        let medals_url = format!("{}medals", ensure_trailing_slash(&job.url));
        db::enqueue(
            conn,
            &medals_url,
            "member_medals",
            &format!("Medals: {}", member.username),
            8,
            true,
        )
        .map_err(|e| e.to_string())?;
    }

    let opts = MemberOpts::from_job(job);
    let mut extra = String::new();

    if opts.want_profile_posts() {
        let (posts, has_next) = parse::parse_profile_posts(&html, &s.base_url);
        let css_url = first_css_url(&html, &s.base_url);
        let n = store_profile_posts(
            conn,
            http,
            s,
            css_url.as_deref(),
            member.id,
            &posts,
            opts.want_comments(),
        )
        .await;
        extra.push_str(&format!(", {n} profile posts"));
        // Walk every wall page; the member profile-post wall can run to many
        // pages, so follow pageNav-jump--next to the end (no page cap).
        if has_next {
            let url = format!("{}/members/{}/page-2", s.base_url, member.id);
            db::enqueue_meta(
                conn,
                &url,
                "member_profileposts",
                &format!("Profile posts: {} — page 2", member.username),
                Some(&opts.json()),
                7,
                true,
            )
            .map_err(|e| e.to_string())?;
        }
    }

    if opts.want_posts {
        let url = format!("{}/search/member?user_id={}", s.base_url, member.id);
        db::enqueue_meta(
            conn,
            &url,
            "member_search",
            &format!("Posts of {}", member.username),
            Some(&opts.json()),
            6,
            true,
        )
        .map_err(|e| e.to_string())?;
        extra.push_str(", posts queued");
    }

    let about_url = format!("{}about", ensure_trailing_slash(&job.url));
    db::enqueue(
        conn,
        &about_url,
        "member_about",
        &format!("About: {}", member.username),
        9,
        true,
    )
    .map_err(|e| e.to_string())?;

    Ok(format!("archived profile of {}{extra}", member.username))
}

/// De-renders profile (wall) posts to BBCode, storing them and queuing assets.
/// `wall_member_id` owns the wall; each post's author (poster) is recorded as a
/// member stub so their name/avatar can be derived at read time.
async fn store_profile_posts(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    css_url: Option<&str>,
    wall_member_id: i64,
    posts: &[parse::ParsedProfilePost],
    crawl_comments: bool,
) -> usize {
    let t = db::now();
    let mut n = 0;
    for p in posts {
        if let Some(aid) = p.author_id {
            let _ = upsert_member_stub(
                conn,
                &s.base_url,
                aid,
                p.author_name.as_deref(),
                None,
                p.avatar_url.as_deref(),
            );
            if s.download_avatars {
                if let Some(av) = &p.avatar_url {
                    enqueue_asset(conn, s, av, "avatar");
                }
            }
        }
        let url = format!("{}/profile-posts/{}/", s.base_url, p.id);
        let bbcode = process_bbwrapper(conn, http, s, css_url, &p.html).await;
        let res = conn.execute(
            "INSERT INTO profile_posts(id, wall_member_id, author_id, created_at, bbcode, url, fetched_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(id) DO UPDATE SET bbcode = excluded.bbcode,
                 author_id = COALESCE(excluded.author_id, profile_posts.author_id),
                 created_at = COALESCE(excluded.created_at, profile_posts.created_at),
                 fetched_at = excluded.fetched_at",
            params![p.id, wall_member_id, p.author_id, p.created_at, bbcode, url, t],
        );
        if res.is_ok() {
            n += 1;
        }
        store_attachments_into(
            conn,
            s,
            p.id,
            "profile_post_attachments",
            "profile_post_id",
            &p.attachments,
        );
        if s.profile_post_reactions_mode >= 1 {
            if let Some(rurl) = &p.reactions_url {
                let _ = db::enqueue(
                    conn,
                    rurl,
                    "reactions",
                    &format!("Reactions: profile post {}", p.id),
                    1,
                    false,
                );
            }
        }
        // Store the comments shown inline, and queue the rest (load-previous) —
        // only when the member's profile-post mode asks for comments.
        if crawl_comments {
            store_comments(conn, http, s, css_url, p.id, &p.comments).await;
            if let Some(loader) = &p.comment_loader_url {
                let _ = db::enqueue(
                    conn,
                    loader,
                    "ppcomments",
                    &format!("Comments: profile post {}", p.id),
                    5,
                    false,
                );
            }
        }
    }
    n
}

async fn store_comments(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    css_url: Option<&str>,
    profile_post_id: i64,
    comments: &[parse::ParsedComment],
) -> usize {
    let t = db::now();
    let mut n = 0;
    for c in comments {
        if let Some(aid) = c.author_id {
            let _ = upsert_member_stub(conn, &s.base_url, aid, c.author_name.as_deref(), None, None);
        }
        let bbcode = process_bbwrapper(conn, http, s, css_url, &c.html).await;
        let res = conn.execute(
            "INSERT INTO profile_post_comments(id, profile_post_id, author_id, created_at, bbcode, fetched_at)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET bbcode = excluded.bbcode,
                 author_id = COALESCE(excluded.author_id, profile_post_comments.author_id),
                 created_at = COALESCE(excluded.created_at, profile_post_comments.created_at),
                 fetched_at = excluded.fetched_at",
            params![c.id, profile_post_id, c.author_id, c.created_at, bbcode, t],
        );
        if res.is_ok() {
            n += 1;
        }
        store_attachments_into(
            conn,
            s,
            c.id,
            "profile_post_comment_attachments",
            "comment_id",
            &c.attachments,
        );
        if s.profile_post_reactions_mode >= 2 {
            if let Some(rurl) = &c.reactions_url {
                let _ = db::enqueue(
                    conn,
                    rurl,
                    "reactions",
                    &format!("Reactions: comment {}", c.id),
                    1,
                    false,
                );
            }
        }
    }
    n
}

async fn job_ppcomments(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    let pp_id = parse::profile_post_id_from_url(&job.url)
        .ok_or_else(|| "No profile post ID in comments URL".to_string())?;
    let html = http
        .get_text(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    let (comments, next) = parse::parse_comments_page(&html, &s.base_url);
    let css_url = first_css_url(&html, &s.base_url);
    let n = store_comments(conn, http, s, css_url.as_deref(), pp_id, &comments).await;
    // The load-previous page chains another loader when older comments remain.
    if let Some(next) = &next {
        db::enqueue(
            conn,
            next,
            "ppcomments",
            &format!("Comments: profile post {pp_id} (older)"),
            5,
            false,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(format!("{n} comments saved"))
}

async fn job_member_profileposts(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    let member_id =
        parse::member_id_from_url(&job.url).ok_or_else(|| "No member ID in URL".to_string())?;
    let page = parse::page_from_url(&job.url);
    let html = http
        .get_text(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    if s.save_raw_html && !s.archive_dir.is_empty() {
        assets::save_raw_page(
            &s.archive_dir,
            &format!("raw/members/{member_id}/profileposts-{page}.html"),
            &html,
        );
    }
    let opts = MemberOpts::from_job(job);
    let (posts, has_next) = parse::parse_profile_posts(&html, &s.base_url);
    let css_url = first_css_url(&html, &s.base_url);
    let n = store_profile_posts(
        conn,
        http,
        s,
        css_url.as_deref(),
        member_id,
        &posts,
        opts.want_comments(),
    )
    .await;
    // Follow pageNav-jump--next to the end (no page cap) so members with many
    // profile posts are fully archived.
    if has_next {
        let url = format!("{}/members/{}/page-{}", s.base_url, member_id, page + 1);
        db::enqueue_meta(
            conn,
            &url,
            "member_profileposts",
            &format!("Profile posts — page {}", page + 1),
            job.meta.as_deref(),
            7,
            true,
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(format!("page {page}: {n} profile posts saved"))
}

async fn job_member_about(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    let member_id =
        parse::member_id_from_url(&job.url).ok_or_else(|| "No member ID in URL".to_string())?;
    let html = http
        .get_text(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    if s.save_raw_html && !s.archive_dir.is_empty() {
        assets::save_raw_page(
            &s.archive_dir,
            &format!("raw/members/{member_id}/about.html"),
            &html,
        );
    }
    let about = parse::parse_about_page(&html, &s.base_url);
    // The "About you" and signature blocks are bbWrappers: de-render to BBCode
    // (and capture their smilies/assets) like posts.
    let css_url = first_css_url(&html, &s.base_url);
    let about_you = match &about.about_you {
        Some(h) => Some(process_bbwrapper(conn, http, s, css_url.as_deref(), h).await),
        None => None,
    };
    let signature = match &about.signature {
        Some(h) => Some(process_bbwrapper(conn, http, s, css_url.as_deref(), h).await),
        None => None,
    };
    conn.execute(
        "UPDATE members SET
             about_you = ?2, signature = ?3, birthday = ?4, website = ?5,
             location = COALESCE(?6, location), about_me = ?7, first_language = ?8,
             primarily_uses = ?9, interests = ?10, gender = ?11, occupation = ?12,
             yahoo = ?13, skype = ?14, facebook = ?15, twitter = ?16, about_fetched_at = ?17
         WHERE id = ?1",
        params![
            member_id,
            about_you,
            signature,
            about.birthday,
            about.website,
            about.location,
            about.about_me,
            about.first_language,
            about.primarily_uses,
            about.interests,
            about.gender,
            about.occupation,
            about.yahoo,
            about.skype,
            about.facebook,
            about.twitter,
            db::now()
        ],
    )
    .map_err(|e| e.to_string())?;

    store_follows(conn, s, member_id, "following", &about.following)?;
    store_follows(conn, s, member_id, "follower", &about.followers)?;
    store_trophies(conn, member_id, &about.trophies)?;

    Ok(format!(
        "about saved: {} fields, {} following, {} followers, {} trophies",
        [
            &about.about_me,
            &about.first_language,
            &about.occupation,
            &about.interests,
        ]
        .iter()
        .filter(|x| x.is_some())
        .count(),
        about.following.len(),
        about.followers.len(),
        about.trophies.len()
    ))
}

fn store_follows(
    conn: &Connection,
    s: &Settings,
    member_id: i64,
    kind: &str,
    follows: &[parse::ParsedFollow],
) -> Result<(), String> {
    conn.execute(
        "DELETE FROM member_follows WHERE member_id = ?1 AND kind = ?2",
        params![member_id, kind],
    )
    .map_err(|e| e.to_string())?;
    for (pos, f) in follows.iter().enumerate() {
        upsert_member_stub(conn, &s.base_url, f.id, Some(&f.username), None, f.avatar_url.as_deref())?;
        conn.execute(
            "INSERT OR REPLACE INTO member_follows(member_id, target_id, target_name, kind, position)
             VALUES(?1, ?2, ?3, ?4, ?5)",
            params![member_id, f.id, f.username, kind, pos as i64],
        )
        .map_err(|e| e.to_string())?;
        if s.download_avatars {
            if let Some(av) = &f.avatar_url {
                enqueue_asset(conn, s, av, "avatar");
            }
        }
    }
    Ok(())
}

fn store_trophies(
    conn: &Connection,
    member_id: i64,
    trophies: &[parse::ParsedTrophy],
) -> Result<(), String> {
    conn.execute(
        "DELETE FROM member_trophies WHERE member_id = ?1",
        [member_id],
    )
    .map_err(|e| e.to_string())?;
    for tr in trophies {
        conn.execute(
            "INSERT INTO trophies(name, value, description) VALUES(?1, ?2, ?3)
             ON CONFLICT(name) DO UPDATE SET value = excluded.value,
                 description = COALESCE(excluded.description, trophies.description)",
            params![tr.name, tr.value, tr.description],
        )
        .map_err(|e| e.to_string())?;
        let trophy_id: i64 = conn
            .query_row("SELECT id FROM trophies WHERE name = ?1", [&tr.name], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO member_trophies(member_id, trophy_id, awarded_at)
             VALUES(?1, ?2, ?3)",
            params![member_id, trophy_id, tr.awarded_at],
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn store_banner(conn: &Connection, s: &Settings, banner: Option<&parse::ParsedBanner>) -> Option<String> {
    let b = banner?;
    let _ = conn.execute(
        "INSERT INTO banners(id, image_url) VALUES(?1, ?2)
         ON CONFLICT(id) DO UPDATE SET image_url = COALESCE(excluded.image_url, banners.image_url)",
        params![b.name, b.image_url],
    );
    if let Some(img) = &b.image_url {
        enqueue_asset(conn, s, img, "banner");
    }
    Some(b.name.clone())
}

async fn job_member_medals(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    let member_id =
        parse::member_id_from_url(&job.url).ok_or_else(|| "No member ID in URL".to_string())?;
    let html = http
        .get_text(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    if s.save_raw_html && !s.archive_dir.is_empty() {
        assets::save_raw_page(
            &s.archive_dir,
            &format!("raw/members/{member_id}/medals.html"),
            &html,
        );
    }
    let medals = parse::parse_medals_page(&html, &s.base_url);
    store_medals(conn, s, member_id, &medals)?;
    Ok(format!("{} medals saved", medals.len()))
}

fn store_medals(
    conn: &Connection,
    s: &Settings,
    member_id: i64,
    medals: &[parse::ParsedMedal],
) -> Result<(), String> {
    conn.execute("DELETE FROM member_medals WHERE member_id = ?1", [member_id])
        .map_err(|e| e.to_string())?;
    for md in medals {
        conn.execute(
            "INSERT INTO medals(name, image_url, description) VALUES(?1, ?2, ?3)
             ON CONFLICT(name) DO UPDATE SET
                 image_url = COALESCE(excluded.image_url, medals.image_url),
                 description = COALESCE(excluded.description, medals.description)",
            params![md.name, md.image_url, md.description],
        )
        .map_err(|e| e.to_string())?;
        let medal_id: i64 = conn
            .query_row("SELECT id FROM medals WHERE name = ?1", [&md.name], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        conn.execute(
            "INSERT OR REPLACE INTO member_medals(member_id, medal_id, awarded_at)
             VALUES(?1, ?2, ?3)",
            params![member_id, medal_id, md.awarded_at],
        )
        .map_err(|e| e.to_string())?;
        if let Some(img) = &md.image_url {
            enqueue_asset(conn, s, img, "medal");
        }
    }
    conn.execute(
        "UPDATE members SET medal_count = ?2 WHERE id = ?1",
        params![member_id, medals.len() as i64],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

async fn job_member_search(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    // The initial /search/member?user_id=X URL 303-redirects to a search
    // results page; its resolved URL is required for pagination.
    let (final_url, html) = http
        .get_text_with_url(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    let page = page_from_query(&final_url);
    if s.save_raw_html && !s.archive_dir.is_empty() {
        let sid = parse::search_id_from_url(&final_url).unwrap_or(0);
        assets::save_raw_page(
            &s.archive_dir,
            &format!("raw/search/{sid}-page-{page}.html"),
            &html,
        );
    }

    let (thread_urls, has_next) = parse::parse_search_results(&html, &s.base_url);
    let mut queued = 0;
    for url in &thread_urls {
        let already_done: bool = conn
            .query_row(
                "SELECT last_crawled_at IS NOT NULL FROM threads WHERE id = ?1",
                [parse::thread_id_from_url(url).unwrap_or(0)],
                |r| r.get(0),
            )
            .unwrap_or(false);
        if already_done {
            continue;
        }
        if db::enqueue(conn, url, "thread", "Thread (member content)", 3, false)
            .map_err(|e| e.to_string())?
        {
            queued += 1;
        }
    }

    if has_next && page < s.member_content_pages {
        if let Some(next) = search_page_url(&final_url, page + 1) {
            db::enqueue_meta(
                conn,
                &next,
                "member_search",
                &format!("Posts — search page {}", page + 1),
                job.meta.as_deref(),
                6,
                true,
            )
            .map_err(|e| e.to_string())?;
        }
    }
    Ok(format!(
        "page {page}: {} threads found, {queued} queued",
        thread_urls.len()
    ))
}

/// Rebuilds a search results URL for a different page, preserving the search id
/// and the `c[users]` / `o` query params exactly as the server encoded them.
fn search_page_url(final_url: &str, page: u32) -> Option<String> {
    let (path, query) = match final_url.split_once('?') {
        Some((p, q)) => (p, q),
        None => (final_url, ""),
    };
    let rest: Vec<&str> = query
        .split('&')
        .filter(|p| !p.is_empty() && !p.starts_with("page="))
        .collect();
    let mut out = format!("{path}?page={page}");
    for p in rest {
        out.push('&');
        out.push_str(p);
    }
    Some(out)
}

async fn job_reactions(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    // Most specific first: /profile-posts/comments/<id>, then /profile-posts/<id>,
    // then /posts/<id> (both contain the substring "posts").
    let (table, id_col, target_id) =
        if let Some(id) = parse::comment_id_from_url(&job.url) {
            ("profile_post_comment_reactions", "comment_id", id)
        } else if let Some(id) = parse::profile_post_id_from_url(&job.url) {
            ("profile_post_reactions", "profile_post_id", id)
        } else if let Some(id) = parse::post_id_from_url(&job.url) {
            ("post_reactions", "post_id", id)
        } else {
            return Err("No post ID in reactions URL".into());
        };

    let html = http
        .get_text(&job.url, &s.user_agent, s.page_delay_ms)
        .await?;
    if let Some(css) = first_css_url(&html, &s.base_url) {
        ensure_reaction_sprite_map(http, s, &css).await;
    }
    let parsed = parse::parse_reactions_page(&html, &s.base_url);
    // On the first page of a (re)crawl, drop any stale rows for this target.
    if page_from_query(&job.url) <= 1 {
        let _ = conn.execute(
            &format!("DELETE FROM {table} WHERE {id_col} = ?1"),
            params![target_id],
        );
    }

    let mut n = 0;
    for r in &parsed.reactions {
        store_reaction_catalog(conn, s, r.reaction_id, r.name.as_deref());
        upsert_member_stub(
            conn,
            &s.base_url,
            r.author_id,
            r.author_name.as_deref(),
            None,
            r.author_avatar.as_deref(),
        )?;
        let res = conn.execute(
            &format!(
                "INSERT OR REPLACE INTO {table}({id_col}, member_id, reaction_id, reacted_at)
                 VALUES(?1, ?2, ?3, ?4)"
            ),
            params![target_id, r.author_id, r.reaction_id, r.reacted_at],
        );
        if res.is_ok() {
            n += 1;
        }
    }

    if let Some(next) = &parsed.next_url {
        db::enqueue(
            conn,
            next,
            "reactions",
            job.label.as_deref().unwrap_or("Reactions"),
            1,
            false,
        )
        .map_err(|e| e.to_string())?;
    }

    Ok(format!("{n} reactions saved"))
}

type SpriteCache<K> = Mutex<Option<(String, HashMap<K, bbcode::Sprite>)>>;

// The stylesheet URL identifies the site-specific sprite layout.
static REACTION_SPRITE_MAP: SpriteCache<i64> = Mutex::new(None);

async fn ensure_reaction_sprite_map(http: &mut client::PoliteClient, s: &Settings, css_url: &str) {
    // Cache only on a successful fetch: a transient failure must not latch an
    // empty map and disable reaction sprites for the rest of the run — leaving
    // it unset lets a later job retry (a success caches permanently).
    ensure_sprite_map(
        http,
        s,
        css_url,
        &REACTION_SPRITE_MAP,
        bbcode::parse_reaction_sprites,
    )
    .await;
}

fn reaction_sprite_lookup(n: i64) -> Option<bbcode::Sprite> {
    sprite_lookup(&REACTION_SPRITE_MAP, &n)
}

fn store_reaction_catalog(conn: &Connection, s: &Settings, id: i64, name: Option<&str>) {
    let (image_url, x, y, w, h, sized): (Option<String>, i64, i64, i64, i64, i64) =
        match reaction_sprite_lookup(id) {
            Some(sp) => (
                parse::absolutize(&s.base_url, &sp.url),
                sp.x,
                sp.y,
                sp.w,
                sp.h,
                sp.sized as i64,
            ),
            None => (None, 0, 0, 0, 0, 0),
        };
    let _ = conn.execute(
        "INSERT INTO reactions(id, name, image_url, x, y, w, h, sized)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET name = COALESCE(excluded.name, reactions.name),
             image_url = COALESCE(excluded.image_url, reactions.image_url),
             x = excluded.x, y = excluded.y, w = excluded.w, h = excluded.h, sized = excluded.sized",
        params![id, name, image_url, x, y, w, h, sized],
    );
    if let Some(u) = &image_url {
        enqueue_asset(conn, s, u, "reaction");
    }
}

async fn job_asset(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    job: &QueueItem,
) -> Result<String, String> {
    if s.archive_dir.is_empty() {
        return Err("Archive folder is not set".into());
    }
    if let Ok(Some(status)) = assets::asset_status(conn, &job.url) {
        if status == "done" {
            return Ok("already downloaded".into());
        }
    }
    let kind: String = conn
        .query_row("SELECT kind FROM assets WHERE url = ?1", [&job.url], |r| {
            r.get(0)
        })
        .unwrap_or_else(|_| "image".into());

    match http
        .get_bytes(&job.url, &s.user_agent, s.asset_delay_ms)
        .await
    {
        Ok((bytes, content_type)) => {
            let rel = assets::asset_rel_path(&job.url, &kind, content_type.as_deref());
            assets::write_file(&s.archive_dir, &rel, &bytes)?;
            assets::mark_done(conn, &job.url, &rel, bytes.len() as i64).map_err(|e| e.to_string())?;
            Ok(format!("{} ({} bytes)", rel, bytes.len()))
        }
        Err(e) => {
            let _ = assets::mark_failed(conn, &job.url);
            // A 403 (login-gated) or 404 (removed) is permanent: don't retry,
            // and don't treat it as an error. Some attachments (notably on
            // profile posts/comments) require an account to download the full
            // file, but their thumbnail — a separate static file — still
            // downloads and is what the viewer displays.
            if e.contains("403") || e.contains("404") {
                return Ok(format!("unavailable to guests ({e}); skipped"));
            }
            Err(e)
        }
    }
}

async fn process_bbwrapper(
    conn: &Connection,
    http: &mut client::PoliteClient,
    s: &Settings,
    css_url: Option<&str>,
    raw_html: &str,
) -> String {
    let d = bbcode::de_render(raw_html);

    for (url, kind) in &d.asset_urls {
        let allowed = match kind.as_str() {
            "attachment" => s.download_attachments,
            "external" => s.download_external_images,
            _ => false,
        };
        if allowed {
            if let Some(abs) = parse::absolutize(&s.base_url, url) {
                enqueue_asset(conn, s, &abs, kind);
            }
        }
    }
    // Inline [ATTACH] references seen in the body (catalog only; the post's
    // message-attachments block is stored separately by store_attachments).
    for a in &d.attachments {
        if let Some(abs) = parse::absolutize(&s.base_url, &a.url) {
            let _ = conn.execute(
                "INSERT INTO attachments(id, url, name) VALUES(?1, ?2, ?3)
                 ON CONFLICT(id) DO UPDATE SET url = excluded.url,
                     name = COALESCE(attachments.name, excluded.name)",
                params![a.id, abs, a.alt],
            );
        }
    }
    if !d.smilies.is_empty() {
        if let Some(css) = css_url {
            ensure_sprite_map(
                http,
                s,
                css,
                &SPRITE_MAP,
                bbcode::parse_smilie_sprites,
            )
            .await;
        }
        for sm in &d.smilies {
            store_smilie(conn, s, sm);
        }
    }
    d.bbcode
}

static SPRITE_MAP: SpriteCache<u32> = Mutex::new(None);

async fn ensure_sprite_map<K>(
    http: &mut client::PoliteClient,
    s: &Settings,
    css_url: &str,
    cache: &'static SpriteCache<K>,
    parse: fn(&str) -> HashMap<K, bbcode::Sprite>,
) where
    K: Eq + std::hash::Hash + Send + Sync + 'static,
{
    let current = cache.lock().expect("sprite cache lock");
    if current
        .as_ref()
        .is_some_and(|(cached_url, _)| cached_url == css_url)
    {
        return;
    }
    drop(current);
    // Cache only on a successful fetch: a transient failure must not latch an
    // empty map and disable smilie sprites for the rest of the run — leaving it
    // unset lets a later job retry (a success caches permanently).
    *cache.lock().expect("sprite cache lock") = None;
    let Ok(css) = http.get_text(css_url, &s.user_agent, s.page_delay_ms).await else {
        return;
    };
    *cache.lock().expect("sprite cache lock") = Some((css_url.to_string(), parse(&css)));
}

fn sprite_lookup<K>(cache: &'static SpriteCache<K>, key: &K) -> Option<bbcode::Sprite>
where
    K: Eq + std::hash::Hash + Send + Sync + 'static,
{
    cache
        .lock()
        .expect("sprite cache lock")
        .as_ref()
        .and_then(|(_, map)| map.get(key).cloned())
}

fn store_attachments(conn: &Connection, s: &Settings, post_id: i64, atts: &[parse::ParsedAttachment]) {
    store_attachments_into(conn, s, post_id, "post_attachments", "post_id", atts);
}

/// Stores attachments into a given link table (`post_attachments`,
/// `profile_post_attachments`, `profile_post_comment_attachments`), upserting
/// the shared catalog and queuing the files for download.
fn store_attachments_into(
    conn: &Connection,
    s: &Settings,
    owner_id: i64,
    table: &str,
    id_col: &str,
    atts: &[parse::ParsedAttachment],
) {
    for (pos, a) in atts.iter().enumerate() {
        let _ = conn.execute(
            "INSERT INTO attachments(id, url, name, thumb_url, is_image, size, width, height)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET url = excluded.url,
                 name = COALESCE(excluded.name, attachments.name),
                 thumb_url = COALESCE(excluded.thumb_url, attachments.thumb_url),
                 is_image = excluded.is_image,
                 size = COALESCE(excluded.size, attachments.size),
                 width = COALESCE(excluded.width, attachments.width),
                 height = COALESCE(excluded.height, attachments.height)",
            params![
                a.id,
                a.url,
                a.name,
                a.thumb_url,
                a.is_image as i64,
                a.size,
                a.width,
                a.height
            ],
        );
        let _ = conn.execute(
            &format!(
                "INSERT OR REPLACE INTO {table}({id_col}, attachment_id, position)
                 VALUES(?1, ?2, ?3)"
            ),
            params![owner_id, a.id, pos as i64],
        );
        if s.download_attachments {
            enqueue_asset(conn, s, &a.url, "attachment");
            if let Some(thumb) = &a.thumb_url {
                enqueue_asset(conn, s, thumb, "attachment");
            }
        }
    }
}

fn store_smilie(conn: &Connection, s: &Settings, sm: &bbcode::FoundSmilie) {
    let base = &s.base_url;
    let (image_url, is_sprite, x, y, w, h, sized): (Option<String>, i64, i64, i64, i64, i64, i64) =
        if let Some(n) = sm.sprite {
            match sprite_lookup(&SPRITE_MAP, &n) {
                Some(sp) => (
                    parse::absolutize(base, &sp.url),
                    1,
                    sp.x,
                    sp.y,
                    sp.w,
                    sp.h,
                    sp.sized as i64,
                ),
                None => (None, 0, 0, 0, 0, 0, 0),
            }
        } else if let Some(src) = &sm.src {
            (parse::absolutize(base, src), 0, 0, 0, 0, 0, 0)
        } else {
            (None, 0, 0, 0, 0, 0, 0)
        };
    let _ = conn.execute(
        "INSERT INTO smilies(shortname, name, image_url, is_sprite, x, y, w, h, sized)
         VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
         ON CONFLICT(shortname) DO UPDATE SET name = excluded.name,
             image_url = COALESCE(excluded.image_url, smilies.image_url),
             is_sprite = excluded.is_sprite, x = excluded.x, y = excluded.y,
             w = excluded.w, h = excluded.h, sized = excluded.sized",
        params![sm.shortname, sm.name, image_url, is_sprite, x, y, w, h, sized],
    );
    // Smilies are tiny and central to rendering text, so always fetch them.
    if let Some(u) = &image_url {
        enqueue_asset(conn, s, u, "smilie");
    }
}

fn first_css_url(html: &str, base: &str) -> Option<String> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r#"<link rel="stylesheet" href="([^"]+)""#).unwrap()
    });
    let href = re.captures(html)?.get(1)?.as_str().replace("&amp;", "&");
    parse::absolutize(base, &href)
}

fn enqueue_asset(conn: &Connection, _s: &Settings, url: &str, kind: &str) -> bool {
    if let Ok(Some(status)) = assets::asset_status(conn, url) {
        if status == "done" {
            return false;
        }
    }
    let _ = assets::record_pending(conn, url, kind);
    db::enqueue(conn, url, "asset", &format!("Asset ({kind})"), 1, false).unwrap_or(false)
}

fn ensure_trailing_slash(url: &str) -> String {
    if url.ends_with('/') {
        url.to_string()
    } else {
        format!("{url}/")
    }
}

fn page_from_query(url: &str) -> u32 {
    url.split(['?', '&'])
        .find_map(|part| part.strip_prefix("page="))
        .and_then(|v| v.parse().ok())
        .unwrap_or(1)
}
