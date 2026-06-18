// Viewer location, history, and scroll position survive sidebar navigation.

import { openUrl } from "@tauri-apps/plugin-opener";
import { api, resolveAssetUrl } from "../api";
import { loadSmilies, renderAttachments, renderBBCode, renderReactions, wireBBCode } from "../bbcode";
import { avatarImg, esc, fmtDate, fmtDateTime, fmtNum } from "../format";
import { icon } from "../icons";
import { gotoMember } from "../main";
import type { Category, Forum, Member, Post, ThreadRow } from "../types";
import {
  pagerHtml,
  threadAvatarHtml,
  threadFlagsInner,
  threadPrefixHtml,
  threadTagsHtml,
  wirePager,
} from "./forum";

type Mode =
  | { mode: "index" }
  | { mode: "category"; categoryId: number }
  | { mode: "forum"; forumId: number }
  | { mode: "thread"; threadId: number; page?: number };

let current: Mode = { mode: "index" };
let history: Mode[] = [];
let rootEl: HTMLElement;
let savedScroll = 0;

export function onLeave(container: HTMLElement) {
  savedScroll = container.scrollTop;
}

export async function render(container: HTMLElement, params?: Record<string, unknown>) {
  rootEl = container;

  // Params mean an external jump (e.g. "open in viewer"); no params means the
  // user re-selected Local Viewer in the sidebar — restore where they were.
  let restore = true;
  if (params?.mode === "thread" && params.threadId) {
    current = { mode: "thread", threadId: Number(params.threadId) };
    history = [];
    restore = false;
  } else if (params?.mode === "forum" && params.forumId) {
    current = { mode: "forum", forumId: Number(params.forumId) };
    history = [];
    restore = false;
  } else if (params?.mode === "category" && params.categoryId) {
    current = { mode: "category", categoryId: Number(params.categoryId) };
    history = [];
    restore = false;
  }
  await draw(restore);
}

function goto(next: Mode) {
  history.push(current);
  current = next;
  void draw(false);
}

function goBack() {
  const prev = history.pop();
  current = prev ?? { mode: "index" };
  void draw(false);
}

async function draw(keepScroll = false) {
  rootEl.innerHTML = `<div class="view view-viewer"><div class="loading">Loading…</div></div>`;
  try {
    switch (current.mode) {
      case "index":
        await drawIndex();
        break;
      case "category":
        await drawCategory(current.categoryId);
        break;
      case "forum":
        await drawForum(current.forumId);
        break;
      case "thread":
        await drawThread(current.threadId, current.page ?? 1);
        break;
    }
  } catch (e) {
    rootEl.innerHTML = `<div class="view view-viewer"><div class="panel"><div class="empty">${esc(String(e))}</div></div></div>`;
  }
  rootEl.scrollTop = keepScroll ? savedScroll : 0;
}

function chrome(breadcrumb: string, body: string): string {
  return `
  <div class="view view-viewer">
    <div class="viewer-bar panel">
      <button class="btn btn-sm" id="v-back" ${history.length ? "" : "disabled"}>${icon("arrow-left")} Back</button>
      <div class="viewer-crumbs">${breadcrumb}</div>
    </div>
    ${body}
  </div>`;
}

function bindChrome() {
  document.getElementById("v-back")?.addEventListener("click", goBack);
  rootEl.querySelectorAll<HTMLElement>("[data-goto-category]").forEach((n) => {
    n.addEventListener("click", () =>
      goto({ mode: "category", categoryId: Number(n.dataset.gotoCategory) })
    );
  });
  rootEl.querySelectorAll<HTMLElement>("[data-goto-forum]").forEach((n) => {
    n.addEventListener("click", () => goto({ mode: "forum", forumId: Number(n.dataset.gotoForum) }));
  });
  rootEl.querySelectorAll<HTMLElement>("[data-goto-thread]").forEach((n) => {
    n.addEventListener("click", () => goto({ mode: "thread", threadId: Number(n.dataset.gotoThread) }));
  });
  rootEl.querySelectorAll<HTMLElement>("[data-goto-index]").forEach((n) => {
    n.addEventListener("click", () => goto({ mode: "index" }));
  });
  rootEl.querySelectorAll<HTMLElement>("[data-goto-member]").forEach((n) => {
    n.addEventListener("click", () => gotoMember(Number(n.dataset.gotoMember)));
  });
  wireBBCode(rootEl, gotoMember);
}

