use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension, Result};

use crate::models::*;

/// Shared connection used by tauri commands. The crawl engine opens its own
/// connection against the same database file (WAL mode allows both).
pub struct Db(pub Mutex<Connection>);

pub fn open(path: &Path) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    conn.busy_timeout(std::time::Duration::from_millis(8_000))?;
    Ok(conn)
}

/// Bumped whenever the content schema changes structurally. On mismatch the
/// content tables are dropped and rebuilt (settings are preserved). Before that
/// happens the database is copied aside (see [`backup_if_outdated`]) so an
/// upgrade never silently destroys an archive; future versions should prefer
/// additive migrations over a wipe where possible.
pub const SCHEMA_VERSION: i64 = 7;

/// If the on-disk schema predates the current one — meaning [`init_schema`] is
/// about to drop and rebuild the content tables — snapshot the database file
/// first. A breaking upgrade then leaves a recoverable `*.backup-*.sqlite3`
/// beside the live database instead of wiping the user's archive outright.
/// Best effort: never fails startup.
pub fn backup_if_outdated(conn: &Connection, db_path: &Path) {
    let version: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap_or(0);
    if version == 0 || version >= SCHEMA_VERSION {
        return;
    }
    // Flush the WAL so the copied file is complete and self-consistent.
    let _ = conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);");
    let backup = db_path.with_file_name(format!(
        "rmw-archive.backup-v{version}-{}.sqlite3",
        now()
    ));
    match std::fs::copy(db_path, &backup) {
        Ok(_) => eprintln!(
            "Schema {version} -> {SCHEMA_VERSION}: backed up archive to {}",
            backup.display()
        ),
        Err(e) => eprintln!("Schema upgrade backup failed: {e}"),
    }
}

