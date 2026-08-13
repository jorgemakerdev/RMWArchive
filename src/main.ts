import "./styles/base.css";
import "./styles/components.css";
import "./styles/views.css";
import "./styles/viewer.css";
import "./styles/welcome.css";

import { getVersion } from "@tauri-apps/api/app";
import { openUrl } from "@tauri-apps/plugin-opener";
import { api, onDataChanged, onEngine, onLog } from "./api";
import pigEmoteUrl from "./assets/pig_emote.png";
import { loadSmilies } from "./bbcode";
import { esc, fmtBytes, fmtNum } from "./format";
import { icon } from "./icons";
import { LINKS } from "./links";
import type { EngineState, Settings, Stats } from "./types";

import * as home from "./views/home";
import * as forum from "./views/forum";
import * as members from "./views/members";
import * as misc from "./views/misc";
import * as downloads from "./views/downloads";
import * as settingsView from "./views/settings";
import * as viewer from "./views/viewer";
import { showWelcome } from "./views/welcome";

export type ViewId =
  | "home"
  | "forum"
  | "members"
  | "misc"
  | "downloads"
  | "settings"
  | "viewer";

interface ViewModule {
  render(container: HTMLElement, params?: Record<string, unknown>): void | Promise<void>;
  onLeave?(container: HTMLElement): void;
}

const views: Record<ViewId, ViewModule> = {
  home,
  forum,
  members,
  misc,
  downloads,
  settings: settingsView,
  viewer,
};

const NAV: { id: ViewId; label: string; icon: string }[] = [
  { id: "home", label: "Home", icon: "house" },
  { id: "viewer", label: "Viewer", icon: "book-open" },
  { id: "members", label: "Members", icon: "users" },
  { id: "forum", label: "Forum Manager", icon: "messages-square" },
  { id: "misc", label: "Miscellaneous", icon: "shapes" },
  { id: "downloads", label: "Downloads", icon: "download" },
  { id: "settings", label: "Settings", icon: "bolt" },
];

export const appState: {
  engine: EngineState | null;
  stats: Stats | null;
  view: ViewId;
} = { engine: null, stats: null, view: "home" };

let contentEl: HTMLElement;
let appVersion = "0.2.0";

export function navigate(view: ViewId, params?: Record<string, unknown>) {
  views[appState.view]?.onLeave?.(contentEl);
  appState.view = view;
  document.querySelectorAll<HTMLElement>(".nav-item").forEach((b) => {
    b.classList.toggle("is-active", b.dataset.view === view);
  });
  updateSearchPlaceholder();
  contentEl.innerHTML = "";
  contentEl.scrollTop = 0;
  void views[view].render(contentEl, params);
}

