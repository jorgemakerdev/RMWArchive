import { save } from "@tauri-apps/plugin-dialog";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { api, resolveAssetUrl } from "../api";
import { esc, fmtNum, fmtNumFull, spriteStyle } from "../format";
import { icon } from "../icons";
import type {
  BannerCatalog,
  MedalCatalog,
  MiscData,
  ReactionDef,
  Smilie,
  TrophyCatalog,
} from "../types";

type CatId = "emotes" | "reactions" | "medals" | "trophies" | "banners";

interface Cat {
  id: CatId;
  label: string;
  icon: string;
  count: number;
  blurb: string;
  render: () => string;
}

export async function render(container: HTMLElement) {
  container.innerHTML = `<div class="view view-misc"><div class="loading">Loading…</div></div>`;

  let data: MiscData;
  try {
    data = await api.getMisc();
  } catch (e) {
    container.innerHTML = `<div class="view view-misc"><section class="panel"><div class="empty">Couldn't load miscellaneous data.<br/>${esc(String(e))}</div></section></div>`;
    return;
  }
  if (!container.isConnected) return;

  const cats: Cat[] = [
    {
      id: "emotes",
      label: "EMOTES",
      icon: "heart",
      count: data.smilies.length,
      blurb: "Every smilie shortcode in the forum's catalog.",
      render: () => grid(data.smilies, emoteTile, "No emotes archived yet."),
    },
    {
      id: "reactions",
      label: "REACTIONS",
      icon: "heart",
      count: data.reactions.length,
      blurb: "Post reactions, with how often each was used.",
      render: () => grid(data.reactions, reactionTile, "No reactions archived yet."),
    },
    {
      id: "medals",
      label: "MEDALS",
      icon: "medal",
      count: data.medals.length,
      blurb: "Award medals, with how many members earned each.",
      render: () => list(data.medals, medalRow, "No medals archived yet."),
    },
    {
      id: "trophies",
      label: "TROPHIES",
      icon: "shield-check",
      count: data.trophies.length,
      blurb: "Trophies by point value, with how many members hold each.",
      render: () => list(data.trophies, trophyRow, "No trophies archived yet."),
    },
    {
      id: "banners",
      label: "BANNERS",
      icon: "archive",
      count: data.banners.length,
      blurb: "Header banners, with how many members wear each.",
      render: () => banners(data.banners),
    },
  ];

  const total = cats.reduce((n, c) => n + c.count, 0);
  let active: CatId = (cats.find((c) => c.count > 0) ?? cats[0]).id;

  container.innerHTML = `
  <div class="view view-misc">
    <section class="panel hero misc-hero">
      <div class="misc-hero-icon">${icon("shapes")}</div>
      <div>
        <h1>Miscellaneous</h1>
        <p>The odds and ends of the archive — emotes, reactions, medals, trophies
           and banners. ${total ? `<b>${fmtNumFull(total)}</b> items catalogued.` : "Nothing catalogued yet — archive some content to fill these in."}</p>
      </div>
    </section>

    <section class="stat-grid misc-cats">
      ${cats
        .map(
          (c) => `
        <button class="panel stat-card misc-cat${c.id === active ? " is-active" : ""}" data-cat="${c.id}">
          <div class="stat-icon">${icon(c.icon)}</div>
          <div class="stat-value">${fmtNum(c.count)}</div>
          <div class="stat-label">${c.label}</div>
        </button>`
        )
        .join("")}
    </section>

    <section class="panel misc-panel">
      <div class="panel-header"><span id="misc-head-title"></span><span class="misc-head-right"><span class="misc-head-blurb" id="misc-head-blurb"></span><button class="btn btn-xs misc-export" id="misc-export" hidden>${icon("download")} Export ZIP</button></span></div>
      <div class="misc-body" id="misc-body"></div>
    </section>
  </div>`;

  const bodyEl = container.querySelector<HTMLElement>("#misc-body")!;
  const titleEl = container.querySelector<HTMLElement>("#misc-head-title")!;
  const blurbEl = container.querySelector<HTMLElement>("#misc-head-blurb")!;
  const exportBtn = container.querySelector<HTMLButtonElement>("#misc-export");

  const show = (id: CatId) => {
    active = id;
    const cat = cats.find((c) => c.id === id)!;
    titleEl.textContent = `${cat.label} · ${fmtNumFull(cat.count)}`;
    blurbEl.textContent = cat.blurb;
    bodyEl.innerHTML = cat.render();
    container.querySelectorAll<HTMLElement>(".misc-cat").forEach((b) => {
      b.classList.toggle("is-active", b.dataset.cat === id);
    });
    if (exportBtn) exportBtn.hidden = !(id === "emotes" && data.smilies.length > 0);
  };

  container.querySelectorAll<HTMLElement>(".misc-cat").forEach((btn) => {
    btn.addEventListener("click", () => show(btn.dataset.cat as CatId));
  });
  exportBtn?.addEventListener("click", () => void runEmoteExport(exportBtn));

  show(active);
}