pub fn init_schema(conn: &Connection) -> Result<()> {
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < SCHEMA_VERSION {
        // Drop every content table; the settings table (config only) is kept so
        // the user's archive folder and preferences survive the reset.
        conn.execute_batch(
            "
            DROP TABLE IF EXISTS categories;
            DROP TABLE IF EXISTS forums;
            DROP TABLE IF EXISTS threads;
            DROP TABLE IF EXISTS thread_tags;
            DROP TABLE IF EXISTS posts;
            DROP TABLE IF EXISTS members;
            DROP TABLE IF EXISTS profile_posts;
            DROP TABLE IF EXISTS member_follows;
            DROP TABLE IF EXISTS trophies;
            DROP TABLE IF EXISTS member_trophies;
            DROP TABLE IF EXISTS banners;
            DROP TABLE IF EXISTS medals;
            DROP TABLE IF EXISTS member_medals;
            DROP TABLE IF EXISTS smilies;
            DROP TABLE IF EXISTS attachments;
            DROP TABLE IF EXISTS post_attachments;
            DROP TABLE IF EXISTS reactions;
            DROP TABLE IF EXISTS post_reactions;
            DROP TABLE IF EXISTS profile_post_reactions;
            DROP TABLE IF EXISTS profile_post_attachments;
            DROP TABLE IF EXISTS profile_post_comments;
            DROP TABLE IF EXISTS profile_post_comment_attachments;
            DROP TABLE IF EXISTS profile_post_comment_reactions;
            DROP TABLE IF EXISTS assets;
            DROP TABLE IF EXISTS crawl_queue;
            DROP TABLE IF EXISTS crawl_log;
            ",
        )?;
    }
    conn.execute_batch(
        "
        CREATE TABLE IF NOT EXISTS settings(
            key   TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS categories(
            id                 INTEGER PRIMARY KEY,
            parent_category_id INTEGER,
            title              TEXT NOT NULL,
            description        TEXT,
            url                TEXT NOT NULL,
            position           INTEGER DEFAULT 0,
            last_crawled_at    INTEGER
        );
        CREATE TABLE IF NOT EXISTS forums(
            id              INTEGER PRIMARY KEY,
            category_id     INTEGER,
            parent_forum_id INTEGER,
            title           TEXT NOT NULL,
            description     TEXT,
            url             TEXT NOT NULL,
            thread_count    INTEGER DEFAULT 0,
            message_count   INTEGER DEFAULT 0,
            position        INTEGER DEFAULT 0,
            last_crawled_at INTEGER
        );
        CREATE TABLE IF NOT EXISTS threads(
            id               INTEGER PRIMARY KEY,
            forum_id         INTEGER,
            title            TEXT NOT NULL,
            -- Thread prefix (e.g. RMMZ), stored apart from the clean title.
            prefix           TEXT,
            url              TEXT NOT NULL,
            -- Author/last-post are normalized: author_id joins members;
            -- last_post_id joins posts (and that post's author joins members).
            author_id        INTEGER,
            created_at       INTEGER,
            reply_count      INTEGER DEFAULT 0,
            view_count       INTEGER DEFAULT 0,
            is_sticky        INTEGER DEFAULT 0,
            is_locked        INTEGER DEFAULT 0,
            last_post_id     INTEGER,
            page_count       INTEGER DEFAULT 1,
            pages_crawled    INTEGER DEFAULT 0,
            last_crawled_at  INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_threads_forum ON threads(forum_id, is_sticky DESC, last_post_id DESC);
        -- A thread's tags (a thread may carry several); slug taken from the tag href.
        CREATE TABLE IF NOT EXISTS thread_tags(
            thread_id INTEGER NOT NULL,
            tag       TEXT NOT NULL,
            position  INTEGER DEFAULT 0,
            PRIMARY KEY(thread_id, tag)
        );
        CREATE INDEX IF NOT EXISTS idx_thread_tags ON thread_tags(thread_id, position);
        CREATE TABLE IF NOT EXISTS posts(
            id                INTEGER PRIMARY KEY,
            thread_id         INTEGER NOT NULL,
            position          INTEGER DEFAULT 0,
            -- author display (name/title/avatar) is read from members via author_id.
            author_id         INTEGER,
            created_at        INTEGER,
            edited_at         INTEGER,
            bbcode            TEXT NOT NULL,
            fetched_at        INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_posts_thread ON posts(thread_id, position);
        CREATE INDEX IF NOT EXISTS idx_posts_author ON posts(author_id, created_at DESC);
        CREATE TABLE IF NOT EXISTS members(
            id              INTEGER PRIMARY KEY,
            username        TEXT NOT NULL,
            user_title      TEXT,
            location        TEXT,
            joined_at       INTEGER,
            last_seen_at    INTEGER,
            message_count   INTEGER DEFAULT 0,
            reaction_score  INTEGER DEFAULT 0,
            points          INTEGER DEFAULT 0,
            avatar_url      TEXT,
            url             TEXT NOT NULL,
            -- Header banners: staff flag + linked banner name (joins banners).
            is_staff        INTEGER DEFAULT 0,
            banner_id       TEXT,
            -- Medal count shown in the header (full list in member_medals).
            medal_count     INTEGER DEFAULT 0,
            -- Structured About fields (parsed from the member About tab).
            about_you       TEXT,
            signature       TEXT,
            birthday        TEXT,
            website         TEXT,
            about_me        TEXT,
            first_language  TEXT,
            primarily_uses  TEXT,
            interests       TEXT,
            gender          TEXT,
            occupation      TEXT,
            yahoo           TEXT,
            skype           TEXT,
            facebook        TEXT,
            twitter         TEXT,
            about_fetched_at INTEGER,
            -- NULL until the full profile page is archived; a non-null value
            -- distinguishes archived members from thread-discovered stubs.
            last_crawled_at INTEGER,
            discovered_at   INTEGER
        );
        -- Following / followers relationships (kind = 'following' | 'follower').
        CREATE TABLE IF NOT EXISTS member_follows(
            member_id   INTEGER NOT NULL,
            target_id   INTEGER NOT NULL,
            target_name TEXT,
            kind        TEXT NOT NULL,
            position    INTEGER DEFAULT 0,
            PRIMARY KEY(member_id, target_id, kind)
        );
        CREATE INDEX IF NOT EXISTS idx_follows_member ON member_follows(member_id, kind, position);
        -- Trophy catalog, discovered as members are crawled (keyed by name).
        CREATE TABLE IF NOT EXISTS trophies(
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            name        TEXT NOT NULL UNIQUE,
            value       INTEGER DEFAULT 0,
            description TEXT
        );
        CREATE TABLE IF NOT EXISTS member_trophies(
            member_id  INTEGER NOT NULL,
            trophy_id  INTEGER NOT NULL,
            awarded_at INTEGER,
            PRIMARY KEY(member_id, trophy_id)
        );
        -- Banner catalog (keyed by name); image discovered on member headers.
        CREATE TABLE IF NOT EXISTS banners(
            id        TEXT PRIMARY KEY,
            image_url TEXT
        );
        -- Medal catalog (keyed by name), like trophies but with an image.
        CREATE TABLE IF NOT EXISTS medals(
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            name        TEXT NOT NULL UNIQUE,
            image_url   TEXT,
            description TEXT
        );
        CREATE TABLE IF NOT EXISTS member_medals(
            member_id  INTEGER NOT NULL,
            medal_id   INTEGER NOT NULL,
            awarded_at INTEGER,
            PRIMARY KEY(member_id, medal_id)
        );
        CREATE INDEX IF NOT EXISTS idx_member_medals ON member_medals(member_id);
        -- Wall posts on a member's profile. wall_member_id owns the wall;
        -- author_id is the poster (others can post on someone's wall).
        CREATE TABLE IF NOT EXISTS profile_posts(
            id              INTEGER PRIMARY KEY,
            wall_member_id  INTEGER NOT NULL,
            author_id       INTEGER,
            created_at      INTEGER,
            bbcode          TEXT NOT NULL,
            url             TEXT NOT NULL,
            fetched_at      INTEGER
        );
        -- Comments on a profile post (its message-responses).
        CREATE TABLE IF NOT EXISTS profile_post_comments(
            id              INTEGER PRIMARY KEY,
            profile_post_id INTEGER NOT NULL,
            author_id       INTEGER,
            created_at      INTEGER,
            bbcode          TEXT NOT NULL,
            fetched_at      INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_ppc_post ON profile_post_comments(profile_post_id, created_at);
        -- Attachment link tables for profile posts and their comments.
        CREATE TABLE IF NOT EXISTS profile_post_attachments(
            profile_post_id INTEGER NOT NULL,
            attachment_id   INTEGER NOT NULL,
            position        INTEGER DEFAULT 0,
            PRIMARY KEY(profile_post_id, attachment_id)
        );
        CREATE INDEX IF NOT EXISTS idx_pp_attachments ON profile_post_attachments(profile_post_id, position);
        CREATE TABLE IF NOT EXISTS profile_post_comment_attachments(
            comment_id    INTEGER NOT NULL,
            attachment_id INTEGER NOT NULL,
            position      INTEGER DEFAULT 0,
            PRIMARY KEY(comment_id, attachment_id)
        );
        CREATE INDEX IF NOT EXISTS idx_ppca ON profile_post_comment_attachments(comment_id, position);
        -- One reaction per member per comment.
        CREATE TABLE IF NOT EXISTS profile_post_comment_reactions(
            comment_id  INTEGER NOT NULL,
            member_id   INTEGER NOT NULL,
            reaction_id INTEGER NOT NULL,
            reacted_at  INTEGER,
            PRIMARY KEY(comment_id, member_id)
        );
        CREATE INDEX IF NOT EXISTS idx_ppcr ON profile_post_comment_reactions(comment_id);
        -- Smilie catalog: shortname -> image (direct or CSS-sprite slice).
        CREATE TABLE IF NOT EXISTS smilies(
            shortname TEXT PRIMARY KEY,
            name      TEXT,
            image_url TEXT,
            is_sprite INTEGER DEFAULT 0,
            x         INTEGER DEFAULT 0,
            y         INTEGER DEFAULT 0,
            w         INTEGER DEFAULT 0,
            h         INTEGER DEFAULT 0,
            sized     INTEGER DEFAULT 0
        );
        -- Attachment catalog (id -> file). Files can be any type; images also
        -- carry a thumbnail. Inline [ATTACH] and message-attachments share ids.
        CREATE TABLE IF NOT EXISTS attachments(
            id        INTEGER PRIMARY KEY,
            url       TEXT NOT NULL,
            name      TEXT,
            thumb_url TEXT,
            is_image  INTEGER DEFAULT 0,
            size      TEXT,
            width     INTEGER,
            height    INTEGER
        );
        -- A post's attachment list (a post may have several).
        CREATE TABLE IF NOT EXISTS post_attachments(
            post_id       INTEGER NOT NULL,
            attachment_id INTEGER NOT NULL,
            position      INTEGER DEFAULT 0,
            PRIMARY KEY(post_id, attachment_id)
        );
        CREATE INDEX IF NOT EXISTS idx_post_attachments ON post_attachments(post_id, position);
        -- Reaction catalog (6: Like/Love/Haha/Wow/Sad/Angry), image like smilies.
        CREATE TABLE IF NOT EXISTS reactions(
            id        INTEGER PRIMARY KEY,
            name      TEXT,
            image_url TEXT,
            x         INTEGER DEFAULT 0,
            y         INTEGER DEFAULT 0,
            w         INTEGER DEFAULT 0,
            h         INTEGER DEFAULT 0,
            sized     INTEGER DEFAULT 0
        );
        -- One reaction per member per post / profile post.
        CREATE TABLE IF NOT EXISTS post_reactions(
            post_id     INTEGER NOT NULL,
            member_id   INTEGER NOT NULL,
            reaction_id INTEGER NOT NULL,
            reacted_at  INTEGER,
            PRIMARY KEY(post_id, member_id)
        );
        CREATE INDEX IF NOT EXISTS idx_post_reactions ON post_reactions(post_id);
        CREATE TABLE IF NOT EXISTS profile_post_reactions(
            profile_post_id INTEGER NOT NULL,
            member_id       INTEGER NOT NULL,
            reaction_id     INTEGER NOT NULL,
            reacted_at      INTEGER,
            PRIMARY KEY(profile_post_id, member_id)
        );
        CREATE INDEX IF NOT EXISTS idx_profile_post_reactions ON profile_post_reactions(profile_post_id);
        CREATE INDEX IF NOT EXISTS idx_profile_posts_wall ON profile_posts(wall_member_id, created_at DESC);
        CREATE TABLE IF NOT EXISTS assets(
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            url           TEXT NOT NULL UNIQUE,
            kind          TEXT NOT NULL,
            local_path    TEXT,
            size_bytes    INTEGER DEFAULT 0,
            status        TEXT NOT NULL DEFAULT 'pending',
            downloaded_at INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_assets_status ON assets(status);
        CREATE TABLE IF NOT EXISTS crawl_queue(
            id         INTEGER PRIMARY KEY AUTOINCREMENT,
            url        TEXT NOT NULL UNIQUE,
            kind       TEXT NOT NULL,
            label      TEXT,
            meta       TEXT,
            priority   INTEGER DEFAULT 0,
            status     TEXT NOT NULL DEFAULT 'pending',
            retries    INTEGER DEFAULT 0,
            last_error TEXT,
            added_at   INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_queue_status ON crawl_queue(status, priority DESC, id);
        CREATE TABLE IF NOT EXISTS crawl_log(
            id      INTEGER PRIMARY KEY AUTOINCREMENT,
            at      INTEGER NOT NULL,
            level   TEXT NOT NULL,
            message TEXT NOT NULL
        );
        ",
    )?;
    conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    // Anything left in-flight from a previous run resumes as pending.
    conn.execute(
        "UPDATE crawl_queue SET status = 'pending' WHERE status = 'in_progress'",
        [],
    )?;
    Ok(())
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn add_log(conn: &Connection, level: &str, message: &str) {
    let _ = conn.execute(
        "INSERT INTO crawl_log(at, level, message) VALUES(?1, ?2, ?3)",
        params![now(), level, message],
    );
    let _ = conn.execute(
        "DELETE FROM crawl_log WHERE id <= (SELECT MAX(id) FROM crawl_log) - 2000",
        [],
    );
}

pub fn recent_log(conn: &Connection, limit: i64) -> Result<Vec<LogEntry>> {
    let mut stmt = conn.prepare(
        "SELECT id, at, level, message FROM crawl_log ORDER BY id DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |r| {
        Ok(LogEntry {
            id: r.get(0)?,
            at: r.get(1)?,
            level: r.get(2)?,
            message: r.get(3)?,
        })
    })?;
    rows.collect()
}

/// Insert a job if no row with this URL exists. When `force` is set, an
/// existing finished/failed row is reset to pending instead.
pub fn enqueue(
    conn: &Connection,
    url: &str,
    kind: &str,
    label: &str,
    priority: i64,
    force: bool,
) -> Result<bool> {
    enqueue_meta(conn, url, kind, label, None, priority, force)
}

/// Like [`enqueue`] but attaches a JSON `meta` payload carried with the job.
pub fn enqueue_meta(
    conn: &Connection,
    url: &str,
    kind: &str,
    label: &str,
    meta: Option<&str>,
    priority: i64,
    force: bool,
) -> Result<bool> {
    let t = now();
    let inserted = conn.execute(
        "INSERT OR IGNORE INTO crawl_queue(url, kind, label, meta, priority, status, added_at, updated_at)
         VALUES(?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?6)",
        params![url, kind, label, meta, priority, t],
    )?;
    if inserted > 0 {
        return Ok(true);
    }
    if force {
        let updated = conn.execute(
            "UPDATE crawl_queue
             SET status = 'pending', retries = 0, last_error = NULL, label = ?2,
                 meta = ?3, priority = ?4, updated_at = ?5
             WHERE url = ?1 AND status IN ('done', 'failed')",
            params![url, label, meta, priority, t],
        )?;
        return Ok(updated > 0);
    }
    Ok(false)
}

pub fn next_job(conn: &Connection) -> Result<Option<QueueItem>> {
    conn.query_row(
        "SELECT id, url, kind, label, meta, priority, status, retries, last_error, added_at, updated_at
         FROM crawl_queue WHERE status = 'pending'
         ORDER BY priority DESC, id ASC LIMIT 1",
        [],
        map_queue_item,
    )
    .optional()
}

pub fn mark_job(conn: &Connection, id: i64, status: &str, error: Option<&str>) -> Result<()> {
    conn.execute(
        "UPDATE crawl_queue SET status = ?2, last_error = ?3, updated_at = ?4 WHERE id = ?1",
        params![id, status, error, now()],
    )?;
    Ok(())
}

pub fn requeue_job(conn: &Connection, id: i64, error: &str) -> Result<()> {
    conn.execute(
        "UPDATE crawl_queue
         SET status = 'pending', retries = retries + 1, last_error = ?2, updated_at = ?3
         WHERE id = ?1",
        params![id, error, now()],
    )?;
    Ok(())
}

fn map_queue_item(r: &rusqlite::Row) -> Result<QueueItem> {
    Ok(QueueItem {
        id: r.get(0)?,
        url: r.get(1)?,
        kind: r.get(2)?,
        label: r.get(3)?,
        meta: r.get(4)?,
        priority: r.get(5)?,
        status: r.get(6)?,
        retries: r.get(7)?,
        last_error: r.get(8)?,
        added_at: r.get(9)?,
        updated_at: r.get(10)?,
    })
}

pub fn queue_counts(conn: &Connection) -> Result<QueueCounts> {
    let mut counts = QueueCounts::default();
    let mut stmt = conn.prepare("SELECT status, COUNT(*) FROM crawl_queue GROUP BY status")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    for row in rows {
        let (status, n) = row?;
        match status.as_str() {
            "pending" => counts.pending = n,
            "in_progress" => counts.in_progress = n,
            "done" => counts.done = n,
            "failed" => counts.failed = n,
            _ => {}
        }
    }
    Ok(counts)
}

pub fn queue_items(conn: &Connection, status: Option<&str>, limit: i64) -> Result<Vec<QueueItem>> {
    let (sql, has_status) = match status {
        Some(_) => (
            "SELECT id, url, kind, label, meta, priority, status, retries, last_error, added_at, updated_at
             FROM crawl_queue WHERE status = ?1
             ORDER BY CASE status WHEN 'in_progress' THEN 0 ELSE 1 END, priority DESC, updated_at DESC
             LIMIT ?2",
            true,
        ),
        None => (
            "SELECT id, url, kind, label, meta, priority, status, retries, last_error, added_at, updated_at
             FROM crawl_queue WHERE status IN ('pending', 'in_progress')
             ORDER BY CASE status WHEN 'in_progress' THEN 0 ELSE 1 END, priority DESC, id ASC
             LIMIT ?1",
            false,
        ),
    };
    let mut stmt = conn.prepare(sql)?;
    let rows = if has_status {
        stmt.query_map(params![status.unwrap(), limit], map_queue_item)?
            .collect::<Result<Vec<_>>>()?
    } else {
        stmt.query_map(params![limit], map_queue_item)?
            .collect::<Result<Vec<_>>>()?
    };
    Ok(rows)
}

pub fn map_category(r: &rusqlite::Row) -> Result<Category> {
    Ok(Category {
        id: r.get(0)?,
        parent_category_id: r.get(1)?,
        title: r.get(2)?,
        description: r.get(3)?,
        url: r.get(4)?,
        position: r.get(5)?,
        last_crawled_at: r.get(6)?,
        forum_count: r.get(7)?,
    })
}

pub const CATEGORY_COLS: &str = "c.id, c.parent_category_id, c.title, c.description, c.url,
    c.position, c.last_crawled_at,
    (SELECT COUNT(*) FROM forums f WHERE f.category_id = c.id) AS forum_count";

pub fn map_forum(r: &rusqlite::Row) -> Result<Forum> {
    Ok(Forum {
        id: r.get(0)?,
        category_id: r.get(1)?,
        parent_forum_id: r.get(2)?,
        title: r.get(3)?,
        description: r.get(4)?,
        url: r.get(5)?,
        thread_count: r.get(6)?,
        message_count: r.get(7)?,
        position: r.get(8)?,
        last_crawled_at: r.get(9)?,
        threads_downloaded: r.get(10)?,
    })
}

pub fn map_thread(r: &rusqlite::Row) -> Result<ThreadRow> {
    Ok(ThreadRow {
        id: r.get(0)?,
        forum_id: r.get(1)?,
        title: r.get(2)?,
        url: r.get(3)?,
        author_id: r.get(4)?,
        author_name: r.get(5)?,
        created_at: r.get(6)?,
        reply_count: r.get(7)?,
        view_count: r.get(8)?,
        is_sticky: r.get::<_, i64>(9)? != 0,
        is_locked: r.get::<_, i64>(10)? != 0,
        last_post_at: r.get(11)?,
        last_post_author: r.get(12)?,
        page_count: r.get(13)?,
        pages_crawled: r.get(14)?,
        posts_downloaded: r.get(15)?,
        last_crawled_at: r.get(16)?,
        last_post_id: r.get(17)?,
        prefix: r.get(18)?,
        tags: r
            .get::<_, Option<String>>(19)?
            .map(|s| s.split('\n').map(str::to_string).collect())
            .unwrap_or_default(),
        author_avatar_url: r.get(20)?,
    })
}

// author_name, last_post_at and last_post_author are derived (no longer stored);
// tags come from thread_tags as a newline-joined list (split by map_thread).
pub const THREAD_COLS: &str = "t.id, t.forum_id, t.title, t.url, t.author_id,
    (SELECT username FROM members WHERE id = t.author_id) AS author_name,
    t.created_at, t.reply_count, t.view_count, t.is_sticky, t.is_locked,
    (SELECT created_at FROM posts WHERE id = t.last_post_id) AS last_post_at,
    (SELECT username FROM members WHERE id = (SELECT author_id FROM posts WHERE id = t.last_post_id)) AS last_post_author,
    t.page_count, t.pages_crawled,
    (SELECT COUNT(*) FROM posts p WHERE p.thread_id = t.id) AS posts_downloaded,
    t.last_crawled_at, t.last_post_id, t.prefix,
    (SELECT GROUP_CONCAT(tag, char(10)) FROM
        (SELECT tag FROM thread_tags WHERE thread_id = t.id ORDER BY position)) AS tags,
    (SELECT avatar_url FROM members WHERE id = t.author_id) AS author_avatar_url";

pub fn map_post(r: &rusqlite::Row) -> Result<Post> {
    Ok(Post {
        id: r.get(0)?,
        thread_id: r.get(1)?,
        position: r.get(2)?,
        author_id: r.get(3)?,
        author_name: r.get(4)?,
        author_title: r.get(5)?,
        author_avatar_url: r.get(6)?,
        created_at: r.get(7)?,
        edited_at: r.get(8)?,
        bbcode: r.get(9)?,
        fetched_at: r.get(10)?,
        attachments: Vec::new(),
        reactions: ReactionInfo::default(),
    })
}

// Author display is read from members (join `m`); callers must
// `LEFT JOIN members m ON m.id = p.author_id`.
pub const POST_COLS: &str =
    "p.id, p.thread_id, p.position, p.author_id, m.username AS author_name,
     m.user_title AS author_title, m.avatar_url AS author_avatar_url,
     p.created_at, p.edited_at, p.bbcode, p.fetched_at";

pub const POST_COLS_P: &str = POST_COLS;

pub fn map_attachment(r: &rusqlite::Row) -> Result<Attachment> {
    Ok(Attachment {
        id: r.get(0)?,
        url: r.get(1)?,
        name: r.get(2)?,
        thumb_url: r.get(3)?,
        is_image: r.get::<_, i64>(4)? != 0,
        size: r.get(5)?,
        width: r.get(6)?,
        height: r.get(7)?,
    })
}

pub const ATTACHMENT_COLS: &str = "id, url, name, thumb_url, is_image, size, width, height";

pub fn map_member(r: &rusqlite::Row) -> Result<Member> {
    Ok(Member {
        id: r.get(0)?,
        username: r.get(1)?,
        user_title: r.get(2)?,
        location: r.get(3)?,
        joined_at: r.get(4)?,
        last_seen_at: r.get(5)?,
        message_count: r.get(6)?,
        reaction_score: r.get(7)?,
        points: r.get(8)?,
        avatar_url: r.get(9)?,
        url: r.get(10)?,
        last_crawled_at: r.get(11)?,
        posts_downloaded: r.get(12)?,
        profile_posts_downloaded: r.get(13)?,
        profile_archived: r.get::<_, Option<i64>>(11)?.is_some(),
        is_staff: r.get::<_, i64>(14)? != 0,
        banner_id: r.get(15)?,
        medal_count: r.get(16)?,
        banner_url: r.get(17)?,
        about_archived: r.get::<_, Option<i64>>(18)?.is_some(),
    })
}

pub const MEMBER_COLS: &str = "m.id, m.username, m.user_title, m.location, m.joined_at,
    m.last_seen_at, m.message_count, m.reaction_score, m.points, m.avatar_url,
    m.url, m.last_crawled_at,
    (SELECT COUNT(*) FROM posts p WHERE p.author_id = m.id) AS posts_downloaded,
    (SELECT COUNT(*) FROM profile_posts pp WHERE pp.wall_member_id = m.id) AS profile_posts_downloaded,
    m.is_staff, m.banner_id, m.medal_count,
    (SELECT image_url FROM banners b WHERE b.id = m.banner_id) AS banner_url,
    m.about_fetched_at";

pub fn map_profile_post(r: &rusqlite::Row) -> Result<ProfilePost> {
    Ok(ProfilePost {
        id: r.get(0)?,
        wall_member_id: r.get(1)?,
        author_id: r.get(2)?,
        author_name: r.get(3)?,
        author_avatar_url: r.get(4)?,
        created_at: r.get(5)?,
        bbcode: r.get(6)?,
        url: r.get(7)?,
        reactions: ReactionInfo::default(),
        attachments: Vec::new(),
        comment_count: r.get(8)?,
    })
}

// Author display (name/avatar) is read from members via author_id; callers must
// `LEFT JOIN members m ON m.id = pp.author_id`.
pub const PROFILE_POST_COLS: &str =
    "pp.id, pp.wall_member_id, pp.author_id, m.username AS author_name,
     m.avatar_url AS author_avatar_url, pp.created_at, pp.bbcode, pp.url,
     (SELECT COUNT(*) FROM profile_post_comments c WHERE c.profile_post_id = pp.id) AS comment_count";

pub fn map_smilie(r: &rusqlite::Row) -> Result<Smilie> {
    Ok(Smilie {
        shortname: r.get(0)?,
        name: r.get(1)?,
        image_url: r.get(2)?,
        is_sprite: r.get::<_, i64>(3)? != 0,
        x: r.get(4)?,
        y: r.get(5)?,
        w: r.get(6)?,
        h: r.get(7)?,
        sized: r.get::<_, i64>(8)? != 0,
    })
}

pub const SMILIE_COLS: &str = "shortname, name, image_url, is_sprite, x, y, w, h, sized";
