import { api, resolveAssetUrl } from "../api";
import { showAlert } from "../components/modal";
import { avatarImg, esc, fmtDate, fmtNum, timeAgo } from "../format";
import { icon } from "../icons";
import { gotoThread, navigate } from "../main";
import type { Category, Forum, ThreadRow } from "../types";

interface State {
  forumId: number | null;
  query: string;
  onlyDownloaded: boolean;
  page: number;
}

const state: State = { forumId: null, query: "", onlyDownloaded: false, page: 1 };
const collapsed = new Set<number>();
const PER_PAGE = 50;

export async function render(container: HTMLElement, params?: Record<string, unknown>) {
  if (params?.query !== undefined) {
    state.query = String(params.query);
    state.page = 1;
  }
  if (params?.forumId !== undefined) {
    state.forumId = Number(params.forumId);
    state.page = 1;
  }

  container.innerHTML = `
  <div class="view view-forum three-col">
    <aside class="panel col-tree">
      <div class="panel-header">${icon("folder")} FORUM BROWSER</div>
      <div class="tree" id="forum-tree"><div class="loading">Loading…</div></div>
      <div class="tree-actions">
        <button class="btn btn-primary btn-block" id="btn-discover">${icon("globe")} Discover Forum Root</button>
        <button class="btn btn-block" id="btn-archive-all">${icon("download")} Archive Everything</button>
      </div>
    </aside>
    <section class="col-main">
      <div class="panel threadlist-head">
        <div class="threadlist-title" id="threadlist-title">All archived threads</div>
        <div class="threadlist-tools">
          <button class="btn btn-primary btn-sm" id="btn-archive-forum" style="display:none">${icon("download")} Archive This Forum</button>
        </div>
      </div>
      <div class="panel threadlist" id="threadlist"><div class="loading">Loading…</div></div>
      <div class="pager" id="pager"></div>
    </section>
    <aside class="col-side">
      <div class="panel sel-panel">
        <div class="panel-header">${icon("info")} SELECTION
          <span class="sel-status" id="forum-sel-status"></span>
        </div>
        <div class="side-body" id="side-info">Pick a forum from the tree, or browse all archived threads.</div>
      </div>
      <div class="panel">
        <div class="panel-header">${icon("external-link")} ARCHIVE BY URL</div>
        <div class="side-body">
          <p class="hint">Paste a public thread URL to archive it directly.</p>
          <input type="text" id="thread-url" class="input" placeholder="https://forums.rpgmakerweb.com/threads/…"/>
          <button class="btn btn-primary btn-block" id="btn-add-thread">${icon("download")} Archive Thread</button>
        </div>
      </div>
    </aside>
  </div>`;

  document.getElementById("btn-discover")!.addEventListener("click", async () => {
    await api.discoverRoot();
    navigate("downloads");
  });
  document.getElementById("btn-archive-all")!.addEventListener("click", async () => {
    const n = await api.archiveAll();
    if (n === 0) {
      void showAlert("No forums known yet — run “Discover Forum Root” first.", {
        title: "Nothing to archive yet",
      });
    } else {
      navigate("downloads");
    }
  });
  document.getElementById("btn-add-thread")!.addEventListener("click", async () => {
    const input = document.getElementById("thread-url") as HTMLInputElement;
    if (!input.value.trim()) return;
    try {
      await api.archiveThread(input.value.trim());
      input.value = "";
      navigate("downloads");
    } catch (e) {
      void showAlert(String(e), { title: "Couldn't add thread", icon: "triangle-alert" });
    }
  });

  await Promise.all([renderTree(), renderThreads()]);
}