async function drawIndex() {
  const [categories, forums] = await Promise.all([api.listCategories(), api.listForums()]);
  if (!forums.length && !categories.length) {
    rootEl.innerHTML = chrome(
      `<span class="crumb">Archive</span>`,
      `<div class="panel"><div class="empty">The archive is empty. Go to <b>Forum Manager</b> and run “Discover Forum Root”, then archive some forums or threads.</div></div>`
    );
    bindChrome();
    return;
  }

  const topCats = categories.filter((c) => c.parent_category_id === null);
  const subCats = new Map<number, Category[]>();
  for (const c of categories) {
    if (c.parent_category_id !== null) {
      if (!subCats.has(c.parent_category_id)) subCats.set(c.parent_category_id, []);
      subCats.get(c.parent_category_id)!.push(c);
    }
  }
  const forumsByCat = new Map<number | null, Forum[]>();
  for (const f of forums) {
    if (f.parent_forum_id) continue;
    if (!forumsByCat.has(f.category_id)) forumsByCat.set(f.category_id, []);
    forumsByCat.get(f.category_id)!.push(f);
  }

  const blocks = topCats
    .map((cat) => {
      const childForums = forumsByCat.get(cat.id) ?? [];
      const childCats = subCats.get(cat.id) ?? [];
      const rows =
        childCats.map(categoryNodeHtml).join("") + childForums.map(forumNodeHtml).join("");
      return `
      <section class="panel vblock">
        <div class="vblock-header vblock-header--link" data-goto-category="${cat.id}">${esc(cat.title)}</div>
        ${rows || `<div class="empty">No forums archived in this category yet.</div>`}
      </section>`;
    })
    .join("");

  const orphans = forumsByCat.get(null) ?? [];
  const orphanBlock = orphans.length
    ? `<section class="panel vblock"><div class="vblock-header">Other forums</div>${orphans.map(forumNodeHtml).join("")}</section>`
    : "";

  rootEl.innerHTML = chrome(`<span class="crumb">Archive index</span>`, blocks + orphanBlock);
  bindChrome();
}

function categoryNodeHtml(cat: Category): string {
  return `
    <div class="vnode vnode--category" data-goto-category="${cat.id}">
      <span class="vnode-icon">${icon("layers")}</span>
      <div class="vnode-main">
        <div class="vnode-title">${esc(cat.title)}</div>
        ${cat.description ? `<div class="vnode-desc">${esc(cat.description)}</div>` : ""}
      </div>
      <div class="vnode-stats"><span>${fmtNum(cat.forum_count)} <i>forums</i></span></div>
    </div>`;
}

function forumNodeHtml(f: Forum): string {
  return `
    <div class="vnode" data-goto-forum="${f.id}">
      <span class="vnode-icon">${icon("folder")}</span>
      <div class="vnode-main">
        <div class="vnode-title">${esc(f.title)}</div>
        ${f.description ? `<div class="vnode-desc">${esc(f.description)}</div>` : ""}
      </div>
      <div class="vnode-stats">
        <span>${fmtNum(f.threads_downloaded)} <i>archived</i></span>
        <span>${fmtNum(f.thread_count)} <i>on site</i></span>
      </div>
    </div>`;
}

