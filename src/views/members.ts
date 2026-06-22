import { openUrl } from "@tauri-apps/plugin-opener";
import { api, resolveAssetUrl } from "../api";
import { renderAttachments, renderBBCode, renderReactions, wireBBCode } from "../bbcode";
import { choiceHtml, choiceValue, wireChoices } from "../components/choice";
import { showAlert } from "../components/modal";
import { avatarImg, esc, fmtDate, fmtNum, timeAgo } from "../format";
import { icon } from "../icons";
import { gotoMember, gotoThread } from "../main";
import type {
  MedalRow,
  Member,
  MemberAbout,
  MemberRef,
  ProfilePostComment,
  TrophyRow,
} from "../types";
import { pagerHtml, wirePager } from "./forum";

const state = {
  query: "",
  selectedId: null as number | null,
  postPage: 1,
  profilePostPage: 1,
  memberTab: "posts",
};

// Members-menu-local archive options (persisted), applied only to manual
// archiving via "Archive Member" / "Re-archive". `profilePosts` is a 3-state
// crawl mode: 0 = skip, 1 = wall posts, 2 = posts + their comments.
const OPTS_KEY = "rmw.members.archiveOpts";
type ArchiveOpts = { profilePosts: number; posts: boolean };

const PROFILE_POSTS_OPTS = [
  { value: 0, label: "Don't crawl", desc: "Skip the member's wall entirely." },
  { value: 1, label: "Profile posts only", desc: "Their wall posts, without comments." },
  { value: 2, label: "Posts and comments", desc: "Wall posts and every comment under them." },
];

function loadOpts(): ArchiveOpts {
  try {
    const o = JSON.parse(localStorage.getItem(OPTS_KEY) ?? "");
    // Migrate the old boolean flag: true -> full (2), false -> skip (0).
    const pp =
      typeof o.profilePosts === "number"
        ? Math.min(2, Math.max(0, o.profilePosts))
        : o.profilePosts === false
          ? 0
          : 2;
    return { profilePosts: pp, posts: o.posts !== false };
  } catch {
    return { profilePosts: 2, posts: true };
  }
}
function currentOpts(): ArchiveOpts {
  const p = document.getElementById("opt-posts") as HTMLInputElement | null;
  return { profilePosts: choiceValue(document, "member-profileposts"), posts: p?.checked ?? true };
}
function persistOpts() {
  localStorage.setItem(OPTS_KEY, JSON.stringify(currentOpts()));
}

