// Stored BBCode is reconstructed from rendered forum HTML and resolved against local assets.

import { openPath, openUrl } from "@tauri-apps/plugin-opener";
import attachmentIcon from "./assets/icons/attachment.svg?raw";
import mediaPlayIcon from "./assets/icons/media-play.svg?raw";
import { api, resolveAssetMarkers, resolveAssetUrl } from "./api";
import { avatarImg, esc, fmtDate, spriteStyle } from "./format";
import { icon } from "./icons";
// The main ↔ bbcode import cycle is safe because gotoMember runs only from deferred handlers.
import { gotoMember } from "./main";
import type {
  Attachment,
  ReactionEntry,
  ReactionInfo,
  ReactionTarget,
  ReactionType,
  Smilie,
} from "./types";

let smilieList: Smilie[] = [];
let smilieRe: RegExp | null = null;
const smilieByCode = new Map<string, Smilie>();
let archiveDir = "";

export async function loadSmilies(): Promise<void> {
  try {
    [smilieList, archiveDir] = await Promise.all([
      api.getSmilies(),
      api.getSettings().then((s) => s.archive_dir),
    ]);
  } catch {
    smilieList = [];
  }
  smilieByCode.clear();
  for (const s of smilieList) smilieByCode.set(s.shortname, s);
  // Match longest shortcodes first so ":LZSsmile:" wins over ":(" etc.
  const codes = smilieList
    .map((s) => s.shortname)
    .filter((c) => c.length > 0)
    .sort((a, b) => b.length - a.length)
    .map((c) => c.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  smilieRe = codes.length ? new RegExp(codes.join("|"), "g") : null;
}

function smilieImg(s: Smilie): string {
  const url = s.image_url ?? "";
  const title = esc(s.name ?? s.shortname);
  if (s.is_sprite && s.w > 0) {
    return `<span class="smilie" title="${title}" style="display:inline-block;${spriteStyle(url, s.x, s.y, s.w, s.h, s.sized)}vertical-align:middle"></span>`;
  }
  return `<img class="smilie" src="${esc(url)}" alt="${esc(s.shortname)}" title="${title}" loading="lazy"/>`;
}

function renderText(text: string): string {
  if (!smilieRe) return esc(text);
  let out = "";
  let last = 0;
  smilieRe.lastIndex = 0;
  let m: RegExpExecArray | null;
  while ((m = smilieRe.exec(text))) {
    const s = smilieByCode.get(m[0]);
    if (!s || !s.image_url) continue;
    out += esc(text.slice(last, m.index)) + smilieImg(s);
    last = m.index + m[0].length;
  }
  out += esc(text.slice(last));
  return out;
}

type Node =
  | { type: "text"; text: string; raw?: boolean }
  | { type: "tag"; name: string; arg: string; attrs: Record<string, string>; children: Node[] };

const RAW_TAGS = new Set(["code", "icode", "plain"]);
const CONTAINERS = new Set([
  "b", "i", "u", "s", "color", "font", "size", "url", "email", "user", "quote",
  "spoiler", "center", "right", "indent", "heading", "list", "img", "media", "hr",
  ...RAW_TAGS,
]);

const TAG_RE = /\[(\/?)([a-zA-Z*]+)((?:=|\s)[^\]]*)?\]/g;

function parseAttrs(rest: string): { arg: string; attrs: Record<string, string> } {
  const attrs: Record<string, string> = {};
  let arg = "";
  if (rest.startsWith("=")) {
    arg = rest.slice(1).trim().replace(/^['"]|['"]$/g, "");
  } else {
    const re = /(\w+)="([^"]*)"/g;
    let m: RegExpExecArray | null;
    while ((m = re.exec(rest))) attrs[m[1].toLowerCase()] = m[2];
  }
  return { arg, attrs };
}

