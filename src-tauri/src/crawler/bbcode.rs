//! Reconstructs BBCode from XenForo `bbWrapper` HTML and collects referenced assets.
//! Selectors were derived from the reference post in `references/post-1125073.bbcode`.
//!
//! - Content line breaks are always `<br>`; literal newlines/tabs in text nodes
//!   are HTML pretty-printing and are stripped.
//! - Tags XenForo renders but this site disables (ISPOILER, TABLE, GALLERY)
//!   appear as literal text and round-trip unchanged.

use ego_tree::NodeRef;
use scraper::node::Node;
use scraper::{ElementRef, Html, Selector};
use std::sync::OnceLock;

macro_rules! sel {
    ($name:ident, $sel:expr) => {
        fn $name() -> &'static Selector {
            static S: OnceLock<Selector> = OnceLock::new();
            S.get_or_init(|| Selector::parse($sel).expect("valid selector"))
        }
    };
}

sel!(sel_code_pre, "pre.bbCodeCode");
sel!(sel_code_title, ".bbCodeBlock-title");
sel!(sel_quote_expand, ".bbCodeBlock-expandContent");
sel!(sel_quote_content, ".bbCodeBlock-content");
sel!(sel_spoiler_title, ".bbCodeSpoiler-button-title");
sel!(sel_spoiler_content, ".bbCodeSpoiler-content .bbCodeBlock-content");
sel!(sel_iframe_spec, "[data-s9e-mediaembed-iframe]");
sel!(sel_inner_img, "img");

#[derive(Debug, Clone)]
pub struct FoundSmilie {
    pub shortname: String,
    pub name: String,
    /// `smilie--spriteN` index when the image comes from the CSS sprite map.
    pub sprite: Option<u32>,
    /// Direct `<img src>` for smilies that aren't sprites.
    pub src: Option<String>,
}

#[derive(Debug, Clone)]
pub struct FoundAttach {
    pub id: i64,
    pub url: String,
    pub alt: String,
}

#[derive(Debug, Default)]
pub struct DeRendered {
    pub bbcode: String,
    pub smilies: Vec<FoundSmilie>,
    pub attachments: Vec<FoundAttach>,
    pub asset_urls: Vec<(String, String)>,
}

#[derive(Default)]
struct Ctx {
    out: String,
    smilies: Vec<FoundSmilie>,
    attachments: Vec<FoundAttach>,
    asset_urls: Vec<(String, String)>,
}

pub fn de_render(inner_html: &str) -> DeRendered {
    let doc = Html::parse_fragment(inner_html);
    let mut ctx = Ctx::default();
    // parse_fragment puts the fragment under a synthetic <html> root element.
    render_children(*doc.root_element(), &mut ctx);
    DeRendered {
        bbcode: post_process(&ctx.out),
        smilies: ctx.smilies,
        attachments: ctx.attachments,
        asset_urls: ctx.asset_urls,
    }
}

fn post_process(s: &str) -> String {
    // Trim trailing spaces per line and collapse 3+ blank lines to one blank.
    let mut result: Vec<String> = Vec::new();
    let mut blanks = 0;
    for line in s.lines() {
        let l = line.trim_end().to_string();
        if l.is_empty() {
            blanks += 1;
            if blanks <= 1 {
                result.push(l);
            }
        } else {
            blanks = 0;
            result.push(l);
        }
    }
    result.join("\n").trim().to_string()
}

fn render_children(node: NodeRef<Node>, ctx: &mut Ctx) {
    for child in node.children() {
        render_node(child, ctx);
    }
}

fn render_node(node: NodeRef<Node>, ctx: &mut Ctx) {
    match node.value() {
        Node::Text(t) => emit_text(t, &mut ctx.out),
        Node::Element(_) => {
            if let Some(el) = ElementRef::wrap(node) {
                render_element(el, ctx);
            }
        }
        _ => {}
    }
}