export async function render(container: HTMLElement, params?: Record<string, unknown>) {
  if (params?.query !== undefined) state.query = String(params.query);
  if (params?.memberId !== undefined) {
    state.selectedId = Number(params.memberId);
    state.postPage = 1;
    state.profilePostPage = 1;
  }

  const opts = loadOpts();

  container.innerHTML = `
  <div class="view view-members three-col">
    <aside class="panel col-tree">
      <div class="panel-header">${icon("users")} ARCHIVED MEMBERS</div>
      <div class="member-search">
        <input type="text" id="member-filter" class="input" placeholder="Filter members…" value="${esc(state.query)}"/>
      </div>
      <div class="member-list" id="member-list"><div class="loading">Loading…</div></div>
    </aside>
    <section class="col-main" id="member-profile">
      <div class="panel empty-panel"><div class="empty">Select a member, or add one on the right.</div></div>
    </section>
    <aside class="col-side">
      <div class="panel sel-panel">
        <div class="panel-header">${icon("info")} SELECTION
          <span class="sel-status" id="member-sel-status"></span>
        </div>
        <div class="side-body" id="member-selection">
          <p class="hint">Select a member to see archiving progress.</p>
        </div>
      </div>
      <div class="panel">
        <div class="panel-header">${icon("user-plus")} ADD MEMBER PROFILE</div>
        <div class="side-body">
          <p class="hint">Paste a public member profile URL. Only publicly visible data is archived.</p>
          <input type="text" id="member-url" class="input" placeholder="https://forums.rpgmakerweb.com/members/name.12345/"/>
          <button class="btn btn-primary btn-block" id="btn-add-member">${icon("download")} Archive Member</button>
          <div class="form-error" id="member-error"></div>
        </div>
      </div>
      <div class="panel">
        <div class="panel-header">${icon("bolt")} MEMBER SETTINGS</div>
        <div class="side-body">
          <p class="hint">These options apply only to members you archive manually.</p>
          <label class="choice-field"><span>Crawl profile posts</span>
            ${choiceHtml("member-profileposts", PROFILE_POSTS_OPTS, opts.profilePosts)}</label>
          <label class="checkbox"><input type="checkbox" id="opt-posts" ${opts.posts ? "checked" : ""}/> Posts (threads &amp; posts)</label>
        </div>
      </div>
    </aside>
  </div>`;

  const filter = document.getElementById("member-filter") as HTMLInputElement;
  let timer: number | undefined;
  filter.addEventListener("input", () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => {
      state.query = filter.value.trim();
      void renderList();
    }, 250);
  });

  wireChoices(container);
  container.addEventListener("choicechange", persistOpts);
  document.getElementById("opt-posts")?.addEventListener("change", persistOpts);

  document.getElementById("btn-add-member")!.addEventListener("click", async () => {
    const input = document.getElementById("member-url") as HTMLInputElement;
    const { profilePosts: wantProfile, posts: wantPosts } = currentOpts();
    const errEl = document.getElementById("member-error")!;
    errEl.textContent = "";
    errEl.className = "form-error";
    if (!input.value.trim()) return;
    try {
      await api.archiveMember(input.value.trim(), wantProfile, wantPosts);
      input.value = "";
      errEl.textContent = "Queued — see Downloads for progress.";
      errEl.className = "form-ok";
    } catch (e) {
      errEl.textContent = String(e);
    }
  });

  await renderList();
  if (state.selectedId !== null) await renderProfile(state.selectedId);
}

async function renderList() {
  const listEl = document.getElementById("member-list");
  if (!listEl) return;
  const members = await api.listMembers(state.query || undefined);
  if (!members.length) {
    listEl.innerHTML = `<div class="empty">No archived members${state.query ? " match the filter" : " yet"}.</div>`;
    return;
  }
  listEl.innerHTML = members.map(memberRow).join("");
  listEl.querySelectorAll<HTMLElement>(".member-row").forEach((row) => {
    row.addEventListener("click", () => {
      state.selectedId = Number(row.dataset.id);
      state.postPage = 1;
      state.profilePostPage = 1;
      listEl.querySelectorAll(".member-row").forEach((r) => r.classList.remove("is-active"));
      row.classList.add("is-active");
      void renderProfile(state.selectedId!);
    });
  });
}

function avatarHtml(m: Pick<Member, "avatar_url" | "username">, cls: string): string {
  return avatarImg(resolveAssetUrl(m.avatar_url), m.username, cls);
}

function memberRow(m: Member): string {
  const sub = m.profile_archived
    ? `${fmtNum(m.posts_downloaded)} posts saved`
    : `discovered — not archived`;
  return `
  <div class="member-row ${state.selectedId === m.id ? "is-active" : ""}" data-id="${m.id}">
    ${avatarHtml(m, "avatar-s")}
    <div class="member-row-main">
      <div class="member-row-name">${esc(m.username)}</div>
      <div class="member-row-sub">${sub}</div>
    </div>
    ${m.profile_archived ? "" : `<span class="member-stub-dot" title="Discovered stub">${icon("download")}</span>`}
  </div>`;
}