async function renderTree() {
  const treeEl = document.getElementById("forum-tree");
  if (!treeEl) return;
  const [categories, forums] = await Promise.all([api.listCategories(), api.listForums()]);

  if (!forums.length && !categories.length) {
    treeEl.innerHTML = `<div class="empty">Nothing discovered yet.<br/>Use <b>Discover Forum Root</b> below to fetch the forum structure.</div>`;
    return;
  }

  const catChildren = new Map<number | null, Category[]>();
  for (const c of categories) {
    const key = c.parent_category_id;
    if (!catChildren.has(key)) catChildren.set(key, []);
    catChildren.get(key)!.push(c);
  }
  const forumsByCat = new Map<number | null, Forum[]>();
  const subForums = new Map<number, Forum[]>();
  for (const f of forums) {
    if (f.parent_forum_id) {
      if (!subForums.has(f.parent_forum_id)) subForums.set(f.parent_forum_id, []);
      subForums.get(f.parent_forum_id)!.push(f);
    } else {
      if (!forumsByCat.has(f.category_id)) forumsByCat.set(f.category_id, []);
      forumsByCat.get(f.category_id)!.push(f);
    }
  }

  const renderForumNode = (f: Forum, depth: number, isSub = false): string => {
    const kids = subForums.get(f.id) ?? [];
    const downloaded = f.threads_downloaded > 0;
    const cls = [
      "tree-node",
      state.forumId === f.id ? "is-active" : "",
      isSub ? "tree-node--sub" : "",
      kids.length ? "tree-node--parent" : "",
    ]
      .filter(Boolean)
      .join(" ");
    return `
      <div class="${cls}" data-forum="${f.id}" style="--depth:${depth}">
        ${icon(isSub ? "corner-down-right" : "folder", "tree-node-icon")}
        <span class="tree-label" title="${esc(f.title)}">${esc(f.title)}</span>
        <span class="tree-count ${downloaded ? "has-data" : ""}">${downloaded ? fmtNum(f.threads_downloaded) : ""}</span>
      </div>
      ${kids.map((k) => renderForumNode(k, depth + 1, true)).join("")}`;
  };

  const renderCategoryNode = (cat: Category, depth: number): string => {
    const isCollapsed = collapsed.has(cat.id);
    const childForums = forumsByCat.get(cat.id) ?? [];
    const childCats = catChildren.get(cat.id) ?? [];
    const body = isCollapsed
      ? ""
      : childCats.map((c) => renderCategoryNode(c, depth + 1)).join("") +
        childForums.map((f) => renderForumNode(f, depth + 1)).join("");
    return `
      <div class="tree-cat-row" data-cat="${cat.id}" style="--depth:${depth}">
        <span class="tree-caret ${isCollapsed ? "is-collapsed" : ""}">${icon("chevron-down")}</span>
        <span class="tree-cat-label" title="${esc(cat.title)}">${esc(cat.title)}</span>
      </div>
      ${body}`;
  };

  let html = `<div class="tree-node tree-all ${state.forumId === null ? "is-active" : ""}" data-forum="">
      ${icon("database")}<span class="tree-label">All archived threads</span></div>`;
  for (const cat of catChildren.get(null) ?? []) {
    html += renderCategoryNode(cat, 0);
  }
  const orphans = forumsByCat.get(null) ?? [];
  if (orphans.length) {
    html += `<div class="tree-cat-row" data-cat="orphan" style="--depth:0">
        <span class="tree-caret"></span><span class="tree-cat-label">Other forums</span></div>`;
    html += orphans.map((f) => renderForumNode(f, 1)).join("");
  }

  treeEl.innerHTML = html;
  treeEl.querySelectorAll<HTMLElement>(".tree-cat-row").forEach((row) => {
    const raw = row.dataset.cat;
    if (raw === "orphan") return;
    row.addEventListener("click", () => {
      const id = Number(raw);
      if (collapsed.has(id)) collapsed.delete(id);
      else collapsed.add(id);
      void renderTree();
    });
  });
  treeEl.querySelectorAll<HTMLElement>(".tree-node[data-forum]").forEach((node) => {
    node.addEventListener("click", () => {
      state.forumId = node.dataset.forum ? Number(node.dataset.forum) : null;
      state.page = 1;
      treeEl.querySelectorAll(".tree-node").forEach((n) => n.classList.remove("is-active"));
      node.classList.add("is-active");
      void renderThreads();
    });
  });
}