function parse(src: string): Node[] {
  const root: Node = { type: "tag", name: "#root", arg: "", attrs: {}, children: [] };
  const stack: Node[] = [root];
  const top = () => stack[stack.length - 1] as Extract<Node, { type: "tag" }>;
  const pushText = (text: string, raw = false) => {
    if (text) top().children.push({ type: "text", text, raw });
  };

  let last = 0;
  let m: RegExpExecArray | null;
  TAG_RE.lastIndex = 0;
  while ((m = TAG_RE.exec(src))) {
    if (m.index > last) pushText(src.slice(last, m.index));
    last = TAG_RE.lastIndex;
    const close = m[1] === "/";
    const name = m[2].toLowerCase();
    const rest = m[3] ?? "";

    if (!close && RAW_TAGS.has(name)) {
      // Raw tag: take everything up to its close literally.
      const closeTag = `[/${name}]`;
      const idx = src.toLowerCase().indexOf(closeTag, last);
      const end = idx === -1 ? src.length : idx;
      const { arg, attrs } = parseAttrs(rest);
      const node: Node = { type: "tag", name, arg, attrs, children: [{ type: "text", text: src.slice(last, end), raw: true }] };
      top().children.push(node);
      last = idx === -1 ? src.length : idx + closeTag.length;
      TAG_RE.lastIndex = last;
      continue;
    }

    if (name === "*") {
      if (top().name === "*") stack.pop();
      const item: Node = { type: "tag", name: "*", arg: "", attrs: {}, children: [] };
      top().children.push(item);
      stack.push(item);
      continue;
    }

    if (close) {
      if (name === "list" && top().name === "*") stack.pop();
      const i = [...stack].reverse().findIndex((n) => n.type === "tag" && (n as any).name === name);
      if (i >= 0) {
        for (let k = 0; k <= i; k++) stack.pop();
      } else {
        pushText(m[0]);
      }
      continue;
    }

    if (CONTAINERS.has(name)) {
      const { arg, attrs } = parseAttrs(rest);
      const node: Node = { type: "tag", name, arg, attrs, children: [] };
      top().children.push(node);
      stack.push(node);
    } else {
      pushText(m[0]);
    }
  }
  if (last < src.length) pushText(src.slice(last));
  return root.children;
}

// `ratio` is height/width; `height` is reserved for providers with fixed widgets.
interface MediaInfo {
  embed: string;
  link: string;
  label: string;
  ratio?: number;
  height?: number;
}

const MEDIA: Record<string, (id: string) => MediaInfo> = {
  youtube: (id) => {
    const [vid, start] = id.split(":");
    return {
      // youtube-nocookie avoids the "configuration error" the cookie domain
      // triggers inside the embedded webview.
      embed: `https://www.youtube-nocookie.com/embed/${vid}${start ? `?start=${start}` : ""}`,
      link: `https://youtu.be/${vid}`,
      label: "YouTube",
      ratio: 9 / 16,
    };
  },
  vimeo: (id) => ({ embed: `https://player.vimeo.com/video/${id}`, link: `https://vimeo.com/${id}`, label: "Vimeo", ratio: 9 / 16 }),
  dailymotion: (id) => ({ embed: `https://www.dailymotion.com/embed/video/${id}`, link: `https://dai.ly/${id}`, label: "Dailymotion", ratio: 9 / 16 }),
  googledrive: (id) => ({ embed: `https://drive.google.com/file/d/${id}/preview`, link: `https://drive.google.com/file/d/${id}/view`, label: "Google Drive", height: 480 }),
  googlesheets: (id) => ({ embed: `https://docs.google.com/spreadsheets/d/${id}/preview`, link: `https://docs.google.com/spreadsheets/d/${id}`, label: "Google Sheets", height: 500 }),
  steamstore: (id) => ({ embed: `https://store.steampowered.com/widget/${id}/`, link: `https://store.steampowered.com/app/${id}`, label: "Steam", height: 190 }),
  spotify: (id) => ({ embed: `https://open.spotify.com/embed/${id.replace(/:/g, "/")}`, link: `https://open.spotify.com/${id.replace(/:/g, "/")}`, label: "Spotify", height: 352 }),
  soundcloud: (id) => ({ embed: "", link: `https://soundcloud.com/${id}`, label: "SoundCloud" }),
  twit_x: (id) => ({ embed: `https://platform.twitter.com/embed/Tweet.html?id=${id}`, link: `https://twitter.com/i/web/status/${id}`, label: "X (Twitter)", height: 560 }),
  twitter: (id) => ({ embed: `https://platform.twitter.com/embed/Tweet.html?id=${id}`, link: `https://twitter.com/i/web/status/${id}`, label: "Twitter", height: 560 }),
  imgur: (id) => ({ embed: "", link: `https://imgur.com/${id}`, label: "Imgur" }),
};

const PLAY_ICON = mediaPlayIcon;

function mediaCard(site: string, id: string): string {
  const info = (MEDIA[site] ?? (() => ({ embed: "", link: "", label: site || "media" })))(id);
  const data = [
    `data-embed="${esc(info.embed)}"`,
    `data-link="${esc(info.link)}"`,
    info.ratio ? `data-ratio="${info.ratio}"` : "",
    info.height ? `data-height="${info.height}"` : "",
  ].join(" ");
  return `<div class="bb-media" ${data}>
    <button type="button" class="bb-media-card">
      <span class="bb-media-icon">${PLAY_ICON}</span>
      <span class="bb-media-text">
        <span class="bb-media-label">Click to load embed</span>
        <span class="bb-media-source">${esc(info.label)}</span>
        <span class="bb-media-url">${esc(info.link || info.embed)}</span>
      </span>
    </button>
  </div>`;
}