async function renderProfile(memberId: number) {
  const el = document.getElementById("member-profile");
  if (!el) return;
  el.innerHTML = `<div class="panel"><div class="loading">Loading…</div></div>`;

  let m: Member;
  try {
    m = await api.getMember(memberId);
  } catch (e) {
    el.innerHTML = `<div class="panel"><div class="empty">${esc(String(e))}</div></div>`;
    return;
  }

  const stub = !m.profile_archived;
  const statline = stub
    ? `<div class="member-discovered">${icon("info")} Discovered as a thread/post author. Archive the full profile to capture stats, about, and profile posts.</div>`
    : `<div class="member-statline">
          <span><b>${fmtNum(m.message_count)}</b> messages</span>
          <span><b>${fmtNum(m.reaction_score)}</b> reactions</span>
          <span><b>${fmtNum(m.points)}</b> points</span>
          ${m.medal_count > 0 ? `<span><b>${fmtNum(m.medal_count)}</b> medals</span>` : ""}
          <span>joined <b>${fmtDate(m.joined_at)}</b></span>
        </div>`;

  const bannerUrl = resolveAssetUrl(m.banner_url);
  const banner = bannerUrl
    ? `<span class="member-banner" title="${esc(m.banner_id ?? "")}"><img src="${esc(bannerUrl)}" alt="${esc(m.banner_id ?? "")}" loading="lazy"/></span>`
    : m.banner_id
      ? `<span class="member-banner member-banner--text">${esc(m.banner_id)}</span>`
      : "";
  const staffBadge = m.is_staff ? `<span class="chip chip-staff">${icon("shield-check")} Staff</span>` : "";
  const badges = staffBadge || banner ? `<div class="member-badges">${staffBadge}${banner}</div>` : "";

  el.innerHTML = `
    <div class="panel member-header">
      ${avatarHtml(m, "avatar-l")}
      <div class="member-header-main">
        <h2>${esc(m.username)}</h2>
        ${badges}
        <div class="member-blurb">${esc(m.user_title ?? "")}${m.location ? ` · From ${esc(m.location)}` : ""}</div>
        ${statline}
      </div>
      <button class="btn btn-xs member-open-online" id="member-open-online" title="Open profile online">${icon("external-link")} original</button>
    </div>
    <div class="panel member-content">
      <div class="member-tabs" id="member-tabs">
        ${tabButtons(m)}
      </div>
      <div class="member-tab-body" id="member-tab-body"></div>
    </div>
  `;

  document.getElementById("member-open-online")?.addEventListener("click", () => {
    void openUrl(m.url).catch(() => {});
  });

  renderSelectionPanel(m);

  const available = availableTabs(m);
  const active = available.includes(state.memberTab as TabId) ? state.memberTab : available[0];
  document.querySelectorAll<HTMLElement>(".member-tab").forEach((b) => {
    b.addEventListener("click", () => renderTab(m, b.dataset.tab!));
  });
  renderTab(m, active);
}

function memberStatus(m: Member): { label: string; cls: string } {
  if (!m.profile_archived) return { label: "Not archived", cls: "" };
  const postsComplete = m.message_count === 0 || m.posts_downloaded >= m.message_count;
  return m.about_archived && postsComplete
    ? { label: "Complete", cls: "chip-ok" }
    : { label: "In progress", cls: "chip-warn" };
}