fn emit_text(text: &str, out: &mut String) {
    if text.chars().all(char::is_whitespace) {
        // All-whitespace: a newline means HTML formatting (skip); a bare space
        // is a meaningful gap between inline elements.
        if !text.contains('\n') && !text.is_empty() {
            out.push(' ');
        }
        return;
    }
    for c in text.chars() {
        if !matches!(c, '\n' | '\r' | '\t' | '\u{200b}') {
            out.push(c);
        }
    }
}

fn inner(el: ElementRef, ctx: &mut Ctx) -> String {
    let saved = std::mem::take(&mut ctx.out);
    render_children(*el, ctx);
    std::mem::replace(&mut ctx.out, saved)
}

fn render_element(el: ElementRef, ctx: &mut Ctx) {
    match el.value().name() {
        // Non-content elements XenForo injects (e.g. lightbox phrase JSON).
        "script" | "style" | "noscript" | "template" => {}
        "br" => ctx.out.push('\n'),
        "b" | "strong" => wrap(el, ctx, "[B]", "[/B]"),
        "i" | "em" => wrap(el, ctx, "[I]", "[/I]"),
        "u" => wrap(el, ctx, "[U]", "[/U]"),
        "s" | "del" | "strike" => wrap(el, ctx, "[S]", "[/S]"),
        "h2" => {
            let i = inner(el, ctx).trim().to_string();
            block(ctx, &format!("[HEADING=1]{i}[/HEADING]"));
        }
        "h3" => {
            let i = inner(el, ctx).trim().to_string();
            block(ctx, &format!("[HEADING=2]{i}[/HEADING]"));
        }
        "h4" => {
            let i = inner(el, ctx).trim().to_string();
            block(ctx, &format!("[HEADING=3]{i}[/HEADING]"));
        }
        "hr" => block(ctx, "[HR][/HR]"),
        "ol" => render_list(el, ctx, true),
        "ul" => render_list(el, ctx, false),
        "li" => {
            ctx.out.push_str("[*]");
            let i = inner(el, ctx).trim().to_string();
            ctx.out.push_str(&i);
        }
        "span" => render_span(el, ctx),
        "div" => render_div(el, ctx),
        "a" => render_anchor(el, ctx),
        "img" => render_img(el, ctx),
        "code" if has_class(el, "bbCodeInline") => {
            ctx.out.push_str("[ICODE]");
            ctx.out.push_str(&el.text().collect::<String>());
            ctx.out.push_str("[/ICODE]");
        }
        "blockquote" => render_quote(el, ctx),
        _ => render_children(*el, ctx),
    }
}

fn wrap(el: ElementRef, ctx: &mut Ctx, open: &str, close: &str) {
    let i = inner(el, ctx);
    ctx.out.push_str(open);
    ctx.out.push_str(&i);
    ctx.out.push_str(close);
}

fn block(ctx: &mut Ctx, body: &str) {
    if !ctx.out.is_empty() && !ctx.out.ends_with('\n') {
        ctx.out.push('\n');
    }
    ctx.out.push_str(body);
    ctx.out.push('\n');
}

fn render_span(el: ElementRef, ctx: &mut Ctx) {
    if el.value().attr("data-s9e-mediaembed").is_some() {
        render_media(el, ctx);
        return;
    }
    if let Some(color) = style_prop(el, "color") {
        wrap(el, ctx, &format!("[COLOR={color}]"), "[/COLOR]");
    } else if let Some(font) = style_prop(el, "font-family") {
        let font = font.trim_matches(['\'', '"']).to_string();
        wrap(el, ctx, &format!("[FONT={font}]"), "[/FONT]");
    } else if let Some(size) = style_prop(el, "font-size") {
        wrap(el, ctx, &format!("[SIZE={size}]"), "[/SIZE]");
    } else {
        render_children(*el, ctx);
    }
}