function buildShell() {
  const app = document.getElementById("app")!;
  app.innerHTML = `
    <div class="shell">
      <header class="topbar">
        <div class="topbar-left">
          <div class="topbar-brand">${icon("archive")}<span>RMW <b>Archive</b></span></div>
          <span class="topbar-sep" aria-hidden="true"></span>
          <a class="topbar-credit" id="topbar-credit" title="dragonrefuge.net">
            <span>Made with</span>
            <img class="pig-emote" src="${pigEmoteUrl}" alt="love" width="16" height="16"/>
            <span>by <b>dragonrefuge.net</b></span>
          </a>
        </div>
        <div class="topbar-search">
          ${icon("search")}
          <input id="global-search" type="text" placeholder="Search archived threads…  (Enter)" />
          <button class="search-clear" id="search-clear" title="Clear search" hidden>${icon("x")}</button>
        </div>
        <div class="topbar-right">
          <button class="topbar-iconbtn" id="theme-btn" title="Toggle theme">${icon(isDark() ? "sun" : "moon")}</button>
          <div class="topbar-dl" id="topbar-dl">
            <button class="topbar-iconbtn dl-btn" id="dl-btn" title="Download queue">
              ${icon("download")}<span class="dl-count" id="dl-count" hidden></span>
            </button>
            <div class="dl-dropdown panel" id="dl-dropdown" hidden>
              <div class="dl-dropdown-head">
                <span>DOWNLOAD QUEUE</span>
                <button class="btn btn-xs" id="dl-dd-toggle">…</button>
              </div>
              <div class="dl-dropdown-body" id="dl-dropdown-body"></div>
              <div class="dl-dropdown-foot">
                <button class="btn btn-sm btn-primary btn-block" id="dl-dd-open">Open Downloads</button>
              </div>
            </div>
          </div>
          <button class="topbar-iconbtn" id="info-btn" title="About RMW Archive">${icon("info")}</button>
        </div>
      </header>
      <div class="shell-mid">
        <nav class="sidebar">
          <div class="sidebar-nav">
            ${NAV.map(
              (n) => `
              <button class="nav-item" data-view="${n.id}">
                ${icon(n.icon)}<span>${n.label}</span>
              </button>`
            ).join("")}
          </div>
          <div class="sidebar-health panel" id="sidebar-health">
            <div class="health-title">${icon("shield-check")} ARCHIVE HEALTH</div>
            <div class="health-rows" id="health-rows"></div>
            <div class="health-badge" id="health-badge">…</div>
          </div>
        </nav>
        <main class="content" id="content"></main>
      </div>
      <footer class="statusbar">
        <span class="status-chip" id="status-chip">${icon("globe")}CONNECTING</span>
        <span class="status-current" id="status-current"></span>
      </footer>
    </div>
  `;
  contentEl = document.getElementById("content")!;

  document.querySelectorAll<HTMLElement>(".nav-item").forEach((b) => {
    b.addEventListener("click", () => navigate(b.dataset.view as ViewId));
  });

  const search = document.getElementById("global-search") as HTMLInputElement;
  const clearBtn = document.getElementById("search-clear")!;
  const syncClear = () => clearBtn.toggleAttribute("hidden", search.value.length === 0);

  const runSearch = (q: string) => {
    // Forum and Members are the searchable sections; from anywhere else a query
    // lands on Forum, a bare Enter on Members stays on Members.
    if (appState.view === "members") navigate("members", { query: q });
    else navigate("forum", { query: q });
  };

  search.addEventListener("input", syncClear);
  search.addEventListener("keydown", (e) => {
    if (e.key !== "Enter") return;
    runSearch(search.value.trim());
  });
  clearBtn.addEventListener("click", () => {
    search.value = "";
    syncClear();
    if (appState.view === "members") navigate("members", { query: "" });
    else navigate("forum", { query: "" });
    search.focus();
  });

  document.getElementById("info-btn")!.addEventListener("click", showInfoModal);
  document.getElementById("theme-btn")!.addEventListener("click", toggleTheme);
  document
    .getElementById("topbar-credit")
    ?.addEventListener("click", () => void openUrl(LINKS.website).catch(() => {}));

  buildDlDropdown();
}

type Theme = "light" | "dark";
const THEME_KEY = "rmw-theme";

function storedTheme(): Theme | null {
  const v = localStorage.getItem(THEME_KEY);
  return v === "dark" || v === "light" ? v : null;
}

function preferredTheme(): Theme {
  const saved = storedTheme();
  if (saved) return saved;
  return window.matchMedia?.("(prefers-color-scheme: dark)").matches ? "dark" : "light";
}

function isDark(): boolean {
  return document.documentElement.getAttribute("data-theme") === "dark";
}

function applyTheme(theme: Theme) {
  document.documentElement.setAttribute("data-theme", theme);
  const btn = document.getElementById("theme-btn");
  if (btn) {
    btn.innerHTML = icon(theme === "dark" ? "sun" : "moon");
    btn.title = theme === "dark" ? "Switch to light theme" : "Switch to dark theme";
    btn.setAttribute("aria-label", btn.title);
  }
}

function toggleTheme() {
  const next: Theme = isDark() ? "light" : "dark";
  localStorage.setItem(THEME_KEY, next);
  applyTheme(next);
}

function updateSearchPlaceholder() {
  const search = document.getElementById("global-search") as HTMLInputElement | null;
  if (!search) return;
  search.placeholder =
    appState.view === "members"
      ? "Search archived members…  (Enter)"
      : "Search archived threads…  (Enter)";
}

