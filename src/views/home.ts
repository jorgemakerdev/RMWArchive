import { api } from "../api";
import { activityRow } from "../components/activity";
import { PigNerd } from "../components/pigNerd";
import { esc, fmtBytes, fmtNum } from "../format";
import { icon } from "../icons";
import { enginePhase, navigate, type ViewId } from "../main";
import type { EngineState, LogEntry, Stats } from "../types";

type StatKey =
  | "categories"
  | "forums"
  | "threads"
  | "posts"
  | "members"
  | "misc"
  | "assets_done";

const ACTIVITY_LIMIT = 60;

// Forum shutdown begins at midnight on December 11, 2026, in Japan Standard
// Time. An ISO offset keeps the countdown accurate regardless of local time.
const FORUM_CLOSE = new Date("2026-12-11T00:00:00+09:00");
const FORUM_CLOSE_LABEL = formatForumCloseLabel(FORUM_CLOSE);

function formatForumCloseLabel(date: Date): string {
  const parts = new Intl.DateTimeFormat("en-US", {
    timeZone: "Asia/Tokyo",
    year: "numeric",
    month: "long",
    day: "numeric",
  }).formatToParts(date);
  const value = (type: Intl.DateTimeFormatPartTypes) => parts.find((part) => part.type === type)?.value!;
  const day = Number(value("day"));
  const suffix = day % 100 >= 11 && day % 100 <= 13 ? "th" : ({ 1: "st", 2: "nd", 3: "rd" }[day % 10] ?? "th");
  return `${value("month")} ${day}${suffix}, ${value("year")} JST`;
}

const STAT_CARDS: { key: StatKey; label: string; icon: string; nav?: ViewId }[] = [
  { key: "categories", label: "CATEGORIES", icon: "layers" },
  { key: "forums", label: "FORUMS", icon: "folder" },
  { key: "threads", label: "THREADS", icon: "message-square" },
  { key: "posts", label: "POSTS", icon: "file-text" },
  { key: "members", label: "MEMBERS", icon: "users", nav: "members" },
  { key: "misc", label: "MISCELLANEOUS", icon: "shapes", nav: "misc" },
  { key: "assets_done", label: "ASSETS", icon: "image" },
];