async function renderThreads() {
  const listEl = document.getElementById("threadlist");
  const titleEl = document.getElementById("threadlist-title");
  const pagerEl = document.getElementById("pager");
  const archiveBtn = document.getElementById("btn-archive-forum") as HTMLButtonElement | null;
  const sideEl = document.getElementById("side-info");
  if (!listEl || !titleEl || !pagerEl) return;

  listEl.innerHTML = `<div class="loading">Loading…</div>`;
  const { items, total } = await api.listThreads({
    forumId: state.forumId,
    query: state.query || null,
    onlyDownloaded: state.onlyDownloaded,
    page: state.page,
    perPage: PER_PAGE,
  });

  let title = state.forumId === null ? "All archived threads" : `Forum #${state.forumId}`;
  if (state.forumId !== null) {
    const forums = await api.listForums();
    const f = forums.find((x) => x.id === state.forumId);
    if (f) {
      title = f.title;
      if (archiveBtn) {
        archiveBtn.style.display = "";
        archiveBtn.onclick = async () => {
          await api.archiveForum(f.id);
          navigate("downloads");
        };
      }
      if (sideEl) {
        const pct =
          f.thread_count > 0
            ? Math.min(100, Math.round((100 * f.threads_downloaded) / f.thread_count))
            : 0;
        sideEl.innerHTML = `
          <div class="sel-title">${esc(f.title)}</div>
          <div class="sel-meter-label"><span>Threads archived</span><b>${fmtNum(f.threads_downloaded)} / ${fmtNum(f.thread_count)}</b></div>
          <div class="meter"><div class="meter-fill" style="width:${pct}%"></div></div>
          <div class="sel-rows">
            <div class="kv"><span>Messages on site</span><b>${fmtNum(f.message_count)}</b></div>
            <div class="kv"><span>Last crawled</span><b>${f.last_crawled_at ? timeAgo(f.last_crawled_at) : "never"}</b></div>
          </div>
          ${f.description ? `<p class="hint">${esc(f.description)}</p>` : ""}
        `;
      }
      setForumStatus(forumStatus(f));
    }
  } else {
    if (archiveBtn) archiveBtn.style.display = "none";
    if (sideEl) {
      sideEl.textContent = "Pick a forum from the tree, or browse all archived threads.";
    }
    setForumStatus(null);
  }
  titleEl.textContent = state.query ? `${title} — search “${state.query}”` : title;

  if (!items.length) {
    listEl.innerHTML = `<div class="empty">No archived threads here yet.${
      state.forumId !== null ? " Use “Archive This Forum” to fetch its thread list and posts." : ""
    }</div>`;
    pagerEl.innerHTML = "";
    return;
  }

  listEl.innerHTML = items.map(threadRowHtml).join("");
  listEl.querySelectorAll<HTMLElement>(".thread-row").forEach((row) => {
    row.addEventListener("click", () => gotoThread(Number(row.dataset.id)));
  });

  const pageCount = Math.max(1, Math.ceil(total / PER_PAGE));
  pagerEl.innerHTML = pagerHtml(state.page, pageCount, total);
  wirePager(pagerEl, (page) => {
    state.page = page;
    return renderThreads();
  });
}

export function threadPrefixHtml(prefix: string | null): string {
  return prefix ? `<span class="thread-prefix">${esc(prefix)}</span> ` : "";
}

export function threadTagsHtml(tags: string[]): string {
  if (!tags.length) return "";
  return `<div class="thread-tags">${tags
    .map((t) => `<span class="thread-tag">${esc(t)}</span>`)
    .join("")}</div>`;
}

export function threadAvatarHtml(t: ThreadRow): string {
  return avatarImg(resolveAssetUrl(t.author_avatar_url), t.author_name ?? "?", "thread-avatar");
}

export function threadFlagsInner(t: ThreadRow): string {
  return `${t.is_sticky ? icon("pin", "flag-sticky") : ""}${t.is_locked ? icon("lock", "flag-locked") : ""}`;
}

function threadRowHtml(t: ThreadRow): string {
  const downloaded = t.posts_downloaded > 0;
  const complete = t.last_crawled_at !== null;
  return `
  <div class="thread-row" data-id="${t.id}">
    <div class="thread-avatar-cell">${threadAvatarHtml(t)}</div>
    <div class="thread-main">
      <div class="thread-title">${threadPrefixHtml(t.prefix)}${esc(t.title)}</div>
      <div class="thread-meta">${esc(t.author_name ?? "?")} · ${fmtDate(t.created_at)}</div>
    </div>
    <div class="thread-flags">${threadFlagsInner(t)}</div>
    <div class="thread-nums">
      <span title="Replies on site">${fmtNum(t.reply_count)} replies</span>
      <span title="Posts archived locally">${fmtNum(t.posts_downloaded)} saved</span>
    </div>
    <div class="thread-last">
      <span>${timeAgo(t.last_post_at)}</span>
      <span class="thread-meta">${esc(t.last_post_author ?? "")}</span>
    </div>
    <div class="thread-status">
      ${
        complete
          ? `<span class="chip chip-ok">${icon("check")} archived</span>`
          : downloaded
            ? `<span class="chip chip-warn">partial</span>`
            : `<span class="chip">not saved</span>`
      }
    </div>
  </div>`;
}

function forumStatus(f: Forum): { label: string; cls: string } {
  if (f.threads_downloaded <= 0) return { label: "Not started", cls: "" };
  if (f.thread_count > 0 && f.threads_downloaded >= f.thread_count) {
    return { label: "Complete", cls: "chip-ok" };
  }
  return { label: "In progress", cls: "chip-warn" };
}

function setForumStatus(st: { label: string; cls: string } | null) {
  const el = document.getElementById("forum-sel-status");
  if (!el) return;
  el.innerHTML = st ? `<span class="chip ${st.cls}">${esc(st.label)}</span>` : "";
}

/**
 * The cells shown between Prev and Next: exactly five when there are more than
 * five pages, or every page otherwise. Always the first and last page, three
 * cells around the current one, and a "gap" (rendered as "…", clickable to open
 * a page input) wherever two or more pages are hidden. The fixed five cells keep
 * the pager a constant width regardless of the page count:
 *   1 2 3 … N   ·   1 … p … N   ·   1 … N-2 N-1 N
 */
type PagerCell = number | "gap";