function showInfoModal() {
  if (document.getElementById("info-modal")) return;
  const overlay = document.createElement("div");
  overlay.id = "info-modal";
  overlay.className = "modal-overlay";
  overlay.innerHTML = `
    <div class="modal-card panel" role="dialog" aria-modal="true">
      <div class="modal-head">
        <div class="modal-title">${icon("archive")} RMW <b>Archive</b> <span class="modal-ver">v${esc(appVersion)}</span></div>
        <button class="topbar-iconbtn" id="info-close" title="Close">${icon("x")}</button>
      </div>
      <div class="modal-body">
        <p>A desktop tool for archiving and browsing public content from the
        <b>RPG Maker Web</b> forums before they go offline: forums, threads,
        posts, members and attachments, all stored locally for offline reading.</p>
        <p class="hint">RMW Archive is an unofficial, fan-made project with no
        affiliation to RPG Maker Web. It is intended for personal archiving and
        is provided as-is, without warranty.</p>
        <div class="modal-socials">
          <a class="modal-social" data-href="${esc(LINKS.website)}" title="Website">${icon("globe")}<span>Website</span></a>
          <a class="modal-social" data-href="${esc(LINKS.discord)}" title="Discord">${icon("discord")}<span>Discord</span></a>
          <a class="modal-social" data-href="${esc(LINKS.kofi)}" title="Ko-Fi">${icon("kofi")}<span>Ko-Fi</span></a>
          <a class="modal-social" data-href="${esc(LINKS.itch)}" title="itch.io">${icon("itchio")}<span>itch.io</span></a>
        </div>
      </div>
    </div>`;
  document.body.appendChild(overlay);

  const close = () => overlay.remove();
  overlay.addEventListener("click", (e) => {
    if (e.target === overlay) close();
  });
  document.getElementById("info-close")!.addEventListener("click", close);
  overlay.querySelectorAll<HTMLElement>(".modal-social[data-href]").forEach((a) => {
    a.addEventListener("click", () => void openUrl(a.dataset.href ?? "").catch(() => {}));
  });
  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      close();
      window.removeEventListener("keydown", onKey);
    }
  };
  window.addEventListener("keydown", onKey);
}

let dlOpen = false;

function buildDlDropdown() {
  const wrap = document.getElementById("topbar-dl")!;
  const btn = document.getElementById("dl-btn")!;
  const dropdown = document.getElementById("dl-dropdown")!;

  btn.addEventListener("click", (e) => {
    e.stopPropagation();
    dlOpen = !dlOpen;
    dropdown.toggleAttribute("hidden", !dlOpen);
    if (dlOpen) void renderDlDropdown();
  });
  document.addEventListener("click", (e) => {
    if (dlOpen && !wrap.contains(e.target as Node)) {
      dlOpen = false;
      dropdown.setAttribute("hidden", "");
    }
  });
  document.getElementById("dl-dd-open")!.addEventListener("click", () => {
    dlOpen = false;
    dropdown.setAttribute("hidden", "");
    navigate("downloads");
  });
  document.getElementById("dl-dd-toggle")!.addEventListener("click", async () => {
    const running = appState.engine?.running ?? false;
    await api.engineSetRunning(!running);
  });
}

export type EnginePhase = "downloading" | "idle" | "pausing" | "paused";

/** Coarse engine phase for the UI. "pausing" is transitional: a pause was
 *  requested but a job is still finishing, so the crawler isn't idle yet. */
export function enginePhase(e: EngineState | null): EnginePhase {
  if (!e) return "paused";
  if (e.running) return e.current ? "downloading" : "idle";
  return e.current ? "pausing" : "paused";
}

function renderDlButton() {
  const btn = document.getElementById("dl-btn");
  const count = document.getElementById("dl-count");
  if (!btn || !count) return;
  const phase = enginePhase(appState.engine);
  btn.classList.toggle("is-downloading", phase === "downloading");
  btn.classList.toggle("is-pausing", phase === "pausing");

  const e = appState.engine;
  const queued = e ? e.counts.pending + e.counts.in_progress : 0;
  count.toggleAttribute("hidden", queued === 0);
  count.textContent = queued > 999 ? "999+" : String(queued);
}

async function renderDlDropdown() {
  const body = document.getElementById("dl-dropdown-body");
  const toggle = document.getElementById("dl-dd-toggle");
  if (!body || !dlOpen) return;
  const e = appState.engine;
  if (toggle) {
    const phase = enginePhase(e);
    toggle.innerHTML =
      phase === "pausing"
        ? `${icon("pause")} Pausing…`
        : e?.running
          ? `${icon("pause")} Pause`
          : `${icon("play")} Resume`;
    toggle.toggleAttribute("disabled", phase === "pausing");
  }

  let items: import("./types").QueueItem[] = [];
  try {
    items = await api.queueList(undefined, 8);
  } catch {}
  if (!dlOpen || !body.isConnected) return;

  const counts = e?.counts;
  const summary = counts
    ? `<div class="dl-dd-counts">
         <span>${fmtNum(counts.pending)} pending</span>
         <span>${fmtNum(counts.done)} done</span>
         <span class="${counts.failed ? "dl-dd-failed" : ""}">${fmtNum(counts.failed)} failed</span>
       </div>`
    : "";

  if (!items.length) {
    body.innerHTML = `${summary}<div class="dl-dd-empty">Queue is empty${e?.running ? "" : " · crawler paused"}.</div>`;
    return;
  }

  body.innerHTML =
    summary +
    items
      .map(
        (q) => `
      <div class="dl-dd-row ${q.status === "in_progress" ? "is-running" : ""}">
        ${q.status === "in_progress" ? `<span class="spinner"></span>` : `<span class="dl-dd-dot"></span>`}
        <span class="dl-dd-label" title="${esc(q.url)}">${esc(q.label ?? q.url)}</span>
      </div>`
      )
      .join("");
}