function renderSelectionPanel(m: Member) {
  const statusEl = document.getElementById("member-sel-status");
  const bodyEl = document.getElementById("member-selection");
  if (!statusEl || !bodyEl) return;

  const st = memberStatus(m);
  statusEl.innerHTML = `<span class="chip ${st.cls}">${esc(st.label)}</span>`;

  const pct =
    m.message_count > 0
      ? Math.min(100, Math.round((100 * m.posts_downloaded) / m.message_count))
      : m.profile_archived
        ? 100
        : 0;
  const yn = (ok: boolean) =>
    ok
      ? `<span class="sel-yes">${icon("check")}</span>`
      : `<span class="sel-no">${icon("x")}</span>`;

  bodyEl.innerHTML = `
    <div class="sel-title">${esc(m.username)}</div>
    <div class="sel-meter-label"><span>Posts archived</span><b>${fmtNum(m.posts_downloaded)} / ${fmtNum(m.message_count)}</b></div>
    <div class="meter"><div class="meter-fill" style="width:${pct}%"></div></div>
    <div class="sel-rows">
      <div class="kv"><span>Header</span>${yn(m.profile_archived)}</div>
      <div class="kv"><span>About</span>${yn(m.about_archived)}</div>
      <div class="kv"><span>Profile posts</span><b>${fmtNum(m.profile_posts_downloaded)}</b></div>
      <div class="kv"><span>Last crawled</span><b>${m.last_crawled_at ? timeAgo(m.last_crawled_at) : "never"}</b></div>
    </div>
    <button class="btn btn-sm btn-primary btn-block" id="btn-refresh-member">${icon("download")} ${m.profile_archived ? "Re-archive" : "Archive"}</button>
  `;
  document.getElementById("btn-refresh-member")?.addEventListener("click", async () => {
    const { profilePosts, posts } = currentOpts();
    await api.refreshMember(m.id, profilePosts, posts);
    void showAlert("Queued — see Downloads for progress.", { title: "Queued", icon: "download" });
  });
}

type TabId = "about" | "profileposts" | "posts";

function availableTabs(m: Member): TabId[] {
  const tabs: TabId[] = [];
  if (m.profile_archived) tabs.push("about");
  if (m.profile_posts_downloaded > 0) tabs.push("profileposts");
  tabs.push("posts");
  return tabs;
}

function tabButtons(m: Member): string {
  const meta: Record<TabId, { label: string; icon: string }> = {
    about: { label: "About", icon: "info" },
    profileposts: { label: "Profile Posts", icon: "message-square" },
    posts: { label: "Posts", icon: "file-text" },
  };
  return availableTabs(m)
    .map(
      (id) =>
        `<button class="member-tab" data-tab="${id}">${icon(meta[id].icon)} ${meta[id].label}</button>`
    )
    .join("");
}

function renderTab(m: Member, tab: string) {
  state.memberTab = tab;
  const body = document.getElementById("member-tab-body");
  if (!body) return;
  document.querySelectorAll<HTMLElement>(".member-tab").forEach((b) => {
    b.classList.toggle("is-active", b.dataset.tab === tab);
  });

  if (tab === "about") {
    body.innerHTML = `<div class="loading">Loading…</div>`;
    void renderAboutTab(m.id);
  } else if (tab === "profileposts") {
    body.innerHTML = `<div id="member-profileposts"><div class="loading">Loading…</div></div>
      <div class="pager" id="member-profileposts-pager"></div>`;
    void renderProfilePosts(m.id);
  } else {
    body.innerHTML = `<div id="member-posts"><div class="loading">Loading…</div></div>
      <div class="pager" id="member-posts-pager"></div>`;
    void renderMemberPosts(m.id);
  }
}

const PRIMARILY_USES_LABELS: Record<string, string> = {
  "N/A": "N/A",
  RMMZ: "RPG Maker MZ",
  RMMV: "RPG Maker MV",
  RMVXA: "RPG Maker VX Ace",
  RMVX: "RPG Maker VX",
  RMXP: "RPG Maker XP",
  RM2K3: "RPG Maker 2003",
  RM2K: "RPG Maker 2000",
  IGM: "IG Maker",
  VNM: "Visual Novel Maker",
  Other: "Other",
};

function ageFromBirthday(birthday: string): number | null {
  if (!/\d{4}/.test(birthday)) return null;
  const d = new Date(birthday);
  if (isNaN(d.getTime())) return null;
  const now = new Date();
  let age = now.getFullYear() - d.getFullYear();
  const m = now.getMonth() - d.getMonth();
  if (m < 0 || (m === 0 && now.getDate() < d.getDate())) age--;
  return age >= 0 && age < 150 ? age : null;
}

