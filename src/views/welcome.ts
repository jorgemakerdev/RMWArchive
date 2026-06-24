import { openUrl } from "@tauri-apps/plugin-opener";
import { api } from "../api";
import { PigNerd } from "../components/pigNerd";
import { esc } from "../format";
import { icon } from "../icons";
import { LINKS } from "../links";
import { navigate } from "../main";
import type { Settings } from "../types";

const SCRIPT = [
  "Oink! Welcome to RMW Archive. I'm your little piggy guide.",
  "The RPG Maker Web forums are closing down. This app tucks them safely onto your computer so you can browse it all offline, forever.",
  "You can archive whole forums, single threads, or members. Whatever you fancy.",
  "I crawl politely, one page at a time, nice and slow, public pages only. No logins, no funny business.",
  "Everything I save lives in the Viewer: posts, members, reactions, attachments, the lot.",
  "First though… how hungry are you? Pick how much I should gobble up to begin:",
];

const CLOSING = "Brilliant choice. Let's dig in!";
const PLUG =
  "Oh, one more thing! I'll keep supporting RMW Archive for as long as folks are interested. Updates land on Discord first, and if you'd like to fuel the work, there's Ko-Fi. Thank you!";

interface Preset {
  id: string;
  name: string;
  tagline: string;
  blurb: string;
  icon: string;
  recommended?: boolean;
  settings: Partial<Settings>;
}

const PRESETS: Preset[] = [
  {
    id: "quick",
    name: "Quick Peek",
    tagline: "A light snack",
    blurb: "Posts, images and avatars — skips reaction lists and raw-HTML backups. Fast, and easy on disk.",
    icon: "eye",
    settings: {
      download_avatars: true,
      download_attachments: true,
      download_external_images: false,
      save_raw_html: false,
      auto_archive_thread_members: false,
      post_reactions_mode: 0,
      profile_post_reactions_mode: 0,
      member_content_pages: 3,
    },
  },
  {
    id: "deep",
    name: "Deep Dive",
    tagline: "A hearty meal",
    blurb: "Adds raw-HTML backups and headline reactions (each thread's first post). A solid, balanced archive.",
    icon: "book-open",
    recommended: true,
    settings: {
      download_avatars: true,
      download_attachments: true,
      download_external_images: false,
      save_raw_html: true,
      auto_archive_thread_members: false,
      post_reactions_mode: 1,
      profile_post_reactions_mode: 1,
      member_content_pages: 5,
    },
  },
  {
    id: "whole",
    name: "Whole Hog",
    tagline: "The full feast",
    blurb: "Every reaction and comment, external images, and auto-archived members. The works — slowest and biggest, but complete.",
    icon: "database",
    settings: {
      download_avatars: true,
      download_attachments: true,
      download_external_images: true,
      save_raw_html: true,
      auto_archive_thread_members: true,
      post_reactions_mode: 2,
      profile_post_reactions_mode: 2,
      member_content_pages: 10,
    },
  },
];

type Phase = "intro" | "presets" | "closing";