async function drawCategory(categoryId: number) {
  const [categories, forums] = await Promise.all([api.listCategories(), api.listForums()]);
  const cat = categories.find((c) => c.id === categoryId);
  const subCats = categories.filter((c) => c.parent_category_id === categoryId);
  const catForums = forums.filter((f) => f.category_id === categoryId && !f.parent_forum_id);

  const subBlock = subCats.length
    ? `<section class="panel vblock"><div class="vblock-header">Subcategories</div>${subCats.map(categoryNodeHtml).join("")}</section>`
    : "";
  const forumBlock = `<section class="panel vblock">
       <div class="vblock-header">Forums</div>
       ${catForums.length ? catForums.map(forumNodeHtml).join("") : `<div class="empty">No forums archived here yet.</div>`}
     </section>`;

  rootEl.innerHTML = chrome(
    `<span class="crumb crumb-link" data-goto-index>Archive index</span> › <span class="crumb">${esc(cat?.title ?? `Category ${categoryId}`)}</span>`,
    subBlock + forumBlock
  );
  bindChrome();
}

const forumPageState = new Map<number, number>();

async function drawForum(forumId: number) {
  const page = forumPageState.get(forumId) ?? 1;
  const PER = 40;
  const [forums, threads] = await Promise.all([
    api.listForums(),
    api.listThreads({ forumId, page, perPage: PER, onlyDownloaded: false }),
  ]);
  const forum = forums.find((f) => f.id === forumId);
  const subforums = forums.filter((f) => f.parent_forum_id === forumId);

  const sub = subforums.length
    ? `<section class="panel vblock"><div class="vblock-header">Subforums</div>
       ${subforums.map(forumNodeHtml).join("")}</section>`
    : "";

  const rows = threads.items.length
    ? threads.items.map(viewerThreadRow).join("")
    : `<div class="empty">No threads archived in this forum yet.</div>`;

  const pageCount = Math.max(1, Math.ceil(threads.total / PER));

  rootEl.innerHTML = chrome(
    `<span class="crumb crumb-link" data-goto-index>Archive index</span> ${
      forum && forum.category_id !== null
        ? `› <span class="crumb crumb-link" data-goto-category="${forum.category_id}">Category</span>`
        : ""
    } › <span class="crumb">${esc(forum?.title ?? `Forum ${forumId}`)}</span>`,
    `${sub}
     <section class="panel vblock">
       <div class="vblock-header">Threads</div>
       <div class="vthreads">${rows}</div>
     </section>
     <div class="pager" id="v-pager">${pagerHtml(page, pageCount, threads.total)}</div>`
  );
  bindChrome();
  wirePager(document, (page) => {
    forumPageState.set(forumId, page);
    return draw();
  });
}

function viewerThreadRow(t: ThreadRow): string {
  const saved = t.posts_downloaded > 0;
  return `
  <div class="vthread ${saved ? "" : "vthread-empty"}" ${saved ? `data-goto-thread="${t.id}"` : ""} title="${saved ? "" : "Not downloaded yet"}">
    <div class="vthread-avatar-cell">${threadAvatarHtml(t)}</div>
    <div class="vthread-main">
      <div class="vthread-title">${threadPrefixHtml(t.prefix)}${esc(t.title)}</div>
      <div class="vthread-meta">${esc(t.author_name ?? "?")} · ${fmtDate(t.created_at)}</div>
    </div>
    <div class="vthread-flags">${threadFlagsInner(t)}</div>
    <div class="vthread-nums">
      <span>${fmtNum(t.reply_count)} replies</span>
      <span>${fmtNum(t.view_count)} views</span>
    </div>
    <div class="vthread-saved">${saved ? `<span class="chip chip-ok">${fmtNum(t.posts_downloaded)} posts</span>` : `<span class="chip">—</span>`}</div>
  </div>`;
}

