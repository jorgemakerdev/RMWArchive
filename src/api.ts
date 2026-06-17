import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  Category,
  EmoteExport,
  EngineState,
  Forum,
  LogEntry,
  Member,
  MemberAbout,
  MiscData,
  PageOf,
  PostWithThread,
  ProfilePost,
  ProfilePostComment,
  QueueItem,
  ReactionEntry,
  ReactionTarget,
  Settings,
  Smilie,
  Stats,
  ThreadPosts,
  ThreadRow,
} from "./types";

// Archived content uses an asset marker until it is rendered through this URI scheme.
const ASSET_BASE = convertFileSrc("", "archive");

export function resolveAssetMarkers(html: string): string {
  return html.split("asset://local/").join(ASSET_BASE);
}

export function resolveAssetUrl(url: string | null): string | null {
  if (!url) return null;
  return url.startsWith("asset://local/")
    ? ASSET_BASE + url.slice("asset://local/".length)
    : url;
}

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  setSettings: (newSettings: Settings) =>
    invoke<Settings>("set_settings", { newSettings }),
  siteOnline: () => invoke<boolean>("site_online"),
  getStats: () => invoke<Stats>("get_stats"),
  getActivity: (limit = 60) => invoke<LogEntry[]>("get_activity", { limit }),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),

  engineStatus: () => invoke<EngineState>("engine_status"),
  engineSetRunning: (run: boolean) => invoke<void>("engine_set_running", { run }),

  discoverRoot: () => invoke<void>("discover_root"),
  archiveForum: (forumId: number) => invoke<void>("archive_forum", { forumId }),
  archiveAll: () => invoke<number>("archive_all"),
  archiveThread: (url: string) => invoke<void>("archive_thread", { url }),
  // `profilePosts` is a 3-state mode: 0 = skip, 1 = wall posts, 2 = posts + comments.
  archiveMember: (url: string, profilePosts: number, wantPosts: boolean) =>
    invoke<void>("archive_member", { url, profilePosts, wantPosts }),
  refreshMember: (memberId: number, profilePosts: number, wantPosts: boolean) =>
    invoke<void>("refresh_member", { memberId, profilePosts, wantPosts }),

  queueList: (status?: string, limit = 100) =>
    invoke<QueueItem[]>("queue_list", { status: status ?? null, limit }),
  queueRetryFailed: () => invoke<number>("queue_retry_failed"),
  queueClearDone: () => invoke<number>("queue_clear_done"),
  queueClearPending: () => invoke<number>("queue_clear_pending"),
  queueClearFailed: () => invoke<number>("queue_clear_failed"),
  queueRemove: (id: number) => invoke<void>("queue_remove", { id }),

  listCategories: () => invoke<Category[]>("list_categories"),
  listForums: () => invoke<Forum[]>("list_forums"),
  listThreads: (opts: {
    forumId?: number | null;
    query?: string | null;
    onlyDownloaded?: boolean;
    page?: number;
    perPage?: number;
  }) =>
    invoke<PageOf<ThreadRow>>("list_threads", {
      forumId: opts.forumId ?? null,
      query: opts.query ?? null,
      onlyDownloaded: opts.onlyDownloaded ?? false,
      page: opts.page ?? 1,
      perPage: opts.perPage ?? 50,
    }),
  threadPosts: (threadId: number, page = 1) =>
    invoke<ThreadPosts>("thread_posts", { threadId, page }),
  listMembers: (query?: string) =>
    invoke<Member[]>("list_members", { query: query ?? null }),
  getMember: (memberId: number) => invoke<Member>("get_member", { memberId }),
  getMemberAbout: (memberId: number) =>
    invoke<MemberAbout>("get_member_about", { memberId }),
  memberPosts: (memberId: number, page = 1, perPage = 20) =>
    invoke<PageOf<PostWithThread>>("member_posts", { memberId, page, perPage }),
  memberProfilePosts: (memberId: number, page = 1, perPage = 10) =>
    invoke<PageOf<ProfilePost>>("member_profile_posts", { memberId, page, perPage }),
  profilePostComments: (profilePostId: number) =>
    invoke<ProfilePostComment[]>("profile_post_comments", { profilePostId }),
  reactionList: (kind: ReactionTarget, targetId: number) =>
    invoke<ReactionEntry[]>("reaction_list", { kind, targetId }),
  getSmilies: () => invoke<Smilie[]>("get_smilies"),
  getMisc: () => invoke<MiscData>("get_misc"),
  exportEmotes: (dest: string) => invoke<EmoteExport>("export_emotes", { dest }),
};

export function onEngine(cb: (s: EngineState) => void) {
  return listen<EngineState>("engine", (e) => cb(e.payload));
}
export function onLog(cb: (l: LogEntry) => void) {
  return listen<LogEntry>("log", (e) => cb(e.payload));
}
export function onDataChanged(cb: () => void) {
  return listen("data-changed", () => cb());
}