fn render_div(el: ElementRef, ctx: &mut Ctx) {
    if has_class(el, "bbImageWrapper") {
        render_image_wrapper(el, ctx);
    } else if has_class(el, "bbCodeBlock--code") {
        render_code(el, ctx);
    } else if has_class(el, "bbCodeBlock--unfurl") {
        if let Some(url) = el.value().attr("data-url") {
            block(ctx, &format!("[URL unfurl=\"true\"]{url}[/URL]"));
        }
    } else if has_class(el, "bbCodeSpoiler") {
        render_spoiler(el, ctx);
    } else if has_class(el, "bbMediaJustifier") {
        render_media_justifier(el, ctx);
    } else if let Some(align) = style_prop(el, "text-align") {
        let tag = match align.as_str() {
            "center" => Some(("[CENTER]", "[/CENTER]")),
            "right" => Some(("[RIGHT]", "[/RIGHT]")),
            _ => None,
        };
        if let Some((o, c)) = tag {
            let i = inner(el, ctx).trim().to_string();
            block(ctx, &format!("{o}{i}{c}"));
        } else {
            render_children(*el, ctx);
        }
    } else if let Some(ml) = style_prop(el, "margin-left") {
        let level = ml.trim_end_matches("px").parse::<i64>().unwrap_or(20) / 20;
        let open = if level <= 1 {
            "[INDENT]".to_string()
        } else {
            format!("[INDENT={level}]")
        };
        let i = inner(el, ctx).trim().to_string();
        block(ctx, &format!("{open}{i}[/INDENT]"));
    } else {
        // Unrecognized div is block-level: keep it on its own line.
        if !ctx.out.is_empty() && !ctx.out.ends_with('\n') {
            ctx.out.push('\n');
        }
        render_children(*el, ctx);
        if !ctx.out.ends_with('\n') {
            ctx.out.push('\n');
        }
    }
}

fn render_list(el: ElementRef, ctx: &mut Ctx, ordered: bool) {
    if !ctx.out.is_empty() && !ctx.out.ends_with('\n') {
        ctx.out.push('\n');
    }
    ctx.out.push_str(if ordered { "[LIST=1]\n" } else { "[LIST]\n" });
    for li in el.children().filter_map(ElementRef::wrap) {
        if li.value().name() == "li" {
            let i = inner(li, ctx).trim().to_string();
            ctx.out.push_str("[*]");
            ctx.out.push_str(&i);
            ctx.out.push('\n');
        }
    }
    ctx.out.push_str("[/LIST]\n");
}

fn render_anchor(el: ElementRef, ctx: &mut Ctx) {
    let href = el.value().attr("href").unwrap_or_default();
    if has_class(el, "js-lbImage") {
        if let Some(img) = el.select(sel_inner_img()).next() {
            emit_attach(ctx, href, img.value().attr("alt"), false);
            return;
        }
    }
    let text = inner(el, ctx);
    if has_class(el, "username") {
        if let Some(uid) = el.value().attr("data-user-id") {
            ctx.out.push_str(&format!("[USER={uid}]{}[/USER]", text.trim()));
            return;
        }
    }
    if let Some(addr) = href.strip_prefix("mailto:") {
        if text.trim() == addr {
            ctx.out.push_str(&format!("[EMAIL]{addr}[/EMAIL]"));
        } else {
            ctx.out.push_str(&format!("[EMAIL='{addr}']{}[/EMAIL]", text.trim()));
        }
        return;
    }
    if text.trim() == href {
        ctx.out.push_str(&format!("[URL]{href}[/URL]"));
    } else {
        ctx.out.push_str(&format!("[URL='{href}']{}[/URL]", text.trim()));
    }
}

