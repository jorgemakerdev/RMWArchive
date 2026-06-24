import { open } from "@tauri-apps/plugin-dialog";
import { api } from "../api";
import { choiceHtml, choiceValue, wireChoices } from "../components/choice";
import { esc } from "../format";
import { icon } from "../icons";
import type { Settings } from "../types";

const POST_REACTION_OPTS = [
  { value: 0, label: "Don't crawl", desc: "Skip reaction lists entirely (fastest)." },
  { value: 1, label: "First post only", desc: "Only the opening post of each thread." },
  { value: 2, label: "Every post", desc: "All reacted posts (most thorough)." },
];
const PP_REACTION_OPTS = [
  { value: 0, label: "Don't crawl", desc: "Skip profile-post reactions entirely." },
  { value: 1, label: "Profile posts only", desc: "Reactions on profile posts, not their comments." },
  { value: 2, label: "Posts and comments", desc: "Reactions on profile posts and their comments." },
];

function sameSettings(a: Settings, b: Settings): boolean {
  return (Object.keys(a) as (keyof Settings)[]).every((k) => a[k] === b[k]);
}

export async function render(container: HTMLElement) {
  const s = await api.getSettings();
  let baseline = s;

  container.innerHTML = `
  <div class="view view-settings">
    <div class="panel settings-intro">
      <div class="panel-header-inline">${icon("bolt")} SETTINGS</div>
      <span class="hint">Configure RMW Archive to match your workflow. Changes apply to the next queued job.</span>
      <button class="btn btn-primary" id="st-save">${icon("check")} Save Settings</button>
      <span class="form-error" id="st-msg"></span>
    </div>

    <div class="settings-grid">
      <section class="panel">
        <div class="panel-header">${icon("hard-drive")} STORAGE &amp; PATHS</div>
        <div class="settings-body">
          <label class="field">
            <span>Archive location <i>(database stays in the app data folder; assets and raw HTML go here)</i></span>
            <div class="field-row">
              <input class="input" id="st-dir" value="${esc(s.archive_dir)}"/>
              <button class="btn" id="st-browse">Browse…</button>
              <button class="btn" id="st-open" title="Open in Explorer">${icon("external-link")}</button>
            </div>
          </label>
          <label class="checkbox"><input type="checkbox" id="st-raw" ${s.save_raw_html ? "checked" : ""}/>
            Keep raw HTML of every fetched page (recommended — preserves original formatting forever)</label>
        </div>
      </section>

      <section class="panel">
        <div class="panel-header">${icon("download")} DOWNLOAD BEHAVIOR</div>
        <div class="settings-body">
          <label class="field"><span>Delay between page requests (ms) — the forum asks crawlers for 10000</span>
            <input class="input input-num" id="st-pdelay" type="number" min="2000" step="500" value="${s.page_delay_ms}"/></label>
          <label class="field"><span>Delay between asset downloads (ms)</span>
            <input class="input input-num" id="st-adelay" type="number" min="500" step="50" value="${s.asset_delay_ms}"/></label>
          <label class="field"><span>Max retries per job</span>
            <input class="input input-num" id="st-retries" type="number" min="1" max="10" value="${s.max_retries}"/></label>
          <label class="field"><span>Member search-result pages to walk</span>
            <input class="input input-num" id="st-mpages" type="number" min="1" max="50" value="${s.member_content_pages}"/></label>
          <label class="choice-field"><span>Crawl post reactions <i>(who reacted, and with what)</i></span>
            ${choiceHtml("post-reactions", POST_REACTION_OPTS, s.post_reactions_mode)}</label>
          <label class="choice-field"><span>Crawl profile-post reactions</span>
            ${choiceHtml("pp-reactions", PP_REACTION_OPTS, s.profile_post_reactions_mode)}</label>
          <p class="hint">${icon("info")} Only reacted items are fetched, but each adds a page request (plus pagination on busy posts). Lower these to crawl faster.</p>
        </div>
      </section>

      <section class="panel">
        <div class="panel-header">${icon("users")} MEMBERS</div>
        <div class="settings-body">
          <label class="checkbox"><input type="checkbox" id="st-automembers" ${s.auto_archive_thread_members ? "checked" : ""}/>
            Automatically archive full profiles of members found in archived threads (deduplicated)</label>
          <p class="hint">${icon("info")} When off, members spotted in threads still appear in the Members list as
          discovered stubs (name + avatar) that you can archive manually.</p>
        </div>
      </section>

      <section class="panel">
        <div class="panel-header">${icon("image")} ASSETS</div>
        <div class="settings-body">
          <label class="checkbox"><input type="checkbox" id="st-avatars" ${s.download_avatars ? "checked" : ""}/> Download avatars</label>
          <label class="checkbox"><input type="checkbox" id="st-attach" ${s.download_attachments ? "checked" : ""}/> Download attachments &amp; forum-hosted images</label>
          <label class="checkbox"><input type="checkbox" id="st-external" ${s.download_external_images ? "checked" : ""}/> Download externally hosted images (third-party sites; may be slow or dead)</label>
        </div>
      </section>

      <section class="panel">
        <div class="panel-header">${icon("globe")} CRAWLER IDENTITY</div>
        <div class="settings-body">
          <label class="field"><span>Forum base URL</span>
            <input class="input" id="st-base" value="${esc(s.base_url)}"/></label>
          <label class="field"><span>User-Agent string (sent with every request — keep it honest)</span>
            <input class="input" id="st-ua" value="${esc(s.user_agent)}"/></label>
          <p class="hint">${icon("info")} The crawler runs a single connection, honors the configured delays,
          only fetches public pages, and never attempts to log in or bypass permissions.
          robots.txt of this forum disallows generic bots.</p>
        </div>
      </section>

      <section class="panel">
        <div class="panel-header">${icon("book-open")} VIEWER</div>
        <div class="settings-body">
          <label class="field"><span>Posts per page in the Viewer</span>
            <input class="input input-num" id="st-ppp" type="number" min="5" max="100" value="${s.viewer_posts_per_page}"/></label>
        </div>
      </section>
    </div>
  </div>`;

  wireChoices(container);

  const saveBtn = document.getElementById("st-save") as HTMLButtonElement;
  const msg = document.getElementById("st-msg")!;
  const val = (id: string) => (document.getElementById(id) as HTMLInputElement).value;
  const chk = (id: string) => (document.getElementById(id) as HTMLInputElement).checked;
  const setVal = (id: string, v: string) =>
    ((document.getElementById(id) as HTMLInputElement).value = v);

  const readForm = (): Settings => ({
    archive_dir: val("st-dir").trim(),
    base_url: val("st-base").trim(),
    user_agent: val("st-ua").trim(),
    page_delay_ms: Number(val("st-pdelay")) || 10000,
    asset_delay_ms: Number(val("st-adelay")) || 2500,
    max_retries: Number(val("st-retries")) || 3,
    download_avatars: chk("st-avatars"),
    download_attachments: chk("st-attach"),
    download_external_images: chk("st-external"),
    save_raw_html: chk("st-raw"),
    member_content_pages: Number(val("st-mpages")) || 5,
    viewer_posts_per_page: Number(val("st-ppp")) || 20,
    auto_archive_thread_members: chk("st-automembers"),
    post_reactions_mode: choiceValue(container, "post-reactions"),
    profile_post_reactions_mode: choiceValue(container, "pp-reactions"),
    onboarded: baseline.onboarded,
  });

  const updateDirty = () => {
    saveBtn.disabled = sameSettings(readForm(), baseline);
  };
  container.addEventListener("input", updateDirty);
  container.addEventListener("change", updateDirty);
  container.addEventListener("choicechange", updateDirty);
  updateDirty();

  document.getElementById("st-browse")!.addEventListener("click", async () => {
    const dir = await open({ directory: true, title: "Choose archive folder" });
    if (typeof dir === "string") {
      setVal("st-dir", dir);
      updateDirty(); // a programmatic value change doesn't fire "input"
    }
  });
  document.getElementById("st-open")!.addEventListener("click", async () => {
    const dir = val("st-dir").trim();
    if (!dir) return;
    try {
      await api.openFolder(dir);
    } catch (e) {
      msg.textContent = String(e);
      msg.className = "form-error";
    }
  });

  saveBtn.addEventListener("click", async () => {
    try {
      const saved = await api.setSettings(readForm());
      baseline = saved;
      msg.textContent = "Saved.";
      msg.className = "form-ok";
      // Reflect the clamped/normalized values the backend actually stored, so
      // the form matches the new baseline and Save goes inactive again.
      setVal("st-dir", saved.archive_dir);
      setVal("st-base", saved.base_url);
      setVal("st-ua", saved.user_agent);
      setVal("st-pdelay", String(saved.page_delay_ms));
      setVal("st-adelay", String(saved.asset_delay_ms));
      setVal("st-retries", String(saved.max_retries));
      setVal("st-mpages", String(saved.member_content_pages));
      setVal("st-ppp", String(saved.viewer_posts_per_page));
      updateDirty();
      window.setTimeout(() => (msg.textContent = ""), 2500);
    } catch (e) {
      msg.textContent = String(e);
      msg.className = "form-error";
    }
  });
}
