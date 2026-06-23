import { openUrl } from "@tauri-apps/plugin-opener";
import { api, onEngine } from "../api";
import { activityRow } from "../components/activity";
import { showConfirm } from "../components/modal";
import { esc, fmtNum } from "../format";
import { icon } from "../icons";
import { enginePhase } from "../main";
import type { LogEntry, QueueItem } from "../types";

let refreshTimer: number | undefined;

export async function render(container: HTMLElement) {
  container.innerHTML = `
  <div class="view view-downloads">
    <div class="panel downloads-toolbar">
      <div class="panel-header-inline">${icon("download")} DOWNLOADS</div>
      <div class="toolbar-actions">
        <button class="btn" id="dl-toggle">…</button>
        <button class="btn" id="dl-retry">${icon("rotate-cw")} Retry Failed</button>
        <button class="btn" id="dl-clear-done">${icon("trash-2")} Clear Completed</button>
        <button class="btn btn-danger" id="dl-clear-pending">${icon("x")} Clear Pending</button>
      </div>
    </div>

    <div class="downloads-cols">
      <section class="panel downloads-queue">
        <div class="panel-header">${icon("clock")} QUEUE <span class="chip" id="q-pending-chip"></span></div>
        <div class="queue-table" id="queue-active"><div class="loading">Loading…</div></div>
      </section>
      <aside class="downloads-side">
        <div class="panel">
          <div class="panel-header">${icon("info")} SUMMARY</div>
          <div class="side-body" id="queue-summary"></div>
        </div>
        <div class="panel downloads-failures">
          <div class="panel-header">${icon("triangle-alert")} RECENT FAILURES
            <button class="btn btn-xs panel-header-action" id="dl-clear-failed" title="Clear the failures list">${icon("trash-2")} Clear</button>
          </div>
          <div class="queue-table queue-failed" id="queue-failed"></div>
        </div>
      </aside>
    </div>

    <section class="panel downloads-log">
      <div class="panel-header">${icon("file-text")} LIVE LOG</div>
      <ul class="activity-list" id="dl-log"></ul>
    </section>
  </div>`;

  document.getElementById("dl-retry")!.addEventListener("click", async () => {
    await api.queueRetryFailed();
    void refresh();
  });
  document.getElementById("dl-clear-done")!.addEventListener("click", async () => {
    await api.queueClearDone();
    void refresh();
  });
  document.getElementById("dl-clear-pending")!.addEventListener("click", async () => {
    const ok = await showConfirm("Remove all pending jobs from the queue? Finished work is kept.", {
      title: "Remove pending jobs?",
      icon: "trash-2",
      confirmLabel: "Remove",
      danger: true,
    });
    if (!ok) return;
    await api.queueClearPending();
    void refresh();
  });
  document.getElementById("dl-toggle")!.addEventListener("click", async () => {
    const engine = await api.engineStatus();
    await api.engineSetRunning(!engine.running);
    void refresh();
  });
  document.getElementById("dl-clear-failed")!.addEventListener("click", async () => {
    await api.queueClearFailed();
    void refresh();
  });

  const logList = document.getElementById("dl-log")!;
  const recent = await api.getActivity(30);
  logList.innerHTML = recent.map(activityRow).join("");

  const onLogEvt = (e: Event) => {
    if (!logList.isConnected) {
      window.removeEventListener("rmw-log", onLogEvt);
      return;
    }
    logList.insertAdjacentHTML("afterbegin", activityRow((e as CustomEvent<LogEntry>).detail));
    while (logList.children.length > 50) logList.lastElementChild?.remove();
  };
  window.addEventListener("rmw-log", onLogEvt);

  void onEngine(() => {
    if (!logList.isConnected) return;
    window.clearTimeout(refreshTimer);
    refreshTimer = window.setTimeout(() => void refresh(), 300);
  });

  await refresh();
}