fn render_img(el: ElementRef, ctx: &mut Ctx) {
    if has_class(el, "smilie") {
        let shortname = el
            .value()
            .attr("data-shortname")
            .or_else(|| el.value().attr("alt"))
            .unwrap_or_default()
            .to_string();
        ctx.out.push_str(&shortname);
        // title is "Name    :shortname:"; strip the shortname to get the name.
        let title = el.value().attr("title").unwrap_or_default().trim();
        let name = title
            .strip_suffix(shortname.as_str())
            .unwrap_or(title)
            .trim()
            .to_string();
        let name = if name.is_empty() { shortname.clone() } else { name };
        let sprite = el
            .value()
            .classes()
            .find_map(|c| c.strip_prefix("smilie--sprite").and_then(|n| n.parse::<u32>().ok()));
        let src = if sprite.is_none() {
            el.value().attr("src").map(|s| s.to_string())
        } else {
            None
        };
        ctx.smilies.push(FoundSmilie {
            shortname,
            name,
            sprite,
            src,
        });
        return;
    }
    if let Some(src) = el.value().attr("src") {
        if has_class(el, "bbImage") {
            ctx.out.push_str(&format!("[IMG]{src}[/IMG]"));
            ctx.asset_urls.push((src.to_string(), img_kind(src)));
        }
    }
}

fn render_image_wrapper(el: ElementRef, ctx: &mut Ctx) {
    let src = el
        .value()
        .attr("data-src")
        .or_else(|| el.select(sel_inner_img()).next().and_then(|i| i.value().attr("src")))
        .unwrap_or_default()
        .to_string();
    if src.contains("/attachments/") {
        let alt = el
            .select(sel_inner_img())
            .next()
            .and_then(|i| i.value().attr("alt"));
        emit_attach(ctx, &src, alt, true);
    } else {
        ctx.out.push_str(&format!("[IMG]{src}[/IMG]"));
        ctx.asset_urls.push((src.clone(), img_kind(&src)));
    }
}

fn img_kind(url: &str) -> String {
    if url.contains("/attachments/") || url.contains("/data/") {
        "attachment".to_string()
    } else {
        "external".to_string()
    }
}

/// `[ATTACH alt="…"]id[/ATTACH]`, with `type="full"` for the inline wrapper form.
fn emit_attach(ctx: &mut Ctx, url: &str, alt: Option<&str>, full: bool) {
    let id = attach_id(url).unwrap_or_default();
    let alt = alt.unwrap_or_default();
    let mut attrs = String::new();
    if full {
        attrs.push_str(" type=\"full\"");
    }
    if !alt.is_empty() {
        attrs.push_str(&format!(" alt=\"{alt}\""));
    }
    ctx.out.push_str(&format!("[ATTACH{attrs}]{id}[/ATTACH]"));
    if id != 0 {
        ctx.attachments.push(FoundAttach {
            id,
            url: url.to_string(),
            alt: alt.to_string(),
        });
        ctx.asset_urls.push((url.to_string(), "attachment".to_string()));
    }
}

fn attach_id(url: &str) -> Option<i64> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"\.(\d+)/?$").unwrap())
        .captures(url.trim_end_matches('/'))
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse().ok())
}

fn render_code(el: ElementRef, ctx: &mut Ctx) {
    let lang = el
        .select(sel_code_pre())
        .next()
        .and_then(|p| p.value().attr("data-lang"))
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty());
    let lang = lang.or_else(|| {
        let title = el.select(sel_code_title()).next().map(|t| text_trim(t));
        match title.as_deref() {
            Some("Rich (BB code):") => Some("rich".to_string()),
            _ => None,
        }
    });
    let code = el
        .select(sel_code_pre())
        .next()
        .map(|p| p.text().collect::<String>())
        .unwrap_or_default();
    let open = match lang {
        Some(l) => format!("[CODE={l}]"),
        None => "[CODE]".to_string(),
    };
    block(ctx, &format!("{open}{code}[/CODE]"));
}