function renderNodes(nodes: Node[]): string {
  return nodes.map(renderNode).join("");
}

function plainText(nodes: Node[]): string {
  // Flattened text of children (for URL hrefs, code, etc.).
  return nodes
    .map((n) => (n.type === "text" ? n.text : plainText(n.children)))
    .join("");
}

function renderNode(node: Node): string {
  if (node.type === "text") return node.raw ? esc(node.text) : renderText(node.text);
  const inner = () => renderNodes(node.children);
  const a = node.arg;
  switch (node.name) {
    case "b": return `<b>${inner()}</b>`;
    case "i": return `<i>${inner()}</i>`;
    case "u": return `<u>${inner()}</u>`;
    case "s": return `<s>${inner()}</s>`;
    case "color": return `<span style="color:${esc(a)}">${inner()}</span>`;
    case "font": return `<span style="font-family:'${esc(a)}'">${inner()}</span>`;
    case "size": return `<span style="font-size:${esc(sizePx(a))}">${inner()}</span>`;
    case "center": return `<div style="text-align:center">${inner()}</div>`;
    case "right": return `<div style="text-align:right">${inner()}</div>`;
    case "indent": {
      const lvl = Math.max(1, parseInt(a || "1", 10) || 1);
      return `<div style="margin-left:${lvl * 20}px">${inner()}</div>`;
    }
    case "heading": {
      const tag = a === "1" ? "h2" : a === "3" ? "h4" : "h3";
      return `<${tag} class="bb-heading">${inner()}</${tag}>`;
    }
    case "hr": return `<hr/>`;
    case "url": {
      const href = a || plainText(node.children);
      return `<a class="bb-link" href="${esc(href)}">${a ? inner() : esc(href)}</a>`;
    }
    case "email": {
      const addr = a || plainText(node.children);
      return `<a class="bb-link" href="mailto:${esc(addr)}">${a ? inner() : esc(addr)}</a>`;
    }
    case "user":
      return `<a class="bb-user" data-user-id="${esc(a)}">${inner()}</a>`;
    case "img": {
      const src = plainText(node.children).trim();
      return `<img class="bb-image" src="${esc(src)}" loading="lazy" alt=""/>`;
    }
    case "media": {
      const id = plainText(node.children).trim();
      return mediaCard(a || "", id);
    }
    case "list": {
      const tag = a === "1" ? "ol" : "ul";
      const items = node.children
        .filter((c) => c.type === "tag" && c.name === "*")
        .map((c) => `<li>${renderNodes((c as any).children)}</li>`)
        .join("");
      return `<${tag}>${items}</${tag}>`;
    }
    case "*": return `<li>${inner()}</li>`;
    case "quote": {
      const who = a ? a.split(",")[0].trim() : "";
      const cite = who ? `<div class="bb-quote-by">${esc(who)} said:</div>` : "";
      // De-rendered quote bodies include an outer line break that must not create padding.
      const body = inner().replace(/^(?:\s|<br\/?>)+/, "").replace(/(?:\s|<br\/?>)+$/, "");
      return `<blockquote class="bb-quote">${cite}<div class="bb-quote-body">${body}</div></blockquote>`;
    }
    case "spoiler": {
      const label = a ? `Spoiler: ${esc(a)}` : "Spoiler";
      return `<div class="bb-spoiler"><button type="button" class="bb-spoiler-toggle">${label}</button><div class="bb-spoiler-body" hidden>${inner()}</div></div>`;
    }
    case "code": {
      const lang = a && a !== "rich" ? `<div class="bb-code-lang">${esc(a)}</div>` : "";
      return `<div class="bb-code">${lang}<pre>${esc(plainText(node.children))}</pre></div>`;
    }
    case "icode": return `<code class="bb-icode">${esc(plainText(node.children))}</code>`;
    case "plain": return esc(plainText(node.children));
    default: return inner();
  }
}

function sizePx(a: string): string {
  // Already like "9px"/"26px" from the de-render; a bare number is points.
  return /px|em|%/.test(a) ? a : `${a}px`;
}