async function runEmoteExport(btn: HTMLButtonElement): Promise<void> {
  const dest = await save({
    title: "Export emotes",
    defaultPath: "rmw-emotes.zip",
    filters: [{ name: "Zip archive", extensions: ["zip"] }],
  });
  if (typeof dest !== "string") return;
  const original = btn.innerHTML;
  btn.disabled = true;
  btn.innerHTML = `${icon("download")} Exporting…`;
  try {
    const res = await api.exportEmotes(dest);
    btn.innerHTML = `${icon("check")} Exported ${fmtNum(res.images)}`;
    void revealItemInDir(res.path).catch(() => {});
  } catch (e) {
    btn.innerHTML = `${icon("x")} Export failed`;
    console.error("Emote export failed:", e);
  }
  window.setTimeout(() => {
    if (!btn.isConnected) return;
    btn.innerHTML = original;
    btn.disabled = false;
  }, 2500);
}

function grid<T>(items: T[], tile: (item: T) => string, empty: string): string {
  if (!items.length) return `<div class="empty">${empty}</div>`;
  return `<div class="misc-emotes">${items.map(tile).join("")}</div>`;
}

function list<T>(items: T[], row: (item: T) => string, empty: string): string {
  if (!items.length) return `<div class="empty">${empty}</div>`;
  return `<ul class="misc-list">${items.map(row).join("")}</ul>`;
}

// Largest an emote renders inside its tile: bigger sprites/images scale down to
// fit (keeping aspect ratio); smaller ones stay at their natural size.
const EMOTE_MAX = 72;

// Reaction artwork always uses a sprite slice; smilies may use direct images.
function art(item: Smilie | ReactionDef, sprite: boolean, fallback: string): string {
  const url = resolveAssetUrl(item.image_url) ?? "";
  if (sprite && item.w > 0 && url) {
    const style = spriteStyle(url, item.x, item.y, item.w, item.h, item.sized);
    const scale = Math.min(1, EMOTE_MAX / Math.max(item.w, item.h));
    if (scale < 1) {
      // A sprite slice is a fixed-size box, so shrink the whole element
      // (background included) and size the wrapper to the scaled dimensions —
      // that way it claims only that much room in the tile.
      const box = `width:${Math.round(item.w * scale)}px;height:${Math.round(item.h * scale)}px`;
      return `<span class="misc-art-fit" style="${box}"><span class="misc-art" style="${style}transform:scale(${scale});transform-origin:top left"></span></span>`;
    }
    return `<span class="misc-art" style="${style}"></span>`;
  }
  if (!sprite && url) {
    return `<img class="misc-art" src="${esc(url)}" alt="" loading="lazy"/>`;
  }
  return `<span class="misc-art misc-art--blank">${esc(fallback)}</span>`;
}

function emoteTile(s: Smilie): string {
  const title = esc(s.name ?? s.shortname);
  return `<div class="misc-emote" title="${title}">
    <div class="misc-emote-frame">${art(s, s.is_sprite, "?")}</div>
    <div class="misc-emote-code">${esc(s.shortname)}</div>
  </div>`;
}

function reactionTile(r: ReactionDef): string {
  const name = r.name ?? "reaction";
  return `<div class="misc-emote" title="${esc(name)}">
    <div class="misc-emote-frame">${art(r, true, name)}</div>
    <div class="misc-emote-code">${esc(name)}</div>
    <div class="misc-emote-sub">${fmtNumFull(r.used_count)} use${r.used_count === 1 ? "" : "s"}</div>
  </div>`;
}

function medalRow(md: MedalCatalog): string {
  const img = resolveAssetUrl(md.image_url);
  const media = img
    ? `<img class="misc-medal-img" src="${esc(img)}" alt="${esc(md.name)}" loading="lazy"/>`
    : `<span class="misc-medal-img misc-medal-img--blank">${icon("medal")}</span>`;
  return `<li class="misc-row">
    <span class="misc-row-media">${media}</span>
    <div class="misc-row-main">
      <div class="misc-row-name">${esc(md.name)}</div>
      ${md.description ? `<div class="misc-row-desc">${esc(md.description)}</div>` : ""}
    </div>
    ${countBadge(md.awarded_count)}
  </li>`;
}

function trophyRow(t: TrophyCatalog): string {
  return `<li class="misc-row">
    <span class="misc-row-media misc-trophy-value">${fmtNum(t.value)}</span>
    <div class="misc-row-main">
      <div class="misc-row-name">${esc(t.name)}</div>
      ${t.description ? `<div class="misc-row-desc">${esc(t.description)}</div>` : ""}
    </div>
    ${countBadge(t.awarded_count)}
  </li>`;
}

function banners(items: BannerCatalog[]): string {
  if (!items.length) return `<div class="empty">No banners archived yet.</div>`;
  const cards = items
    .map((b) => {
      const img = resolveAssetUrl(b.image_url);
      const art = img
        ? `<img src="${esc(img)}" alt="${esc(b.id)}" loading="lazy"/>`
        : `<span class="misc-banner-art--text">${esc(b.id)}</span>`;
      return `<div class="misc-banner">
        <div class="misc-banner-art">${art}</div>
        <div class="misc-banner-meta">
          <div class="misc-row-name">${esc(b.id)}</div>
          ${countBadge(b.member_count)}
        </div>
      </div>`;
    })
    .join("");
  return `<div class="misc-banners">${cards}</div>`;
}

function countBadge(n: number): string {
  return `<span class="misc-count"><b>${fmtNumFull(n)}</b> member${n === 1 ? "" : "s"}</span>`;
}