fn render_quote(el: ElementRef, ctx: &mut Ctx) {
    let name = el.value().attr("data-quote").unwrap_or_default();
    let source = el.value().attr("data-source").unwrap_or_default();
    let attrs = el.value().attr("data-attributes").unwrap_or_default();
    let mut parts: Vec<&str> = Vec::new();
    if !name.is_empty() {
        parts.push(name);
    }
    if !source.is_empty() {
        parts.push(source);
    }
    if !attrs.is_empty() {
        parts.push(attrs);
    }
    // Prefer the inner expand-content (the quoted text) over the outer
    // container, which also holds the "Click to expand…" affordance.
    let body_el = el
        .select(sel_quote_expand())
        .next()
        .or_else(|| el.select(sel_quote_content()).next());
    let body = body_el.map(|e| inner(e, ctx)).unwrap_or_default();
    let header = if parts.is_empty() {
        "[QUOTE]".to_string()
    } else {
        format!("[QUOTE=\"{}\"]", parts.join(", "))
    };
    block(ctx, &format!("{header}\n{}\n[/QUOTE]", body.trim()));
}

fn render_spoiler(el: ElementRef, ctx: &mut Ctx) {
    let title = el.select(sel_spoiler_title()).next().map(|t| text_trim(t));
    let body_el = el.select(sel_spoiler_content()).next();
    let body = body_el.map(|e| inner(e, ctx)).unwrap_or_default();
    let open = match title {
        Some(t) if !t.is_empty() => format!("[SPOILER={t}]"),
        _ => "[SPOILER]".to_string(),
    };
    block(ctx, &format!("{open}{}[/SPOILER]", body.trim()));
}

fn render_media(el: ElementRef, ctx: &mut Ctx) {
    let site = el.value().attr("data-s9e-mediaembed").unwrap_or_default();
    let src = media_iframe_src(el).unwrap_or_default();
    let id = media_id(site, &src).unwrap_or(src);
    block(ctx, &format!("[MEDIA={site}]{id}[/MEDIA]"));
}

fn render_media_justifier(el: ElementRef, ctx: &mut Ctx) {
    let site = el.value().attr("data-media-site-id").unwrap_or_default();
    let key = el.value().attr("data-media-key").unwrap_or_default();
    block(ctx, &format!("[MEDIA={site}]{key}[/MEDIA]"));
}

fn media_iframe_src(el: ElementRef) -> Option<String> {
    let spec = el
        .value()
        .attr("data-s9e-mediaembed-iframe")
        .map(|s| s.to_string())
        .or_else(|| {
            el.select(sel_iframe_spec())
                .next()
                .and_then(|s| s.value().attr("data-s9e-mediaembed-iframe").map(|x| x.to_string()))
        })?;
    let arr: Vec<String> = serde_json::from_str(&spec).ok()?;
    let pos = arr.iter().position(|k| k == "src")?;
    arr.get(pos + 1).cloned()
}

fn media_id(site: &str, src: &str) -> Option<String> {
    let src = src.trim();
    match site {
        "youtube" => {
            let after = src.rsplit("/embed/").next()?;
            let (id, query) = match after.split_once('?') {
                Some((id, q)) => (id, Some(q)),
                None => (after, None),
            };
            let start = query.and_then(|q| q.split('&').find_map(|p| p.strip_prefix("start=")));
            Some(match start {
                Some(n) => format!("{id}:{n}"),
                None => id.to_string(),
            })
        }
        "googledrive" => src
            .split("/file/d/")
            .nth(1)
            .and_then(|s| s.split('/').next())
            .map(|s| s.to_string()),
        "steamstore" => src.rsplit('/').next().map(|s| s.to_string()),
        _ => {
            let path = src.split(['?', '#']).next().unwrap_or(src);
            path.trim_end_matches('/')
                .rsplit('/')
                .find(|s| !s.is_empty())
                .map(|s| s.to_string())
        }
    }
}

fn has_class(el: ElementRef, class: &str) -> bool {
    el.value().classes().any(|c| c == class)
}