// The status bar reports only whether the RPG Maker Web site is reachable.
// `null` while the first probe is in flight.
let online: boolean | null = null;

function renderStatus() {
  const chip = document.getElementById("status-chip");
  const current = document.getElementById("status-current");
  if (!chip || !current) return;
  if (online === null) {
    chip.innerHTML = `${icon("globe")}CHECKING…`;
    chip.className = "status-chip";
  } else if (online) {
    chip.innerHTML = `${icon("globe-check")}ONLINE`;
    chip.className = "status-chip status-ok";
  } else {
    chip.innerHTML = `${icon("globe-x")}OFFLINE`;
    chip.className = "status-chip status-offline";
  }
  current.textContent = "RPG Maker Web";
}

async function checkOnline() {
  try {
    online = await api.siteOnline();
  } catch {
    online = false;
  }
  renderStatus();
}

function renderHealth() {
  const badge = document.getElementById("health-badge");
  const rows = document.getElementById("health-rows");
  if (!badge || !rows) return;
  const e = appState.engine;
  const s = appState.stats;
  if (!e || !s) return;

  if (e.counts.failed > 0) {
    badge.textContent = "ATTENTION";
    badge.className = "health-badge health-warn";
  } else {
    badge.textContent = "HEALTHY";
    badge.className = "health-badge health-ok";
  }
  rows.innerHTML = `
    <div><span>Queued</span><b>${fmtNum(e.counts.pending)}</b></div>
    <div><span>Failed</span><b>${fmtNum(e.counts.failed)}</b></div>
    <div><span>Posts</span><b>${fmtNum(s.posts)}</b></div>
    <div><span>Storage</span><b>${fmtBytes(s.archive_bytes)}</b></div>
  `;
}

async function refreshStats() {
  try {
    appState.stats = await api.getStats();
    renderStatus();
    renderHealth();
    window.dispatchEvent(new CustomEvent("rmw-stats", { detail: appState.stats }));
  } catch {}
}

function welcomeForced(): boolean {
  return (
    import.meta.env.DEV &&
    window.location.hash.replace(/^#/, "").toLowerCase() === "welcome"
  );
}

async function init() {
  applyTheme(preferredTheme());
  buildShell();

  void loadSmilies();
  void getVersion().then((v) => (appVersion = v)).catch(() => {});

  let settings: Settings | null = null;
  try {
    settings = await api.getSettings();
  } catch {}

  if (import.meta.env.DEV) {
    (window as unknown as { rmwWelcome?: () => void }).rmwWelcome = () => showWelcome();
  }

  await refreshStats();
  try {
    appState.engine = await api.engineStatus();
  } catch {}
  renderStatus();
  renderHealth();
  renderDlButton();

  void checkOnline();
  window.setInterval(() => void checkOnline(), 120_000);

  if (welcomeForced() || (settings && !settings.onboarded)) {
    showWelcome();
  } else {
    navigate("home");
  }

  void onEngine((state) => {
    appState.engine = state;
    renderHealth();
    renderDlButton();
    if (dlOpen) void renderDlDropdown();
    window.dispatchEvent(new CustomEvent("rmw-engine", { detail: state }));
  });
  let statsTimer: number | undefined;
  void onDataChanged(() => {
    window.clearTimeout(statsTimer);
    statsTimer = window.setTimeout(() => {
      void refreshStats();
      // Newly crawled threads can introduce new smilies; refresh the in-memory
      // catalog so they render without an app restart.
      void loadSmilies();
    }, 400);
  });
  void onLog((entry) => {
    window.dispatchEvent(new CustomEvent("rmw-log", { detail: entry }));
  });
}

void init();

export function gotoThread(threadId: number) {
  navigate("viewer", { mode: "thread", threadId });
}
export function gotoMember(memberId: number) {
  navigate("members", { memberId });
}
export function gotoForumInViewer(forumId: number) {
  navigate("viewer", { mode: "forum", forumId });
}
export { esc };