async function refresh() {
  const activeEl = document.getElementById("queue-active");
  const failedEl = document.getElementById("queue-failed");
  const summaryEl = document.getElementById("queue-summary");
  const chip = document.getElementById("q-pending-chip");
  const toggle = document.getElementById("dl-toggle");
  if (!activeEl || !failedEl || !summaryEl) return;

  const [engine, active, failed] = await Promise.all([
    api.engineStatus(),
    api.queueList(undefined, 80),
    api.queueList("failed", 20),
  ]);

  if (toggle) {
    const phase = enginePhase(engine);
    toggle.innerHTML =
      phase === "pausing"
        ? `${icon("pause")} Pausing…`
        : engine.running
          ? `${icon("pause")} Pause All`
          : `${icon("play")} Resume All`;
    toggle.toggleAttribute("disabled", phase === "pausing");
  }
  if (chip) chip.textContent = `${fmtNum(engine.counts.pending)} pending`;

  summaryEl.innerHTML = `
    <div class="kv"><span>In progress</span><b>${engine.counts.in_progress}</b></div>
    <div class="kv"><span>Pending</span><b>${fmtNum(engine.counts.pending)}</b></div>
    <div class="kv"><span>Completed</span><b>${fmtNum(engine.counts.done)}</b></div>
    <div class="kv"><span>Failed</span><b>${fmtNum(engine.counts.failed)}</b></div>
    <div class="kv"><span>Status</span><b>${engine.running ? (engine.current ? "crawling" : "idle") : "paused"}</b></div>
  `;

  activeEl.innerHTML = active.length
    ? active.map((q) => queueRow(q, engine.current)).join("")
    : `<div class="empty">Queue is empty. Archive a forum, thread, or member to add work.</div>`;

  failedEl.innerHTML = failed.length
    ? failed.map(failedRow).join("")
    : `<div class="empty">No failures.</div>`;

  bindOpenButtons(activeEl);
  bindOpenButtons(failedEl);
  failedEl.querySelectorAll<HTMLButtonElement>("button[data-remove]").forEach((b) => {
    b.addEventListener("click", async (e) => {
      e.stopPropagation();
      await api.queueRemove(Number(b.dataset.remove));
      void refresh();
    });
  });
}

function bindOpenButtons(scope: HTMLElement) {
  scope.querySelectorAll<HTMLButtonElement>("button[data-open]").forEach((b) => {
    b.addEventListener("click", (e) => {
      e.stopPropagation();
      const url = b.dataset.open;
      if (url) void openUrl(url).catch(() => {});
    });
  });
}

// Labels for the job kinds enqueued by the crawler (see run_job in
// crawler/mod.rs); anything unmapped falls back to the raw kind.
const KIND_LABELS: Record<string, string> = {
  root: "ROOT",
  category: "CATEGORY",
  forum: "FORUM",
  thread: "THREAD",
  member: "MEMBER",
  member_about: "ABOUT",
  member_medals: "MEDALS",
  member_profileposts: "WALL",
  ppcomments: "COMMENTS",
  member_search: "CONTENT",
  reactions: "REACTIONS",
  asset: "ASSET",
};

function kindChip(kind: string): string {
  const label = KIND_LABELS[kind] ?? kind.toUpperCase();
  return `<span class="chip chip-kind chip-${esc(kind)}">${esc(label)}</span>`;
}

function openBtn(url: string): string {
  return `<button class="btn btn-xs queue-open" data-open="${esc(url)}" title="Open this page in your browser">${icon("external-link")}</button>`;
}

function queueRow(q: QueueItem, _current: string | null): string {
  const isActive = q.status === "in_progress";
  return `
  <div class="queue-row ${isActive ? "is-running" : ""}">
    ${kindChip(q.kind)}
    <span class="queue-label" title="${esc(q.url)}">${esc(q.label ?? q.url)}</span>
    <span class="queue-state">${
      isActive ? `<span class="spinner"></span> downloading` : `queued${q.retries ? ` · retry ${q.retries}` : ""}`
    }</span>
    ${openBtn(q.url)}
  </div>`;
}

function failedRow(q: QueueItem): string {
  return `
  <div class="queue-row queue-row-failed">
    ${kindChip(q.kind)}
    <span class="queue-label" title="${esc(q.url)}\n${esc(q.last_error ?? "")}">${esc(q.label ?? q.url)}</span>
    <span class="queue-err">${esc(q.last_error ?? "error")}</span>
    ${openBtn(q.url)}
    <button class="btn btn-xs" data-remove="${q.id}" title="Remove from queue">${icon("x")}</button>
  </div>`;
}