async function drawThread(threadId: number, page: number) {
  // Reload the smilie catalog so a just-archived thread's new smilies render
  // immediately (otherwise they only appear after an app restart).
  const [data] = await Promise.all([api.threadPosts(threadId, page), loadSmilies()]);
  const t = data.thread;

  const posts = data.posts.map(postHtml).join("");
  const pager = `<div class="pager" id="v-pager">${pagerHtml(data.page, data.page_count, t.posts_downloaded)}</div>`;

  rootEl.innerHTML = chrome(
    `<span class="crumb crumb-link" data-goto-index>Archive index</span> ›
     ${t.forum_id !== null ? `<span class="crumb crumb-link" data-goto-forum="${t.forum_id}">Forum</span> ›` : ""}
     <span class="crumb">${esc(t.title)}</span>`,
    `<section class="panel vthread-head">
       <div class="vthread-head-title">
         <h1>${threadPrefixHtml(t.prefix)}${esc(t.title)}</h1>
         <button class="btn btn-xs" id="v-open-online" title="Open original online">${icon("external-link")} original</button>
       </div>
       ${threadTagsHtml(t.tags)}
       <div class="vthread-head-meta">
         ${t.is_sticky ? `<span class="chip">sticky</span>` : ""}
         ${t.is_locked ? `<span class="chip chip-warn">locked</span>` : ""}
         <span>started by <b>${esc(t.author_name ?? "?")}</b> · ${fmtDate(t.created_at)}</span>
         <span>· ${fmtNum(t.posts_downloaded)} of ~${fmtNum(t.reply_count + 1)} posts archived</span>
       </div>
     </section>
     ${pager}
     <div class="vposts">${posts}</div>
     ${pager.replace('id="v-pager"', 'id="v-pager2"')}`
  );
  bindChrome();
  document.getElementById("v-open-online")?.addEventListener("click", () => {
    void openUrl(t.url).catch(() => {});
  });
  wirePager(document, (page) => {
    current = { mode: "thread", threadId, page };
    return draw();
  });

  // Archived member data enriches matching post sidebars.
  void enrichAuthors(data.posts);
}

function postHtml(p: Post): string {
  const avatar = resolveAssetUrl(p.author_avatar_url);
  // Only the avatar + username + usertitle rectangle links to the profile; the
  // stats below stay non-clickable.
  const headAttrs = p.author_id
    ? `vpost-user--link" data-goto-member="${p.author_id}`
    : "";
  return `
  <article class="vpost panel">
    <aside class="vpost-user">
      <div class="vpost-user-head ${headAttrs}">
        ${avatarImg(avatar, p.author_name ?? "?", "vpost-avatar")}
        <div class="vpost-username">${esc(p.author_name ?? "Unknown")}</div>
        ${p.author_title ? `<div class="vpost-usertitle">${esc(p.author_title)}</div>` : ""}
      </div>
      ${p.author_id ? `<div class="vpost-userstats" id="vpost-stats-${p.author_id}"></div>` : ""}
    </aside>
    <div class="vpost-main">
      <header class="vpost-head">
        <span title="${fmtDateTime(p.created_at)}">${fmtDateTime(p.created_at)}</span>
        <span class="vpost-num">#${p.position}</span>
      </header>
      <div class="bb-content">${renderBBCode(p.bbcode)}${renderAttachments(p.attachments)}</div>
      ${postFooter(p)}
    </div>
  </article>`;
}

function postFooter(p: Post): string {
  const reactions = renderReactions(p.reactions, "post", p.id);
  const edited = p.edited_at
    ? `<div class="vpost-edited">Last edited: ${fmtDateTime(p.edited_at)}</div>`
    : "";
  if (!reactions && !edited) return "";
  return `<footer class="vpost-footer">
    <div class="vpost-footer-left">${reactions}</div>
    <div class="vpost-footer-right">${edited}</div>
  </footer>`;
}

async function enrichAuthors(posts: Post[]) {
  const ids = [...new Set(posts.map((p) => p.author_id).filter((x): x is number => !!x))];
  const members = await Promise.all(
    ids.map((id) => api.getMember(id).catch(() => null))
  );
  for (const m of members) {
    if (!m) continue;
    document
      .querySelectorAll<HTMLElement>(`#vpost-stats-${m.id}`)
      .forEach((slot) => (slot.innerHTML = authorStatsHtml(m)));
  }
}

function authorStatsHtml(m: Member): string {
  if (!m.profile_archived) {
    return "";
  }
  return `
    <div class="vpost-stat"><span>Messages</span><b>${fmtNum(m.message_count)}</b></div>
    <div class="vpost-stat"><span>Reactions</span><b>${fmtNum(m.reaction_score)}</b></div>
    <div class="vpost-stat"><span>Joined</span><b>${fmtDate(m.joined_at)}</b></div>`;
}