export function renderBBCode(src: string): string {
  const html = renderNodes(parse(src))
    .replace(/\n/g, "<br>");
  const tidied = html
    .replace(/(<\/(?:div|blockquote|ol|ul|li|pre|h2|h3|h4)>)<br>/g, "$1")
    .replace(/<br>(<(?:div|blockquote|ol|ul|hr|h2|h3|h4))/g, "$1")
    .replace(/(<hr\/?>)<br>/g, "$1");
  return resolveAssetMarkers(tidied);
}

const FILE_ICON = attachmentIcon;

export function renderAttachments(atts: Attachment[]): string {
  if (!atts.length) return "";
  const items = atts
    .map((a) => {
      const name = esc(a.name ?? "attachment");
      const file = esc(a.url);
      if (a.is_image && a.thumb_url) {
        return `<a class="bb-attach bb-attach--image" data-file="${file}" title="${name}"><img src="${esc(resolveAssetMarkers(a.thumb_url))}" alt="${name}" loading="lazy"/></a>`;
      }
      return `<a class="bb-attach bb-attach--file" data-file="${file}" title="${name}">
        <span class="bb-attach-icon">${FILE_ICON}</span>
        <span class="bb-attach-meta"><span class="bb-attach-name">${name}</span>${a.size ? `<span class="bb-attach-size">${esc(a.size)}</span>` : ""}</span>
      </a>`;
    })
    .join("");
  return `<div class="bb-attachments"><h4 class="bb-attachments-head">Attachments</h4><div class="bb-attachments-list">${items}</div></div>`;
}

function reactionIcon(t: ReactionType): string {
  const title = esc(t.name ?? "");
  if (t.w > 0 && t.image_url) {
    return `<span class="bb-reaction-icon" title="${title}" style="${spriteStyle(t.image_url, t.x, t.y, t.w, t.h, t.sized)}"></span>`;
  }
  return `<span class="bb-reaction-name">${title || "?"}</span>`;
}

function reactorSummary(info: ReactionInfo): string {
  const shown = info.reactors.slice(0, 3);
  if (!shown.length) {
    return `${info.total} reaction${info.total === 1 ? "" : "s"}`;
  }
  const others = info.total - shown.length;
  let text = shown.map(esc).join(", ");
  if (others > 0) text += ` and ${others} other${others === 1 ? "" : "s"}`;
  return text;
}

export function renderReactions(
  info: ReactionInfo | undefined,
  kind?: ReactionTarget,
  id?: number
): string {
  if (!info || info.total <= 0 || !info.types.length) return "";
  const icons = info.types.map(reactionIcon).join("");
  const clickable = kind && id;
  const cls = clickable ? "bb-reactions is-clickable" : "bb-reactions";
  const data = clickable
    ? ` data-react-kind="${kind}" data-react-id="${id}" title="View who reacted"`
    : "";
  const html = `<div class="${cls}"${data}>
    <span class="bb-reactions-icons">${icons}</span>
    <span class="bb-reactions-text">${reactorSummary(info)}</span>
  </div>`;
  return resolveAssetMarkers(html);
}

function reactionEntryHtml(e: ReactionEntry): string {
  const name = e.member_name ?? "Unknown";
  const fig = avatarImg(resolveAssetUrl(e.member_avatar_url), name, "avatar-s");
  const sprite =
    e.w > 0 && e.image_url
      ? `<span class="bb-reaction-icon" title="${esc(e.reaction_name ?? "")}" style="${spriteStyle(e.image_url, e.x, e.y, e.w, e.h, e.sized)}"></span>`
      : `<span class="bb-reaction-name">${esc(e.reaction_name ?? "?")}</span>`;
  const userCls = e.member_id ? "reaction-entry-user is-clickable" : "reaction-entry-user";
  const userData = e.member_id ? ` data-member-id="${e.member_id}" title="Open ${esc(name)}"` : "";
  return `
  <div class="reaction-entry">
    <div class="${userCls}"${userData}>${fig}<span class="reaction-entry-name">${esc(name)}</span></div>
    <div class="reaction-entry-meta">${sprite}<span class="reaction-entry-date">${fmtDate(e.reacted_at)}</span></div>
  </div>`;
}