fn style_prop(el: ElementRef, prop: &str) -> Option<String> {
    let style = el.value().attr("style")?;
    for decl in style.split(';') {
        let mut it = decl.splitn(2, ':');
        let key = it.next()?.trim();
        if key.eq_ignore_ascii_case(prop) {
            let val = it.next()?.trim();
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

fn text_trim(el: ElementRef) -> String {
    el.text().collect::<String>().trim().to_string()
}

#[derive(Debug, Clone)]
pub struct Sprite {
    pub url: String,
    pub x: i64,
    pub y: i64,
    pub w: i64,
    pub h: i64,
    pub sized: bool,
}

/// Parses sprite rules matched by `re` — whose capture groups are (index,
/// width, height, url, x, y, optional `;background-size:100%`) — into
/// `(index, Sprite)` pairs. Shared by the smilie and reaction parsers below,
/// which differ only in their CSS selector and key type.
fn parse_sprites(re: &regex::Regex, css: &str) -> Vec<(i64, Sprite)> {
    re.captures_iter(css)
        .map(|c| {
            (
                c[1].parse().unwrap_or(0),
                Sprite {
                    w: c[2].parse().unwrap_or(0),
                    h: c[3].parse().unwrap_or(0),
                    url: c[4].to_string(),
                    x: c[5].parse().unwrap_or(0),
                    y: c[6].parse().unwrap_or(0),
                    sized: c.get(7).is_some(),
                },
            )
        })
        .collect()
}

pub fn parse_smilie_sprites(css: &str) -> std::collections::HashMap<u32, Sprite> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(
            r"\.smilie--sprite(\d+)\{width:(\d+)px;height:(\d+)px;background:url\('([^']+)'\)\s*no-repeat\s*(-?\d+)px\s*(-?\d+)px(;background-size:100%)?\}",
        )
        .unwrap()
    });
    parse_sprites(re, css)
        .into_iter()
        .map(|(n, sp)| (n as u32, sp))
        .collect()
}