function aboutRow(label: string, valueHtml: string): string {
  return `<div class="about-row"><div class="about-label">${esc(label)}</div><div class="about-value">${valueHtml}</div></div>`;
}

function refAvatar(ref: MemberRef): string {
  const url = resolveAssetUrl(ref.avatar_url);
  const inner = url
    ? `<img src="${esc(url)}" alt="${esc(ref.username)}" loading="lazy"/>`
    : `<span class="avatar-fallback">${esc(ref.username.slice(0, 2).toUpperCase())}</span>`;
  return `<a class="about-follow" data-member="${ref.id}" title="${esc(ref.username)}">${inner}</a>`;
}

function trophyRowHtml(t: TrophyRow): string {
  return `
  <li class="trophy-row">
    <span class="trophy-value">${fmtNum(t.value)}</span>
    <div class="trophy-main">
      <div class="trophy-name">${esc(t.name)}</div>
      ${t.description ? `<div class="trophy-desc">${esc(t.description)}</div>` : ""}
    </div>
    <span class="trophy-date">${fmtDate(t.awarded_at)}</span>
  </li>`;
}

function medalRowHtml(md: MedalRow): string {
  const img = resolveAssetUrl(md.image_url);
  const fig = img
    ? `<img class="medal-image" src="${esc(img)}" alt="${esc(md.name)}" loading="lazy"/>`
    : `<span class="medal-image medal-image--blank">${icon("medal")}</span>`;
  return `
  <li class="medal-row">
    ${fig}
    <div class="medal-main">
      <div class="medal-name">${esc(md.name)}</div>
      ${md.description ? `<div class="medal-desc">${esc(md.description)}</div>` : ""}
    </div>
    <span class="medal-date">${fmtDate(md.awarded_at)}</span>
  </li>`;
}

async function renderAboutTab(memberId: number) {
  const body = document.getElementById("member-tab-body");
  if (!body) return;
  let a: MemberAbout;
  try {
    a = await api.getMemberAbout(memberId);
  } catch (e) {
    body.innerHTML = `<div class="empty">${esc(String(e))}</div>`;
    return;
  }
  if (!body.isConnected) return;

  const fields: string[] = [];
  const add = (label: string, value: string | null, html?: string) => {
    if (value || html) fields.push(aboutRow(label, html ?? esc(value!)));
  };

  if (a.birthday) {
    const age = ageFromBirthday(a.birthday);
    add("Birthday", null, `${esc(a.birthday)}${age !== null ? ` <span class="about-age">(Age: ${age})</span>` : ""}`);
  }
  if (a.website) {
    add("Website", null, `<a class="about-extlink" href="${esc(a.website)}" target="_blank" rel="noreferrer">${esc(a.website)}</a>`);
  }
  add("Location", a.location);
  add("About Me", a.about_me);
  add("First Language", a.first_language);
  add(
    "Primarily Uses",
    a.primarily_uses
      ? PRIMARILY_USES_LABELS[a.primarily_uses] ?? a.primarily_uses
      : null
  );
  add("Interests", a.interests);
  add("Gender", a.gender);
  add("Occupation", a.occupation);

  const contactFields: string[] = [];
  const addContact = (label: string, value: string | null) => {
    if (value) contactFields.push(aboutRow(label, esc(value)));
  };
  addContact("Yahoo! Messenger", a.yahoo);
  addContact("Skype", a.skype);
  addContact("Facebook", a.facebook);
  addContact("Twitter", a.twitter);

  const section = (title: string, inner: string) =>
    `<div class="about-section"><h4 class="about-header">${esc(title)}</h4>${inner}</div>`;

  const followHeap = (refs: MemberRef[]) =>
    `<div class="about-heap">${refs.map(refAvatar).join("")}</div>`;

  let html = "";
  if (a.about_you) {
    html += `<div class="bb-content about-you">${renderBBCode(a.about_you)}</div>`;
  }
  if (fields.length) html += `<div class="about-fields">${fields.join("")}</div>`;
  if (contactFields.length) html += section("Contact", `<div class="about-fields">${contactFields.join("")}</div>`);
  if (a.signature) html += section("Signature", `<div class="bb-content about-signature">${renderBBCode(a.signature)}</div>`);
  if (a.following.length) html += section("Following", followHeap(a.following));
  if (a.followers.length) html += section("Followers", followHeap(a.followers));
  if (a.trophies.length) {
    html += section("Trophies", `<ol class="trophy-list">${a.trophies.map(trophyRowHtml).join("")}</ol>`);
  }
  if (a.medals.length) {
    html += section("Medals", `<ul class="medal-list">${a.medals.map(medalRowHtml).join("")}</ul>`);
  }
  if (!html) html = `<div class="empty">No About information was found on this member's profile.</div>`;

  body.innerHTML = `<div class="about-content">${html}</div>`;
  wireBBCode(body, gotoMember);
  body.querySelectorAll<HTMLElement>(".about-follow[data-member]").forEach((el) => {
    el.addEventListener("click", (e) => {
      e.preventDefault();
      gotoMember(Number(el.dataset.member));
    });
  });
}