function pageWindow(page: number, pageCount: number): PagerCell[] {
  if (pageCount <= 5) {
    return Array.from({ length: pageCount }, (_, i) => i + 1);
  }
  let middle: PagerCell[];
  if (page <= 3) middle = [2, 3, "gap"];
  else if (page >= pageCount - 2) middle = ["gap", pageCount - 2, pageCount - 1];
  else middle = ["gap", page, "gap"];
  return [1, ...middle, pageCount];
}

export function pagerHtml(page: number, pageCount: number, total: number): string {
  if (pageCount <= 1) return `<span class="pager-info">${fmtNum(total)} items</span>`;
  const nav = (p: number, label: string, disabled: boolean) =>
    `<button class="btn btn-sm pager-nav" data-page="${p}" ${disabled ? "disabled" : ""}>${label}</button>`;
  // One shared width (sized to the widest page number) so the mid cells line up
  // uniformly — single digits and "…" sit in the same box.
  const w = `style="width:${Math.max(36, 24 + String(pageCount).length * 9)}px"`;
  const cells = pageWindow(page, pageCount)
    .map((c) =>
      c === "gap"
        ? `<button class="btn btn-sm pager-dots" ${w} data-pagemax="${pageCount}" title="Go to a specific page…" aria-label="Go to a specific page">…</button>`
        : c === page
          ? `<button class="btn btn-sm btn-primary pager-current" ${w} disabled aria-current="page">${c}</button>`
          : `<button class="btn btn-sm" ${w} data-page="${c}">${c}</button>`
    )
    .join("");
  return `
    ${nav(page - 1, "‹ Prev", page <= 1)}
    ${cells}
    ${nav(page + 1, "Next ›", page >= pageCount)}
    <span class="pager-info">${fmtNum(total)} items</span>`;
}

export function wirePager(scope: ParentNode, onPage: (page: number) => void | Promise<void>) {
  scope.querySelectorAll<HTMLButtonElement>("button[data-page]").forEach((b) => {
    b.addEventListener("click", () => goToPage(Number(b.dataset.page), b.closest(".pager"), onPage));
  });
  scope.querySelectorAll<HTMLButtonElement>(".pager-dots[data-pagemax]").forEach((b) => {
    const pager = b.closest<HTMLElement>(".pager");
    b.addEventListener("click", () =>
      openPageInput(b, (page) => goToPage(page, pager, onPage))
    );
  });
}

/**
 * Runs `onPage` while keeping `pager` in the same on-screen position: it records
 * the pager's offset within its scroll area beforehand, then (once the async
 * re-render resolves) nudges the scroll so the pager lands back at that offset —
 * so paging doesn't make the pager jump as the list height changes.
 */
function goToPage(
  page: number,
  pager: Element | null,
  onPage: (page: number) => void | Promise<void>
) {
  const el = pager as HTMLElement | null;
  const container = el ? scrollParent(el) : null;
  const anchor =
    el && container ? el.getBoundingClientRect().top - container.getBoundingClientRect().top : 0;
  const pagerId = el?.id ?? "";
  void Promise.resolve(onPage(page)).then(() => {
    if (!container) return;
    // The pager div persists in some views and is recreated in others; re-find
    // it by id, falling back to the original element if it's still connected.
    const next =
      (pagerId && document.getElementById(pagerId)) || (el?.isConnected ? el : null);
    if (!next) return;
    const now = next.getBoundingClientRect().top - container.getBoundingClientRect().top;
    container.scrollTop += now - anchor;
  });
}

function scrollParent(el: HTMLElement): HTMLElement | null {
  let node = el.parentElement;
  while (node) {
    const oy = getComputedStyle(node).overflowY;
    if ((oy === "auto" || oy === "scroll") && node.scrollHeight > node.clientHeight) return node;
    node = node.parentElement;
  }
  return null;
}

function openPageInput(cell: HTMLButtonElement, onPage: (page: number) => void) {
  const max = Number(cell.dataset.pagemax) || 1;
  const input = document.createElement("input");
  input.type = "text";
  input.inputMode = "numeric";
  input.className = "pager-jump";
  input.style.width = cell.style.width;
  input.title = `Enter a page (1–${max})`;
  input.setAttribute("aria-label", input.title);
  cell.replaceWith(input);
  input.focus();

  let done = false;
  const restore = () => {
    if (done) return;
    done = true;
    if (input.isConnected) input.replaceWith(cell);
  };
  const commit = () => {
    if (done) return;
    const v = parseInt(input.value.trim(), 10);
    if (Number.isFinite(v) && v >= 1 && v <= max) {
      done = true;
      onPage(v);
    } else {
      restore();
    }
  };
  input.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      commit();
    } else if (e.key === "Escape") {
      e.preventDefault();
      restore();
    }
  });
  input.addEventListener("blur", restore);
}