pub fn parse_reaction_sprites(css: &str) -> std::collections::HashMap<i64, Sprite> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(
            r"\.reaction--small\.reaction--(\d+)\s+\.reaction-sprite\{width:(\d+)px;height:(\d+)px;background:url\('([^']+)'\)\s*no-repeat\s*(-?\d+)px\s*(-?\d+)px(;background-size:100%)?\}",
        )
        .unwrap()
    });
    parse_sprites(re, css).into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_reaction_sprites() {
        let css = ".reaction--small.reaction--2 .reaction-sprite{width:16px;height:16px;background:url('styles/default/xenforo/reactions/emojione/sprite_sheet_emojione.png') no-repeat 0px -16px;background-size:100%}";
        let map = parse_reaction_sprites(css);
        let sp = map.get(&2).expect("reaction 2 sprite");
        assert_eq!((sp.w, sp.h, sp.x, sp.y, sp.sized), (16, 16, 0, -16, true));
        assert!(sp.url.ends_with("sprite_sheet_emojione.png"));
    }

    #[test]
    fn round_trips_reference_post() {
        let Ok(dir) = std::env::var("RMW_FIXTURES") else {
            return;
        };
        let Ok(html) = std::fs::read_to_string(std::path::Path::new(&dir).join("post.html")) else {
            return;
        };
        let doc = Html::parse_document(&html);
        let sel = Selector::parse("article[data-content=\"post-1125073\"] .bbWrapper").unwrap();
        let bb = doc.select(&sel).next().expect("reference bbWrapper present");
        let result = de_render(&bb.inner_html());
        let out = &result.bbcode;
        if std::env::var("RMW_DUMP").is_ok() {
            let _ = std::fs::write(std::path::Path::new(&dir).join("post-generated.bbcode"), out);
        }

        let expected = [
            "[HR][/HR]",
            "[HEADING=2]Text[/HEADING]",
            "This is [B]bold[/B] text.",
            "[COLOR=red]red[/COLOR]",
            "[COLOR=#0000cc]blue[/COLOR]",
            "[FONT=Courier New]Courier New[/FONT]",
            "[SIZE=9px]small[/SIZE]",
            "[B][I][U][S]messy[/S][/U][/I][/B]",
            "[FONT=Times New Roman][SIZE=9px][COLOR=rgb(235, 107, 86)]another messy[/COLOR][/SIZE][/FONT]",
            "[URL]https://www.example.com[/URL]",
            "[EMAIL]example@example.com[/EMAIL]",
            "[URL='https://www.example.com']Go to example.com[/URL]",
            "[USER=153822]JorgeMaker[/USER]",
            "[CODE]This is the code block for \"General Code\"[/CODE]",
            "[CODE=rich]This is the the code block for \"Rich (BB code)\"[/CODE]",
            "[CODE=javascript]This is the code block for \"Javascript\"[/CODE]",
            "[IMG]https://imgur.com/rBeusNs.gif[/IMG]",
            "[LIST=1]",
            "[*]Item 1",
            "[INDENT]Item 1[/INDENT]",
            "[INDENT=2]Item 4[/INDENT]",
            "[INDENT=3]Item 6[/INDENT]",
            "[CENTER]Center-aligned[/CENTER]",
            "[RIGHT]Right-aligned[/RIGHT]",
            "[QUOTE=\"JorgeMaker\"]",
            "[QUOTE=\"JorgeMaker, post: 1125073, member: 153822\"]",
            "[SPOILER]Simple spoiler[/SPOILER]",
            "[SPOILER=Spoiler Title]Spoiler with a title[/SPOILER]",
            "[SPOILER=Spoilers can contain bbcode inside!]",
            "[MEDIA=youtube]priOruCUx_A[/MEDIA]",
            "[MEDIA=googledrive]1w5mH7SLMBrglSSmW_xmNl97X0KoOf3Ix[/MEDIA]",
            "[URL unfurl=\"true\"]https://github.com/comuns-rpgmaker/Dragon-Engine[/URL]",
            "[ICODE]are a convenient way[/ICODE]",
            "[ICODE]is [COLOR=red]also[/COLOR] [U]supported[/U][/ICODE]",
            "[HEADING=1]Major heading[/HEADING]",
            "[HEADING=3]Subheading[/HEADING]",
            "[ATTACH alt=\"rpgmaker-282x39.png\"]368010[/ATTACH]",
            "[ATTACH type=\"full\" alt=\"rpgmaker-282x39.png\"]368010[/ATTACH]",
            "[MEDIA=youtube]po2XkfzXc_Y:1[/MEDIA]",
            "[MEDIA=twit_x]2040347078841286887[/MEDIA]",
            "[MEDIA=steamstore]2151370[/MEDIA]",
        ];
        let missing: Vec<&str> = expected.iter().copied().filter(|e| !out.contains(e)).collect();
        if !missing.is_empty() {
            eprintln!("===== Generated output =====\n{out}\n============================");
            panic!("missing {} fragment(s):\n{}", missing.len(), missing.join("\n"));
        }
        assert!(!out.contains("lightbox_close"), "script content leaked");

        assert!(result.smilies.len() > 100, "smilies: {}", result.smilies.len());
        let smile = result.smilies.iter().find(|s| s.shortname == ":smile:").expect(":smile:");
        assert_eq!(smile.name, "Smile");
        assert!(smile.sprite.is_some());
        let lzs = result.smilies.iter().find(|s| s.shortname == ":LZSsmile:").expect(":LZSsmile:");
        assert!(lzs.src.is_some(), "sharm smilie has a direct src");
        assert!(result.attachments.iter().any(|a| a.id == 368010));
    }

    #[test]
    fn parses_sprite_css() {
        let css = ".smilie--sprite1{width:22px;height:22px;background:url('styles/x/sprite_sheet_emojione.png') no-repeat 0px -176px;background-size:100%}";
        let map = parse_smilie_sprites(css);
        let s = map.get(&1).expect("sprite 1");
        assert_eq!(s.y, -176);
        assert_eq!(s.w, 22);
        assert!(s.sized);
    }
}