export async function render(container: HTMLElement) {
  container.innerHTML = `<div class="view view-home"><div class="loading">Loading…</div></div>`;

  const [stats, engine, activity] = await Promise.all([
    api.getStats(),
    api.engineStatus(),
    api.getActivity(ACTIVITY_LIMIT),
  ]);

  container.innerHTML = `
  <div class="view view-home">
    <section class="panel hero">
      <div class="hero-pig" id="hero-pig" title="Hi!"></div>
      <div>
        <h1>Welcome to RMW Archive</h1>
        <p>Your complete local archive of the RPG Maker Web forums.<br/>
           Explore, discover, and preserve the community before it goes offline.</p>
      </div>
    </section>

    <section class="panel countdown" aria-label="Time until the forums close">
      <div class="countdown-lead">
        <div class="countdown-icon">${icon("hourglass")}</div>
        <div>
          <div class="countdown-label">The RPG Maker Web forums go offline in</div>
          <div class="countdown-date">Closure day · <b>${esc(FORUM_CLOSE_LABEL)}</b></div>
        </div>
      </div>
      <div class="countdown-clock" id="home-countdown">
        <div class="cd-seg"><b data-cd="d">–</b><span>days</span></div>
        <div class="cd-seg"><b data-cd="h">–</b><span>hours</span></div>
        <div class="cd-seg"><b data-cd="m">–</b><span>minutes</span></div>
        <div class="cd-seg"><b data-cd="s">–</b><span>seconds</span></div>
      </div>
    </section>

    <section class="stat-grid">
      ${STAT_CARDS.map(
        (c) => `
        <div class="panel stat-card${c.nav ? " stat-card--link" : ""}"${c.nav ? ` data-nav="${c.nav}" role="button" tabindex="0" title="Open ${esc(c.label.toLowerCase())}"` : ""}>
          <div class="stat-icon">${icon(c.icon)}</div>
          <div class="stat-value" data-stat="${c.key}">${fmtNum(stats[c.key])}</div>
          <div class="stat-label">${c.label}</div>
        </div>`
      ).join("")}
    </section>

    <div class="home-cols">
      <section class="panel home-activity">
        <div class="panel-header">${icon("clock")} RECENT ACTIVITY</div>
        <ul class="activity-list" id="home-activity">
          ${activity.length ? activity.map(activityRow).join("") : `<li class="empty">No activity yet. Discover the forum root to get started.</li>`}
        </ul>
      </section>

      <div class="home-side">
        <section class="panel">
          <div class="panel-header">${icon("zap")} QUICK ACTIONS</div>
          <div class="quick-actions">
            <button class="btn btn-primary" id="qa-discover">${icon("globe")} Discover Forum Root</button>
            <button class="btn" id="qa-member">${icon("user-plus")} Add Member Profile</button>
            <button class="btn" id="qa-resume">${resumeLabel(engine)}</button>
            <button class="btn" id="qa-viewer">${icon("book-open")} Open Viewer</button>
          </div>
        </section>

        <section class="panel">
          <div class="panel-header">${icon("hard-drive")} STORAGE &amp; ARCHIVE</div>
          <div class="storage-body">
            <div class="storage-big" data-store="total">${fmtBytes(stats.archive_bytes)}</div>
            <div class="storage-sub">total used by the app</div>
            <div class="storage-rows">
              <div class="kv"><span>${icon("database")} Database</span><b data-store="db">${fmtBytes(stats.db_bytes)}</b></div>
              <div class="kv"><span>${icon("image")} Assets (<span data-store="assetcount">${fmtNum(stats.assets_done)}</span> files)</span><b data-store="assets">${fmtBytes(stats.assets_bytes)}</b></div>
              <div class="kv"><span>${icon("file-text")} Raw HTML</span><b data-store="raw">${fmtBytes(stats.raw_bytes)}</b></div>
            </div>
            <div class="storage-sub" data-store="dlsub">asset downloads: ${fmtNum(stats.assets_done)} / ${fmtNum(stats.assets_total)}</div>
            <div class="meter"><div class="meter-fill" data-store="meter" style="width:${meterPct(stats)}%"></div></div>
            <div class="storage-path" title="${esc(stats.archive_dir)}">${esc(stats.archive_dir)}</div>
          </div>
        </section>
      </div>
    </div>
  </div>`;

  document.getElementById("qa-discover")?.addEventListener("click", async () => {
    await api.discoverRoot();
    navigate("downloads");
  });
  document.getElementById("qa-member")?.addEventListener("click", () => navigate("members"));
  document.getElementById("qa-resume")?.addEventListener("click", async () => {
    const running = (await api.engineStatus()).running;
    await api.engineSetRunning(!running);
  });
  document.getElementById("qa-viewer")?.addEventListener("click", () => navigate("viewer"));

  container.querySelectorAll<HTMLElement>(".stat-card--link[data-nav]").forEach((card) => {
    const go = () => navigate(card.dataset.nav as ViewId);
    card.addEventListener("click", go);
    card.addEventListener("keydown", (e) => {
      if (e.key === "Enter" || e.key === " ") {
        e.preventDefault();
        go();
      }
    });
  });

  const pigHost = document.getElementById("hero-pig");
  if (pigHost) {
    const pig = new PigNerd(pigHost).start();
    pigHost.addEventListener("click", () => pig.blinkNow());
  }

  const list = document.getElementById("home-activity")!;
  const root = container.querySelector(".view-home") as HTMLElement;

  startCountdown(root);

  // The activity card follows the side column height while its list scrolls internally.
  const syncHeight = () => {
    if (!root.isConnected) {
      window.removeEventListener("resize", syncHeight);
      return;
    }
    const side = root.querySelector(".home-side") as HTMLElement | null;
    const activity = root.querySelector(".home-activity") as HTMLElement | null;
    if (side && activity) activity.style.height = `${side.offsetHeight}px`;
  };
  requestAnimationFrame(syncHeight);
  window.addEventListener("resize", syncHeight);

  const onLogEvt = (e: Event) => {
    if (!root.isConnected) {
      window.removeEventListener("rmw-log", onLogEvt);
      return;
    }
    const wasEmpty = list.querySelector(".empty");
    if (wasEmpty) list.innerHTML = "";
    list.insertAdjacentHTML("afterbegin", activityRow((e as CustomEvent<LogEntry>).detail));
    while (list.children.length > ACTIVITY_LIMIT) list.lastElementChild?.remove();
  };
  window.addEventListener("rmw-log", onLogEvt);

  const onStats = (e: Event) => {
    if (!root.isConnected) {
      window.removeEventListener("rmw-stats", onStats);
      return;
    }
    updateStats(root as HTMLElement, (e as CustomEvent<Stats>).detail);
  };
  window.addEventListener("rmw-stats", onStats);

  const onEngineEvt = (e: Event) => {
    if (!root.isConnected) {
      window.removeEventListener("rmw-engine", onEngineEvt);
      return;
    }
    const btn = document.getElementById("qa-resume");
    if (btn) btn.innerHTML = resumeLabel((e as CustomEvent<EngineState>).detail);
  };
  window.addEventListener("rmw-engine", onEngineEvt);
}