export function showWelcome() {
  if (document.getElementById("welcome")) return;

  const overlay = document.createElement("div");
  overlay.id = "welcome";
  overlay.className = "welcome";
  overlay.innerHTML = `
    <div class="welcome-inner">
      <div class="welcome-stage">
        <div class="welcome-pigwrap">
          <div class="welcome-bubble" id="welcome-bubble" hidden>
            <span class="welcome-bubble-text" id="welcome-text"></span><span class="welcome-cursor" id="welcome-cursor"></span>
          </div>
          <div class="welcome-pig" id="welcome-pig"></div>
        </div>
      </div>

      <div class="welcome-presets" id="welcome-presets" hidden>
        <div class="welcome-presets-head">Choose an archiving preset <span>— you can fine-tune everything later in Settings</span></div>
        <div class="welcome-cards">
          ${PRESETS.map(presetCard).join("")}
        </div>
      </div>

      <div class="welcome-skip" id="welcome-skip">${icon("chevron-right")} click anywhere to continue</div>
    </div>`;
  const app = document.getElementById("app") ?? document.body;
  app.appendChild(overlay);

  const bubble = overlay.querySelector<HTMLElement>("#welcome-bubble")!;
  const textEl = overlay.querySelector<HTMLElement>("#welcome-text")!;
  const cursor = overlay.querySelector<HTMLElement>("#welcome-cursor")!;
  const presetsEl = overlay.querySelector<HTMLElement>("#welcome-presets")!;
  const skipEl = overlay.querySelector<HTMLElement>("#welcome-skip")!;

  const pig = new PigNerd(overlay.querySelector<HTMLElement>("#welcome-pig")!, 4);
  pig.start();

  let phase: Phase = "intro";
  let line = 0;
  let typing = false;
  let chars: string[] = [];
  let shown = 0;
  let charTimer = 0;
  let lineDone: (() => void) | null = null;

  const clearTimer = () => window.clearTimeout(charTimer);

  function charDelay(ch: string): number {
    if (".!?".includes(ch)) return 170;
    if (",;:…".includes(ch)) return 85;
    return 12 + Math.random() * 14;
  }

  function typeLine(text: string) {
    bubble.hidden = false;
    chars = Array.from(text);
    shown = 0;
    textEl.textContent = "";
    typing = true;
    cursor.hidden = false;
    skipEl.classList.remove("is-ready");
    pig.startTalk();
    const tick = () => {
      if (!overlay.isConnected) return;
      textEl.textContent = chars.slice(0, ++shown).join("");
      if (shown < chars.length) {
        charTimer = window.setTimeout(tick, charDelay(chars[shown - 1]));
      } else {
        endLine();
      }
    };
    tick();
  }

  function endLine() {
    clearTimer();
    typing = false;
    textEl.textContent = chars.join("");
    pig.stopTalk();
    skipEl.classList.toggle("is-ready", phase === "intro");
    if (lineDone) {
      const done = lineDone;
      lineDone = null;
      done();
    }
  }

  function advance() {
    if (phase !== "intro") return;
    if (typing) {
      clearTimer();
      shown = chars.length;
      endLine();
      return;
    }
    line += 1;
    if (line < SCRIPT.length) {
      typeLine(SCRIPT[line]);
    } else {
      revealPresets();
    }
  }

  function revealPresets() {
    phase = "presets";
    cursor.hidden = true;
    skipEl.innerHTML = `${icon("chevron-right")} pick a preset to start`;
    skipEl.classList.remove("is-ready");
    presetsEl.hidden = false;
    requestAnimationFrame(() => {
      overlay.classList.add("show-presets");
      presetsEl.classList.add("is-in");
    });
  }

  async function choose(preset: Preset, card: HTMLElement) {
    if (phase === "closing") return;
    phase = "closing";
    presetsEl.classList.add("is-chosen");
    card.classList.add("is-picked");

    try {
      const current = await api.getSettings();
      await api.setSettings({ ...current, ...preset.settings, onboarded: true });
      await api.discoverRoot();
    } catch {
      /* Onboarding remains available when settings persistence fails. */
    }
    if (!overlay.isConnected) return;

    bubble.hidden = false;
    skipEl.hidden = true;
    lineDone = () => window.setTimeout(showPlug, 1300);
    typeLine(CLOSING);
  }

  function showPlug() {
    if (!overlay.isConnected) return;
    bubble.classList.add("welcome-bubble--plug");

    const extra = document.createElement("div");
    extra.className = "welcome-plug-extra";
    extra.innerHTML = `
      <div class="welcome-plug-links">
        <a class="welcome-plug-link" data-href="${esc(LINKS.discord)}" title="Join the Discord">${icon("discord")}<span>Discord</span></a>
        <a class="welcome-plug-link" data-href="${esc(LINKS.kofi)}" title="Support on Ko-Fi">${icon("kofi")}<span>Ko-Fi</span></a>
      </div>
      <button type="button" class="btn btn-primary welcome-enter" id="welcome-enter">${icon("book-open")} Enter the archive</button>`;
    bubble.appendChild(extra);

    extra.querySelectorAll<HTMLElement>(".welcome-plug-link[data-href]").forEach((a) => {
      a.addEventListener("click", (e) => {
        e.stopPropagation();
        const href = a.dataset.href;
        if (href) void openUrl(href).catch(() => {});
      });
    });
    extra.querySelector<HTMLElement>("#welcome-enter")?.addEventListener("click", (e) => {
      e.stopPropagation();
      finish();
    });

    lineDone = () => {
      cursor.hidden = true;
      extra.classList.add("is-in");
    };
    typeLine(PLUG);
  }

  function finish() {
    overlay.classList.add("is-out");
    window.setTimeout(() => {
      pig.destroy();
      overlay.remove();
      navigate("home");
    }, 260);
  }

  // Preset clicks do not bubble into dialogue advancement.
  overlay.addEventListener("click", advance);
  overlay.querySelectorAll<HTMLElement>(".welcome-card").forEach((card) => {
    card.addEventListener("click", (e) => {
      e.stopPropagation();
      const preset = PRESETS.find((p) => p.id === card.dataset.preset);
      if (preset) void choose(preset, card);
    });
  });

  typeLine(SCRIPT[0]);
}

function presetCard(p: Preset): string {
  return `
    <button type="button" class="welcome-card" data-preset="${p.id}">
      ${p.recommended ? `<span class="welcome-card-badge">Recommended</span>` : ""}
      <span class="welcome-card-icon">${icon(p.icon)}</span>
      <span class="welcome-card-name">${esc(p.name)}</span>
      <span class="welcome-card-tag">${esc(p.tagline)}</span>
      <span class="welcome-card-blurb">${esc(p.blurb)}</span>
    </button>`;
}