async function renderProfilePosts(memberId: number) {
  const listEl = document.getElementById("member-profileposts");
  const pagerEl = document.getElementById("member-profileposts-pager");
  if (!listEl || !pagerEl) return;
  const PER = 10;
  const { items, total } = await api.memberProfilePosts(memberId, state.profilePostPage, PER);
  if (!items.length) {
    listEl.innerHTML = `<div class="empty">No profile posts archived.</div>`;
    pagerEl.innerHTML = "";
    return;
  }
  listEl.innerHTML = items
    .map((p) => {
      const name = p.author_name ?? "Unknown";
      const fig = avatarImg(resolveAssetUrl(p.author_avatar_url), name, "avatar-s");
      const author = p.author_id
        ? `<a class="member-post-author member-post-author--link" data-member="${p.author_id}">${fig}<span>${esc(name)}</span></a>`
        : `<span class="member-post-author">${fig}<span>${esc(name)}</span></span>`;
      const comments =
        p.comment_count > 0
          ? `<button class="btn btn-xs member-post-comments" data-comments="${p.id}">${icon("message-square")} View comments (${fmtNum(p.comment_count)})</button>`
          : "";
      return `
    <div class="member-post">
      <div class="member-post-head member-post-head--static">
        ${author}
        <span class="member-post-date">${fmtDate(p.created_at)}</span>
      </div>
      <div class="bb-content member-post-body member-post-body--full">${renderBBCode(p.bbcode)}</div>
      ${renderAttachments(p.attachments)}
      <footer class="member-post-footer">
        <div class="member-post-footer-left">${renderReactions(p.reactions, "profile_post", p.id)}</div>
        <div class="member-post-footer-right">${comments}</div>
      </footer>
    </div>`;
    })
    .join("");
  wireBBCode(listEl, gotoMember);
  listEl.querySelectorAll<HTMLElement>(".member-post-author--link[data-member]").forEach((el) => {
    el.addEventListener("click", (e) => {
      e.preventDefault();
      gotoMember(Number(el.dataset.member));
    });
  });
  listEl.querySelectorAll<HTMLElement>(".member-post-comments[data-comments]").forEach((el) => {
    el.addEventListener("click", () => openCommentsModal(Number(el.dataset.comments)));
  });
  const pageCount = Math.max(1, Math.ceil(total / PER));
  pagerEl.innerHTML = pagerHtml(state.profilePostPage, pageCount, total);
  wirePager(pagerEl, (page) => {
    state.profilePostPage = page;
    return renderProfilePosts(memberId);
  });
}

