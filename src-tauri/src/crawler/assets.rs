//! Asset storage: every downloaded file lives under
//! `{archive_dir}/assets/{kind}/{sha1-of-url}{ext}` and is recorded in the
//! `assets` table, keyed by its absolute source URL.

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension};

pub fn asset_rel_path(url: &str, kind: &str, content_type: Option<&str>) -> String {
    let hash = sha1_smol::Sha1::from(url.as_bytes()).digest().to_string();
    let ext = guess_ext(url, content_type);
    format!("assets/{kind}/{hash}{ext}")
}

fn guess_ext(url: &str, content_type: Option<&str>) -> &'static str {
    if let Some(ct) = content_type {
        let ct = ct.split(';').next().unwrap_or("").trim();
        match ct {
            "image/jpeg" => return ".jpg",
            "image/png" => return ".png",
            "image/gif" => return ".gif",
            "image/webp" => return ".webp",
            "image/svg+xml" => return ".svg",
            "application/zip" => return ".zip",
            "application/pdf" => return ".pdf",
            _ => {}
        }
    }
    let path = url.split(['?', '#']).next().unwrap_or(url).to_lowercase();
    for ext in [
        ".jpg", ".jpeg", ".png", ".gif", ".webp", ".svg", ".zip", ".pdf", ".txt", ".json",
    ] {
        if path.ends_with(ext) {
            return if ext == ".jpeg" { ".jpg" } else { ext };
        }
    }
    ".bin"
}

pub fn record_pending(conn: &Connection, url: &str, kind: &str) -> rusqlite::Result<bool> {
    let n = conn.execute(
        "INSERT OR IGNORE INTO assets(url, kind, status) VALUES(?1, ?2, 'pending')",
        params![url, kind],
    )?;
    Ok(n > 0)
}

pub fn asset_status(conn: &Connection, url: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row("SELECT status FROM assets WHERE url = ?1", [url], |r| {
        r.get(0)
    })
    .optional()
}

pub fn mark_done(
    conn: &Connection,
    url: &str,
    rel_path: &str,
    size: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE assets SET status = 'done', local_path = ?2, size_bytes = ?3, downloaded_at = ?4
         WHERE url = ?1",
        params![url, rel_path, size, crate::db::now()],
    )?;
    Ok(())
}

pub fn mark_failed(conn: &Connection, url: &str) -> rusqlite::Result<()> {
    conn.execute("UPDATE assets SET status = 'failed' WHERE url = ?1", [url])?;
    Ok(())
}

pub fn write_file(archive_dir: &str, rel_path: &str, bytes: &[u8]) -> Result<PathBuf, String> {
    let full = Path::new(archive_dir).join(rel_path);
    if let Some(parent) = full.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create asset directory: {e}"))?;
    }
    std::fs::write(&full, bytes)
        .map_err(|e| format!("Could not write {}: {e}", full.display()))?;
    Ok(full)
}

pub fn save_raw_page(archive_dir: &str, rel_path: &str, html: &str) {
    let _ = write_file(archive_dir, rel_path, html.as_bytes());
}