function resumeLabel(e: EngineState | null): string {
  if (enginePhase(e) === "pausing") return `${icon("pause")} Pausing…`;
  return e?.running
    ? `${icon("pause")} Pause Crawler`
    : `${icon("play")} Resume Downloads`;
}

function meterPct(s: Stats): number {
  return s.assets_total ? Math.round((100 * s.assets_done) / s.assets_total) : 0;
}

function setVal(el: Element | null, text: string) {
  if (!el || el.textContent === text) return;
  el.textContent = text;
  const host = (el as HTMLElement).closest(".stat-card") ?? (el as HTMLElement);
  host.classList.remove("is-flash");
  // Force reflow so the animation restarts even on rapid consecutive updates.
  void (host as HTMLElement).offsetWidth;
  host.classList.add("is-flash");
}

function updateStats(root: HTMLElement, s: Stats) {
  for (const c of STAT_CARDS) {
    setVal(root.querySelector(`[data-stat="${c.key}"]`), fmtNum(s[c.key]));
  }
  setVal(root.querySelector('[data-store="total"]'), fmtBytes(s.archive_bytes));
  setVal(root.querySelector('[data-store="db"]'), fmtBytes(s.db_bytes));
  setVal(root.querySelector('[data-store="assets"]'), fmtBytes(s.assets_bytes));
  setVal(root.querySelector('[data-store="raw"]'), fmtBytes(s.raw_bytes));
  setVal(root.querySelector('[data-store="assetcount"]'), fmtNum(s.assets_done));
  setVal(
    root.querySelector('[data-store="dlsub"]'),
    `asset downloads: ${fmtNum(s.assets_done)} / ${fmtNum(s.assets_total)}`
  );
  const meter = root.querySelector('[data-store="meter"]') as HTMLElement | null;
  if (meter) meter.style.width = `${meterPct(s)}%`;
}

// The timer stops when the view leaves the document or the target passes.
function startCountdown(root: HTMLElement) {
  const clock = root.querySelector<HTMLElement>("#home-countdown");
  if (!clock) return;
  let timer = 0;
  const set = (key: string, val: number, pad = 0) => {
    const el = clock.querySelector(`[data-cd="${key}"]`);
    if (el) el.textContent = pad ? String(val).padStart(pad, "0") : String(val);
  };
  const tick = () => {
    if (!root.isConnected) {
      window.clearInterval(timer);
      return;
    }
    const ms = FORUM_CLOSE.getTime() - Date.now();
    if (ms <= 0) {
      clock.innerHTML = `<div class="countdown-over">The forums are now offline — this archive is what remains.</div>`;
      window.clearInterval(timer);
      return;
    }
    const s = Math.floor(ms / 1000);
    set("d", Math.floor(s / 86400));
    set("h", Math.floor((s % 86400) / 3600), 2);
    set("m", Math.floor((s % 3600) / 60), 2);
    set("s", s % 60, 2);
  };
  tick();
  timer = window.setInterval(tick, 1000);
}
