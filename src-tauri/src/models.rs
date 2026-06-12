use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Category {
    pub id: i64,
    pub parent_category_id: Option<i64>,
    pub title: String,
    pub description: Option<String>,
    pub url: String,
    pub position: i64,
    pub last_crawled_at: Option<i64>,
    pub forum_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct Forum {
    pub id: i64,
    pub category_id: Option<i64>,
    pub parent_forum_id: Option<i64>,
    pub title: String,
    pub description: Option<String>,
    pub url: String,
    pub thread_count: i64,
    pub message_count: i64,
    pub position: i64,
    pub last_crawled_at: Option<i64>,
    pub threads_downloaded: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ThreadRow {
    pub id: i64,
    pub forum_id: Option<i64>,
    pub title: String,
    pub prefix: Option<String>,
    pub tags: Vec<String>,
    pub url: String,
    pub author_id: Option<i64>,
    pub author_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub created_at: Option<i64>,
    pub reply_count: i64,
    pub view_count: i64,
    pub is_sticky: bool,
    pub is_locked: bool,
    /// Last-post fields are derived from `last_post_id` (joins posts + members).
    pub last_post_at: Option<i64>,
    pub last_post_author: Option<String>,
    pub last_post_id: Option<i64>,
    pub page_count: i64,
    pub pages_crawled: i64,
    pub posts_downloaded: i64,
    pub last_crawled_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Post {
    pub id: i64,
    pub thread_id: i64,
    pub position: i64,
    pub author_id: Option<i64>,
    pub author_name: Option<String>,
    pub author_title: Option<String>,
    pub author_avatar_url: Option<String>,
    pub created_at: Option<i64>,
    pub edited_at: Option<i64>,
    pub bbcode: String,
    pub fetched_at: Option<i64>,
    /// Filled by the command rather than the row mapper.
    pub attachments: Vec<Attachment>,
    /// Filled by the command rather than the row mapper.
    pub reactions: ReactionInfo,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReactionType {
    pub reaction_id: i64,
    pub name: Option<String>,
    pub image_url: Option<String>,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub sized: bool,
    pub count: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct ReactionInfo {
    pub types: Vec<ReactionType>,
    pub total: i64,
    /// First reactor names (capped) for the "A, B and N others" summary.
    pub reactors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReactionEntry {
    pub member_id: i64,
    pub member_name: Option<String>,
    pub member_avatar_url: Option<String>,
    pub reaction_id: i64,
    pub reaction_name: Option<String>,
    pub image_url: Option<String>,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub sized: bool,
    pub reacted_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Attachment {
    pub id: i64,
    pub url: String,
    pub name: Option<String>,
    pub thumb_url: Option<String>,
    pub is_image: bool,
    pub size: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PostWithThread {
    #[serde(flatten)]
    pub post: Post,
    pub thread_title: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Member {
    pub id: i64,
    pub username: String,
    pub user_title: Option<String>,
    pub location: Option<String>,
    pub joined_at: Option<i64>,
    pub last_seen_at: Option<i64>,
    pub message_count: i64,
    pub reaction_score: i64,
    pub points: i64,
    pub avatar_url: Option<String>,
    pub url: String,
    pub last_crawled_at: Option<i64>,
    pub posts_downloaded: i64,
    pub profile_posts_downloaded: i64,
    /// True once the full profile page has been archived (vs a stub discovered
    /// only as a thread/post author).
    pub profile_archived: bool,
    pub about_archived: bool,
    pub is_staff: bool,
    pub banner_id: Option<String>,
    pub banner_url: Option<String>,
    pub medal_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MemberRef {
    pub id: i64,
    pub username: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrophyRow {
    pub trophy_id: i64,
    pub name: String,
    pub value: i64,
    pub description: Option<String>,
    pub awarded_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MedalRow {
    pub medal_id: i64,
    pub name: String,
    pub image_url: Option<String>,
    pub description: Option<String>,
    pub awarded_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct MemberAbout {
    pub about_you: Option<String>,
    pub signature: Option<String>,
    pub birthday: Option<String>,
    pub website: Option<String>,
    pub location: Option<String>,
    pub about_me: Option<String>,
    pub first_language: Option<String>,
    pub primarily_uses: Option<String>,
    pub interests: Option<String>,
    pub gender: Option<String>,
    pub occupation: Option<String>,
    pub yahoo: Option<String>,
    pub skype: Option<String>,
    pub facebook: Option<String>,
    pub twitter: Option<String>,
    pub following: Vec<MemberRef>,
    pub followers: Vec<MemberRef>,
    pub trophies: Vec<TrophyRow>,
    pub medals: Vec<MedalRow>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfilePost {
    pub id: i64,
    /// The member whose wall this post sits on.
    pub wall_member_id: i64,
    /// The poster (may differ from the wall owner); name/avatar derived from it.
    pub author_id: Option<i64>,
    pub author_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub created_at: Option<i64>,
    pub bbcode: String,
    pub url: String,
    /// Filled by the command rather than the row mapper.
    pub reactions: ReactionInfo,
    /// Filled by the command rather than the row mapper.
    pub attachments: Vec<Attachment>,
    pub comment_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfilePostComment {
    pub id: i64,
    pub profile_post_id: i64,
    pub author_id: Option<i64>,
    pub author_name: Option<String>,
    pub author_avatar_url: Option<String>,
    pub created_at: Option<i64>,
    pub bbcode: String,
    pub attachments: Vec<Attachment>,
    pub reactions: ReactionInfo,
}

#[derive(Debug, Clone, Serialize)]
pub struct Smilie {
    pub shortname: String,
    pub name: Option<String>,
    pub image_url: Option<String>,
    pub is_sprite: bool,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub sized: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReactionDef {
    pub id: i64,
    pub name: Option<String>,
    pub image_url: Option<String>,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub sized: bool,
    pub used_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct MedalCatalog {
    pub id: i64,
    pub name: String,
    pub image_url: Option<String>,
    pub description: Option<String>,
    pub awarded_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TrophyCatalog {
    pub id: i64,
    pub name: String,
    pub value: i64,
    pub description: Option<String>,
    pub awarded_count: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct BannerCatalog {
    pub id: String,
    pub image_url: Option<String>,
    pub member_count: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct MiscData {
    pub smilies: Vec<Smilie>,
    pub reactions: Vec<ReactionDef>,
    pub medals: Vec<MedalCatalog>,
    pub trophies: Vec<TrophyCatalog>,
    pub banners: Vec<BannerCatalog>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueueItem {
    pub id: i64,
    pub url: String,
    pub kind: String,
    pub label: Option<String>,
    /// Optional JSON context carried with the job (e.g. member-search options).
    pub meta: Option<String>,
    pub priority: i64,
    pub status: String,
    pub retries: i64,
    pub last_error: Option<String>,
    pub added_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct QueueCounts {
    pub pending: i64,
    pub in_progress: i64,
    pub done: i64,
    pub failed: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LogEntry {
    pub id: i64,
    pub at: i64,
    pub level: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Stats {
    pub categories: i64,
    pub forums: i64,
    pub threads: i64,
    pub posts: i64,
    pub members: i64,
    pub misc: i64,
    pub assets_done: i64,
    pub assets_total: i64,
    pub db_bytes: i64,
    pub assets_bytes: i64,
    pub raw_bytes: i64,
    pub archive_bytes: i64,
    pub archive_dir: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineState {
    pub running: bool,
    pub current: Option<String>,
    pub counts: QueueCounts,
}

#[derive(Debug, Clone, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub total: i64,
}
