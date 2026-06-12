use serde::{Deserialize, Serialize};

pub const FORUM_BASE: &str = "https://forums.rpgmakerweb.com";

/// Politeness floors. The forum's robots.txt asks generic crawlers for a
/// 10-second delay, which is also the default page delay.
pub const MIN_PAGE_DELAY_MS: u64 = 2_000;
pub const MIN_ASSET_DELAY_MS: u64 = 500;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub archive_dir: String,
    pub base_url: String,
    pub user_agent: String,
    pub page_delay_ms: u64,
    pub asset_delay_ms: u64,
    pub max_retries: u32,
    pub download_avatars: bool,
    pub download_attachments: bool,
    pub download_external_images: bool,
    pub save_raw_html: bool,
    pub member_content_pages: u32,
    pub viewer_posts_per_page: u32,
    pub auto_archive_thread_members: bool,
    /// How thoroughly to crawl per-post reaction lists:
    /// 0 = off, 1 = only the thread's first post, 2 = every reacted post.
    pub post_reactions_mode: u8,
    /// How thoroughly to crawl profile-post reaction lists:
    /// 0 = off, 1 = profile posts only, 2 = profile posts and their comments.
    pub profile_post_reactions_mode: u8,
    pub onboarded: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            archive_dir: String::new(),
            base_url: FORUM_BASE.to_string(),
            user_agent: "RMWArchive (personal offline archive; conservative rate)".to_string(),
            page_delay_ms: 10_000,
            asset_delay_ms: 750,
            max_retries: 3,
            download_avatars: true,
            download_attachments: true,
            download_external_images: false,
            save_raw_html: true,
            member_content_pages: 5,
            viewer_posts_per_page: 20,
            auto_archive_thread_members: false,
            post_reactions_mode: 2,
            profile_post_reactions_mode: 2,
            onboarded: false,
        }
    }
}

impl Settings {
    pub fn clamped(mut self) -> Self {
        self.page_delay_ms = self.page_delay_ms.max(MIN_PAGE_DELAY_MS);
        self.asset_delay_ms = self.asset_delay_ms.max(MIN_ASSET_DELAY_MS);
        self.max_retries = self.max_retries.min(10);
        self.member_content_pages = self.member_content_pages.clamp(1, 50);
        self.viewer_posts_per_page = self.viewer_posts_per_page.clamp(5, 100);
        self.post_reactions_mode = self.post_reactions_mode.min(2);
        self.profile_post_reactions_mode = self.profile_post_reactions_mode.min(2);
        if self.base_url.trim().is_empty() {
            self.base_url = FORUM_BASE.to_string();
        }
        self.base_url = self.base_url.trim_end_matches('/').to_string();
        if self.user_agent.trim().is_empty() {
            self.user_agent = Settings::default().user_agent;
        }
        self
    }
}

pub fn load(conn: &rusqlite::Connection) -> Settings {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'app'",
            [],
            |r| r.get(0),
        )
        .ok();
    raw.and_then(|s| serde_json::from_str::<Settings>(&s).ok())
        .map(Settings::clamped)
        .unwrap_or_default()
}

pub fn save(conn: &rusqlite::Connection, settings: &Settings) -> Result<(), rusqlite::Error> {
    let json = serde_json::to_string(settings).expect("settings serialize");
    conn.execute(
        "INSERT INTO settings(key, value) VALUES('app', ?1)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        [&json],
    )?;
    Ok(())
}