// Capture-phase Escape handling preserves any modal beneath the reaction list.
export async function openReactionsModal(kind: ReactionTarget, id: number) {
  if (document.getElementById("reactions-modal")) return;
  const overlay = document.createElement("div");
  overlay.id = "reactions-modal";
  overlay.className = "modal-overlay";
  overlay.innerHTML = `
    <div class="modal-card panel" role="dialog" aria-modal="true">
      <div class="modal-head">
        <div class="modal-title">${icon("heart")} Reactions</div>
        <button class="topbar-iconbtn" id="reactions-close" title="Close">${icon("x")}</button>
      </div>
      <div class="modal-body" id="reactions-body"><div class="loading">Loading…</div></div>
    </div>`;
  document.body.appendChild(overlay);

  const onKey = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.stopImmediatePropagation();
      close();
    }
  };
  const close = () => {
    overlay.remove();
    window.removeEventListener("keydown", onKey, true);
  };
  overlay.addEventListener("click", (e) => {
    if (e.target === overlay) close();
  });
  overlay.querySelector("#reactions-close")!.addEventListener("click", close);
  window.addEventListener("keydown", onKey, true);

  const body = document.getElementById("reactions-body")!;
  let entries: ReactionEntry[];
  try {
    entries = await api.reactionList(kind, id);
  } catch (e) {
    body.innerHTML = `<div class="empty">${esc(String(e))}</div>`;
    return;
  }
  if (!body.isConnected) return;
  body.innerHTML = entries.length
    ? resolveAssetMarkers(entries.map(reactionEntryHtml).join(""))
    : `<div class="empty">No reactions archived.</div>`;

  body.querySelectorAll<HTMLElement>(".reaction-entry-user[data-member-id]").forEach((el) => {
    el.addEventListener("click", () => {
      const mid = Number(el.dataset.memberId);
      if (!mid) return;
      document.querySelectorAll(".modal-overlay").forEach((m) => m.remove());
      window.removeEventListener("keydown", onKey, true);
      gotoMember(mid);
    });
  });
}

export function wireBBCode(root: HTMLElement, onUser?: (id: number) => void) {
  root.querySelectorAll<HTMLElement>(".bb-attach[data-file]").forEach((el) => {
    el.addEventListener("click", (e) => {
      e.preventDefault();
      const file = el.dataset.file ?? "";
      if (file.startsWith("asset://local/") && archiveDir) {
        const rel = decodeURIComponent(file.slice("asset://local/".length));
        void openPath(`${archiveDir}\\${rel.replaceAll("/", "\\")}`).catch(() => {});
      } else if (file.startsWith("http")) {
        void openUrl(file).catch(() => {});
      }
    });
  });
  root.querySelectorAll<HTMLElement>(".bb-reactions.is-clickable[data-react-id]").forEach((el) => {
    el.addEventListener("click", () => {
      const kind = el.dataset.reactKind as ReactionTarget | undefined;
      const id = Number(el.dataset.reactId);
      if (kind && id) void openReactionsModal(kind, id);
    });
  });
  root.querySelectorAll<HTMLElement>(".bb-spoiler-toggle").forEach((btn) => {
    btn.addEventListener("click", () => {
      const body = btn.nextElementSibling as HTMLElement | null;
      if (body) body.toggleAttribute("hidden");
      btn.classList.toggle("is-open");
    });
  });
  root.querySelectorAll<HTMLElement>(".bb-media").forEach((card) => {
    const play = card.querySelector<HTMLButtonElement>(".bb-media-card");
    play?.addEventListener("click", () => {
      const embed = card.dataset.embed;
      const link = card.dataset.link;
      const ratio = card.dataset.ratio ? Number(card.dataset.ratio) : 0;
      const height = card.dataset.height ? Number(card.dataset.height) : 0;
      if (embed) {
        const iframe = `<iframe src="${esc(embed)}" allowfullscreen allow="autoplay; encrypted-media; fullscreen; picture-in-picture" loading="lazy"></iframe>`;
        const frame = ratio
          ? `<div class="bb-media-frame" style="padding-bottom:${(ratio * 100).toFixed(3)}%">${iframe}</div>`
          : `<div class="bb-media-frame bb-media-frame--fixed" style="height:${height || 420}px">${iframe}</div>`;
        card.innerHTML = frame;
        card.classList.add("is-loaded");
      } else if (link) {
        void openUrl(link).catch(() => {});
      }
    });
  });
  root.querySelectorAll<HTMLElement>(".bb-user[data-user-id]").forEach((el) => {
    el.addEventListener("click", (e) => {
      e.preventDefault();
      const id = Number(el.dataset.userId);
      if (id && onUser) onUser(id);
    });
  });
  root.querySelectorAll<HTMLAnchorElement>("a.bb-link").forEach((el) => {
    el.addEventListener("click", (e) => {
      e.preventDefault();
      const href = el.getAttribute("href") ?? "";
      if (href.startsWith("http") || href.startsWith("mailto:")) void openUrl(href).catch(() => {});
    });
  });
}