async function renderMemberPosts(memberId: number) {
  const listEl = document.getElementById("member-posts");
  const pagerEl = document.getElementById("member-posts-pager");
  if (!listEl || !pagerEl) return;

  const PER = 10;
  const { items, total } = await api.memberPosts(memberId, state.postPage, PER);
  if (!items.length) {
    listEl.innerHTML = `<div class="empty">No posts by this member archived yet. Use the “posts” option above to fetch the threads they participated in.</div>`;
    pagerEl.innerHTML = "";
    return;
  }
  listEl.innerHTML = items
    .map(
      (p) => `
    <div class="member-post" data-thread="${p.thread_id}">
      <div class="member-post-head">
        <span class="member-post-thread">${esc(p.thread_title || `Thread ${p.thread_id}`)}</span>
        <span class="member-post-date">${fmtDate(p.created_at)}</span>
      </div>
      <div class="bb-content member-post-body">${renderBBCode(p.bbcode)}${renderAttachments(p.attachments)}</div>
    </div>`
    )
    .join("");
  wireBBCode(listEl, gotoMember);
  listEl.querySelectorAll<HTMLElement>(".member-post").forEach((row) => {
    row.querySelector(".member-post-head")?.addEventListener("click", () => {
      gotoThread(Number(row.dataset.thread));
    });
  });

  const pageCount = Math.max(1, Math.ceil(total / PER));
  pagerEl.innerHTML = pagerHtml(state.postPage, pageCount, total);
  wirePager(pagerEl, (page) => {
    state.postPage = page;
    return renderMemberPosts(memberId);
  });
}

function commentHtml(c: ProfilePostComment): string {
  const name = c.author_name ?? "Unknown";
  const fig = avatarImg(resolveAssetUrl(c.author_avatar_url), name, "avatar-s");
  const author = c.author_id
    ? `<a class="comment-author comment-author--link" data-member="${c.author_id}">${fig}<span>${esc(name)}</span></a>`
    : `<span class="comment-author">${fig}<span>${esc(name)}</span></span>`;
  return `
  <div class="modal-comment">
    <div class="modal-comment-head">
      ${author}
      <span class="modal-comment-date">${fmtDate(c.created_at)}</span>
    </div>
    <div class="bb-content modal-comment-body">${renderBBCode(c.bbcode)}${renderAttachments(c.attachments)}</div>
    ${renderReactions(c.reactions, "comment", c.id)}
  </div>`;
}

async function openCommentsModal(profilePostId: number) {
  if (document.getElementById("comments-modal")) return;
  const overlay = document.createElement("div");
  overlay.id = "comments-modal";
  overlay.className = "modal-overlay";
  overlay.innerHTML = `
    <div class="modal-card panel" role="dialog" aria-modal="true">
      <div class="modal-head">
        <div class="modal-title">${icon("message-square")} Comments</div>
        <button class="topbar-iconbtn" id="comments-close" title="Close">${icon("x")}</button>
      </div>
      <div class="modal-body" id="comments-body"><div class="loading">Loading…</div></div>
    </div>`;
  document.body.appendChild(overlay);

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") close();
  };
  const close = () => {
    overlay.remove();
    window.removeEventListener("keydown", onKey);
  };
  overlay.addEventListener("click", (e) => {
    if (e.target === overlay) close();
  });
  document.getElementById("comments-close")!.addEventListener("click", close);
  window.addEventListener("keydown", onKey);

  const body = document.getElementById("comments-body")!;
  let comments: ProfilePostComment[];
  try {
    comments = await api.profilePostComments(profilePostId);
  } catch (e) {
    body.innerHTML = `<div class="empty">${esc(String(e))}</div>`;
    return;
  }
  if (!body.isConnected) return;
  body.innerHTML = comments.length
    ? comments.map(commentHtml).join("")
    : `<div class="empty">No comments archived for this profile post.</div>`;
  wireBBCode(body, gotoMember);
  body.querySelectorAll<HTMLElement>(".comment-author--link[data-member]").forEach((el) => {
    el.addEventListener("click", (e) => {
      e.preventDefault();
      close();
      gotoMember(Number(el.dataset.member));
    });
  });
}
