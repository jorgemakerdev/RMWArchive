export interface Settings {
  archive_dir: string;
  base_url: string;
  user_agent: string;
  page_delay_ms: number;
  asset_delay_ms: number;
  max_retries: number;
  download_avatars: boolean;
  download_attachments: boolean;
  download_external_images: boolean;
  save_raw_html: boolean;
  member_content_pages: number;
  viewer_posts_per_page: number;
  auto_archive_thread_members: boolean;
  /** 0 = off, 1 = only the thread's first post, 2 = every reacted post. */
  post_reactions_mode: number;
  /** 0 = off, 1 = profile posts only, 2 = profile posts and their comments. */
  profile_post_reactions_mode: number;
  onboarded: boolean;
}

export interface Category {
  id: number;
  parent_category_id: number | null;
  title: string;
  description: string | null;
  url: string;
  position: number;
  last_crawled_at: number | null;
  forum_count: number;
}

export interface Forum {
  id: number;
  category_id: number | null;
  parent_forum_id: number | null;
  title: string;
  description: string | null;
  url: string;
  thread_count: number;
  message_count: number;
  position: number;
  last_crawled_at: number | null;
  threads_downloaded: number;
}

export interface ThreadRow {
  id: number;
  forum_id: number | null;
  title: string;
  prefix: string | null;
  tags: string[];
  url: string;
  author_id: number | null;
  author_name: string | null;
  author_avatar_url: string | null;
  created_at: number | null;
  reply_count: number;
  view_count: number;
  is_sticky: boolean;
  is_locked: boolean;
  last_post_at: number | null;
  last_post_author: string | null;
  last_post_id: number | null;
  page_count: number;
  pages_crawled: number;
  posts_downloaded: number;
  last_crawled_at: number | null;
}

export interface Attachment {
  id: number;
  url: string;
  name: string | null;
  thumb_url: string | null;
  is_image: boolean;
  size: string | null;
  width: number | null;
  height: number | null;
}

export interface ReactionType {
  reaction_id: number;
  name: string | null;
  image_url: string | null;
  x: number;
  y: number;
  w: number;
  h: number;
  sized: boolean;
  count: number;
}

export interface ReactionInfo {
  types: ReactionType[];
  total: number;
  /** Capped reactor names for the "A, B and N others" summary. */
  reactors: string[];
}

export type ReactionTarget = "post" | "profile_post" | "comment";

export interface ReactionEntry {
  member_id: number;
  member_name: string | null;
  member_avatar_url: string | null;
  reaction_id: number;
  reaction_name: string | null;
  image_url: string | null;
  x: number;
  y: number;
  w: number;
  h: number;
  sized: boolean;
  reacted_at: number | null;
}

export interface Post {
  id: number;
  thread_id: number;
  position: number;
  author_id: number | null;
  author_name: string | null;
  author_title: string | null;
  author_avatar_url: string | null;
  created_at: number | null;
  edited_at: number | null;
  bbcode: string;
  fetched_at: number | null;
  attachments: Attachment[];
  reactions: ReactionInfo;
}

export interface Smilie {
  shortname: string;
  name: string | null;
  image_url: string | null;
  is_sprite: boolean;
  x: number;
  y: number;
  w: number;
  h: number;
  sized: boolean;
}

export interface PostWithThread extends Post {
  thread_title: string;
}

export interface ReactionDef {
  id: number;
  name: string | null;
  image_url: string | null;
  x: number;
  y: number;
  w: number;
  h: number;
  sized: boolean;
  used_count: number;
}

export interface MedalCatalog {
  id: number;
  name: string;
  image_url: string | null;
  description: string | null;
  awarded_count: number;
}

export interface TrophyCatalog {
  id: number;
  name: string;
  value: number;
  description: string | null;
  awarded_count: number;
}

export interface BannerCatalog {
  id: string;
  image_url: string | null;
  member_count: number;
}

export interface MiscData {
  smilies: Smilie[];
  reactions: ReactionDef[];
  medals: MedalCatalog[];
  trophies: TrophyCatalog[];
  banners: BannerCatalog[];
}

export interface EmoteExport {
  emotes: number;
  images: number;
  missing: number;
  path: string;
}

export interface Member {
  id: number;
  username: string;
  user_title: string | null;
  location: string | null;
  joined_at: number | null;
  last_seen_at: number | null;
  message_count: number;
  reaction_score: number;
  points: number;
  avatar_url: string | null;
  url: string;
  last_crawled_at: number | null;
  posts_downloaded: number;
  profile_posts_downloaded: number;
  profile_archived: boolean;
  about_archived: boolean;
  is_staff: boolean;
  banner_id: string | null;
  banner_url: string | null;
  medal_count: number;
}

export interface MemberRef {
  id: number;
  username: string;
  avatar_url: string | null;
}

export interface TrophyRow {
  trophy_id: number;
  name: string;
  value: number;
  description: string | null;
  awarded_at: number | null;
}

export interface MedalRow {
  medal_id: number;
  name: string;
  image_url: string | null;
  description: string | null;
  awarded_at: number | null;
}

export interface MemberAbout {
  about_you: string | null;
  signature: string | null;
  birthday: string | null;
  website: string | null;
  location: string | null;
  about_me: string | null;
  first_language: string | null;
  primarily_uses: string | null;
  interests: string | null;
  gender: string | null;
  occupation: string | null;
  yahoo: string | null;
  skype: string | null;
  facebook: string | null;
  twitter: string | null;
  following: MemberRef[];
  followers: MemberRef[];
  trophies: TrophyRow[];
  medals: MedalRow[];
}

export interface ProfilePost {
  id: number;
  wall_member_id: number;
  author_id: number | null;
  author_name: string | null;
  author_avatar_url: string | null;
  created_at: number | null;
  bbcode: string;
  url: string;
  reactions: ReactionInfo;
  attachments: Attachment[];
  comment_count: number;
}

export interface ProfilePostComment {
  id: number;
  profile_post_id: number;
  author_id: number | null;
  author_name: string | null;
  author_avatar_url: string | null;
  created_at: number | null;
  bbcode: string;
  attachments: Attachment[];
  reactions: ReactionInfo;
}

export interface QueueItem {
  id: number;
  url: string;
  kind: string;
  label: string | null;
  priority: number;
  status: string;
  retries: number;
  last_error: string | null;
  added_at: number;
  updated_at: number;
}

export interface QueueCounts {
  pending: number;
  in_progress: number;
  done: number;
  failed: number;
}

export interface LogEntry {
  id: number;
  at: number;
  level: string;
  message: string;
}

export interface Stats {
  categories: number;
  forums: number;
  threads: number;
  posts: number;
  members: number;
  misc: number;
  assets_done: number;
  assets_total: number;
  db_bytes: number;
  assets_bytes: number;
  raw_bytes: number;
  archive_bytes: number;
  archive_dir: string;
}

export interface EngineState {
  running: boolean;
  current: string | null;
  counts: QueueCounts;
}

export interface PageOf<T> {
  items: T[];
  total: number;
}

export interface ThreadPosts {
  thread: ThreadRow;
  posts: Post[];
  page: number;
  page_count: number;
}
