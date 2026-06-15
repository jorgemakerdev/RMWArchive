//! Parsers for XenForo 2 pages as rendered by forums.rpgmakerweb.com.
//! Selectors were derived from live page captures (June 2026).

use scraper::{ElementRef, Html, Node, Selector};
use std::collections::HashSet;
use std::sync::OnceLock;
use url::Url;

macro_rules! sel {
    ($name:ident, $sel:expr) => {
        fn $name() -> &'static Selector {
            static S: OnceLock<Selector> = OnceLock::new();
            S.get_or_init(|| Selector::parse($sel).expect("valid selector"))
        }
    };
}

sel!(sel_node_forum, "div.node--forum");
sel!(sel_node_category, "div.node--category");
sel!(sel_node_title_a, ".node-title a");
sel!(sel_node_desc, ".node-description");
sel!(sel_block_category, "div.block--category");
sel!(sel_block_header_a, ".block-header a");
sel!(sel_p_description, ".p-description");
sel!(sel_profile_post, "article.message--simple");
sel!(sel_content_row, ".contentRow");
sel!(sel_about_content, ".p-body-pageContent .block-body");
sel!(sel_block_row, ".block-row");
sel!(sel_block_text_header, ".block-textHeader");
sel!(sel_listheap_a, ".listHeap a[data-user-id]");
sel!(sel_trophy_row, ".listPlain .contentRow");
sel!(sel_content_row_figure, ".contentRow-figure");
sel!(sel_content_row_header, ".contentRow-header");
sel!(sel_content_row_minor, ".contentRow-minor");
sel!(sel_pairs, "dl.pairs");
sel!(sel_dt, "dt");
sel!(sel_dd, "dd");
sel!(sel_struct_item, "div.structItem--thread");
sel!(sel_title_value, ".p-title-value");
sel!(sel_label, "span.label");
sel!(sel_tag_item, ".js-tagList .tagItem");
sel!(sel_struct_title_a, ".structItem-title a");
sel!(sel_struct_prefix, ".structItem-title .label");
sel!(sel_username, "a.username");
sel!(sel_start_date_time, ".structItem-startDate time");
sel!(sel_meta_pairs, ".structItem-cell--meta dl");
sel!(sel_status_sticky, ".structItem-status--sticky");
sel!(sel_status_locked, ".structItem-status--locked");
sel!(sel_page_nav_page, ".pageNav-page");
sel!(sel_page_nav_next, "a.pageNav-jump--next");
sel!(sel_message, "article.message--post");
sel!(sel_msg_name_a, ".message-name a.username");
sel!(sel_msg_name_span, ".message-name .username");
sel!(sel_msg_user_title, ".message-userTitle");
sel!(sel_msg_avatar_img, ".message-avatar img");
sel!(sel_msg_main_time, ".message-attribution-main time");
sel!(sel_msg_last_edit_time, ".message-lastEdit time");
sel!(sel_msg_bb_wrapper, ".message-userContent .bbWrapper");
sel!(sel_bb_wrapper, ".bbWrapper");
sel!(sel_msg_attachments, ".message-attachments");
sel!(sel_msg_position_a, ".message-attribution-opposite li a");
sel!(sel_breadcrumb_a, ".p-breadcrumbs li a");
sel!(sel_member_header, ".memberHeader");
sel!(sel_member_name, ".memberHeader-name .username");
sel!(sel_member_blurb, ".memberHeader-blurb");
sel!(sel_member_avatar_img, ".memberHeader-avatar img");
sel!(sel_member_user_title, ".memberHeader-blurb .userTitle");
sel!(sel_member_banners, ".memberHeader-banners");
sel!(sel_banner_staff, ".userBanner--staff");
sel!(sel_banner_hidden, ".userBanner--hidden");
// The first user link in a profile-post article header (avatar or name link)
// carries the poster's id; the body's [USER] mentions come later in the DOM.
sel!(sel_profile_post_user, "a[data-user-id]");
sel!(sel_profile_post_avatar, ".message-avatar img, .message-user img, .message-cell--user img");
sel!(sel_medal_row, ".block-body .block-row--separated");
sel!(sel_medal_image, ".bdMedal_medalImage");
sel!(sel_time, "time");
sel!(sel_img, "img");
sel!(sel_a, "a");
sel!(sel_attachment_file, ".attachmentList .file");
sel!(sel_file_preview, "a.file-preview");
sel!(sel_file_name, ".file-name");
sel!(sel_file_meta, ".file-meta");
sel!(sel_reactions_bar, ".reactionsBar");
sel!(sel_response_row_reactions, ".message-responseRow--reactions");
sel!(sel_reactions_bar_link, "a.reactionsBar-link");
sel!(sel_reaction_list, ".js-reactionList-0");
sel!(sel_reaction_el, ".reaction[data-reaction-id]");
sel!(sel_content_row_extra, ".contentRow-extra");
sel!(sel_block_row_separated, ".block-row--separated");
sel!(sel_block_footer_next, ".block-footer-controls a[href]");
sel!(sel_message_response_row, ".message-responseRow");
sel!(sel_comment_wrapper, ".comment-contentWrapper");
sel!(sel_comment_lb, ".lbContainer[data-lb-id]");
sel!(sel_anchor_target, "span.u-anchorTarget[id]");
sel!(sel_a_userid, "a[data-user-id]");
sel!(sel_comment_body, ".comment-body .bbWrapper");
sel!(sel_comment_footer, ".comment-footer");
sel!(sel_comment_reactions, ".comment-reactions");
sel!(sel_comment_loader, ".js-commentLoader a[href]");
sel!(sel_message_responses, ".message-responses");

fn re_thread_id() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"/threads/(?:[^/]*\.)?(\d+)/").unwrap())
}
fn re_member_id() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"/members/(?:[^/]*\.)?(\d+)/").unwrap())
}
fn re_forum_id() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"/forums/(?:[^/]*\.)?(\d+)/").unwrap())
}
fn re_category_id() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"/categories/(?:[^/]*\.)?(\d+)/").unwrap())
}
fn re_page() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"/page-(\d+)").unwrap())
}

pub fn thread_id_from_url(url: &str) -> Option<i64> {
    re_thread_id().captures(url)?.get(1)?.as_str().parse().ok()
}
pub fn member_id_from_url(url: &str) -> Option<i64> {
    re_member_id().captures(url)?.get(1)?.as_str().parse().ok()
}
pub fn forum_id_from_url(url: &str) -> Option<i64> {
    re_forum_id().captures(url)?.get(1)?.as_str().parse().ok()
}
pub fn category_id_from_url(url: &str) -> Option<i64> {
    re_category_id().captures(url)?.get(1)?.as_str().parse().ok()
}
pub fn post_id_from_url(url: &str) -> Option<i64> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"/posts/(\d+)").unwrap())
        .captures(url)?
        .get(1)?
        .as_str()
        .parse()
        .ok()
}
pub fn profile_post_id_from_url(url: &str) -> Option<i64> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"/profile-posts/(\d+)").unwrap())
        .captures(url)?
        .get(1)?
        .as_str()
        .parse()
        .ok()
}
pub fn comment_id_from_url(url: &str) -> Option<i64> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"/profile-posts/comments/(\d+)").unwrap())
        .captures(url)?
        .get(1)?
        .as_str()
        .parse()
        .ok()
}
pub fn search_id_from_url(url: &str) -> Option<i64> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"/search/(\d+)/").unwrap())
        .captures(url)?
        .get(1)?
        .as_str()
        .parse()
        .ok()
}
pub fn page_from_url(url: &str) -> u32 {
    re_page()
        .captures(url)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse().ok())
        .unwrap_or(1)
}

pub fn absolutize(base: &str, href: &str) -> Option<String> {
    let base_url = Url::parse(base).ok()?;
    base_url.join(href).ok().map(|u| u.to_string())
}

/// Parses forum-style counts such as "4,684", "122K" or "2.4M".
pub fn parse_count(text: &str) -> i64 {
    let t = text.trim().replace(',', "");
    if t.is_empty() {
        return 0;
    }
    let (num, mult) = match t.chars().last() {
        Some('K') | Some('k') => (&t[..t.len() - 1], 1_000.0),
        Some('M') | Some('m') => (&t[..t.len() - 1], 1_000_000.0),
        _ => (t.as_str(), 1.0),
    };
    num.trim()
        .parse::<f64>()
        .map(|v| (v * mult) as i64)
        .unwrap_or(0)
}

fn text_of(el: ElementRef) -> String {
    el.text().collect::<String>().trim().to_string()
}

fn time_attr(el: ElementRef) -> Option<i64> {
    el.value().attr("data-time").and_then(|t| t.parse().ok())
}

fn class_id(el: ElementRef, prefix: &str) -> Option<i64> {
    // Parse inside the find_map: e.g. `block--category12` must win even when
    // the bare `block--category` class (same prefix, no id) appears first.
    el.value()
        .classes()
        .find_map(|c| c.strip_prefix(prefix).and_then(|s| s.parse().ok()))
}

fn read_pairs(scope: ElementRef) -> Vec<(String, String)> {
    scope
        .select(sel_pairs())
        .filter_map(|dl| {
            let dt = dl.select(sel_dt()).next()?;
            let dd = dl.select(sel_dd()).next()?;
            Some((text_of(dt), text_of(dd)))
        })
        .collect()
}

/// Splits a `.p-title-value` into its optional prefix label and the clean
/// title. The prefix sits in a `span.label` (often wrapped in a `labelLink`
/// anchor); the title is the remaining text nodes.
fn split_prefix_title(tv: ElementRef) -> (Option<String>, String) {
    let prefix = tv
        .select(sel_label())
        .next()
        .map(text_of)
        .filter(|s| !s.is_empty());
    let mut title = String::new();
    for child in tv.children() {
        match child.value() {
            Node::Text(t) => title.push_str(&t.text),
            Node::Element(_) => {
                let el = ElementRef::wrap(child).expect("element node");
                // Skip the prefix label and any link wrapping it.
                if el.value().classes().any(|c| c == "label" || c == "labelLink")
                    || el.select(sel_label()).next().is_some()
                {
                    continue;
                }
                title.push_str(&el.text().collect::<String>());
            }
            _ => {}
        }
    }
    (prefix, title.trim().to_string())
}

fn parse_tags(scope: ElementRef) -> Vec<String> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"/tags/([^/]+)/?").unwrap());
    let mut out = Vec::new();
    for a in scope.select(sel_tag_item()) {
        let tag = a
            .value()
            .attr("href")
            .and_then(|h| re.captures(h))
            .and_then(|c| c.get(1))
            .map(|m| m.as_str().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| text_of(a));
        if !tag.is_empty() && !out.contains(&tag) {
            out.push(tag);
        }
    }
    out
}

fn bg_image_url(el: ElementRef, base: &str) -> Option<String> {
    // No backreference for the matching quote: the Rust `regex` crate doesn't
    // support them (it would panic at build time). The `[^'")]` class already
    // stops the capture at the closing quote or paren.
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r#"url\(\s*['"]?([^'")]+)['"]?\s*\)"#).unwrap());
    let style = el.value().attr("style")?;
    let raw = re.captures(style)?.get(1)?.as_str();
    absolutize(base, raw.trim())
}

fn max_page(doc: &Html) -> u32 {
    doc.root_element()
        .select(sel_page_nav_page())
        .filter_map(|el| text_of(el).parse::<u32>().ok())
        .max()
        .unwrap_or(1)
}

fn has_next_page(doc: &Html) -> bool {
    doc.root_element().select(sel_page_nav_next()).next().is_some()
}

#[derive(Debug, Clone)]
pub struct ParsedCategory {
    pub id: i64,
    pub parent_category_id: Option<i64>,
    pub title: String,
    pub description: Option<String>,
    pub url: String,
    pub position: i64,
}

#[derive(Debug, Clone)]
pub struct ParsedForum {
    pub id: i64,
    pub category_id: Option<i64>,
    pub parent_forum_id: Option<i64>,
    pub title: String,
    pub description: Option<String>,
    pub url: String,
    pub thread_count: i64,
    pub message_count: i64,
    pub position: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedNodeList {
    pub categories: Vec<ParsedCategory>,
    pub forums: Vec<ParsedForum>,
}

fn has_class(el: ElementRef, class: &str) -> bool {
    el.value().classes().any(|c| c == class)
}

fn ancestor_category(node: ElementRef) -> Option<i64> {
    for anc in node.ancestors().filter_map(ElementRef::wrap) {
        if has_class(anc, "node--category") {
            if let Some(id) = class_id(anc, "node--id") {
                return Some(id);
            }
        }
        if let Some(id) = class_id(anc, "block--category") {
            return Some(id);
        }
    }
    None
}

fn ancestor_forum(node: ElementRef, self_id: i64) -> Option<i64> {
    for anc in node.ancestors().filter_map(ElementRef::wrap) {
        if has_class(anc, "node--forum") {
            if let Some(id) = class_id(anc, "node--id") {
                if id != self_id {
                    return Some(id);
                }
            }
        }
    }
    None
}

fn node_first_pair_counts(node: ElementRef) -> (i64, i64) {
    // First occurrence wins: pairs of nested child forums appear later in
    // document order and must not overwrite this node's own stats.
    let (mut threads, mut messages) = (0, 0);
    let (mut seen_t, mut seen_m) = (false, false);
    for (label, value) in read_pairs(node) {
        match label.as_str() {
            "Threads" if !seen_t => {
                threads = parse_count(&value);
                seen_t = true;
            }
            "Messages" if !seen_m => {
                messages = parse_count(&value);
                seen_m = true;
            }
            _ => {}
        }
    }
    (threads, messages)
}

fn parse_forum_node(
    node: ElementRef,
    base: &str,
    id: i64,
    position: i64,
    category_id: Option<i64>,
    parent_forum_id: Option<i64>,
) -> Option<ParsedForum> {
    let a = node.select(sel_node_title_a()).next()?;
    let title = text_of(a);
    if title.is_empty() {
        return None;
    }
    let description = node
        .select(sel_node_desc())
        .next()
        .map(text_of)
        .filter(|s| !s.is_empty());
    let (thread_count, message_count) = node_first_pair_counts(node);
    Some(ParsedForum {
        id,
        category_id,
        parent_forum_id,
        title,
        description,
        url: absolutize(base, a.value().attr("href").unwrap_or_default()).unwrap_or_default(),
        thread_count,
        message_count,
        position,
    })
}

/// Parses a XenForo node-list page (the forum root or a `/categories/X/`
/// page). `page_category_id` is the category whose page this is, used as the
/// owning category for forums that have no in-page category ancestor.
pub fn parse_node_list(html: &str, base: &str, page_category_id: Option<i64>) -> ParsedNodeList {
    let doc = Html::parse_document(html);
    let mut out = ParsedNodeList::default();

    // Top-level category blocks (only present on the root / index pages).
    for (pos, block) in doc.root_element().select(sel_block_category()).enumerate() {
        let Some(id) = class_id(block, "block--category") else {
            continue;
        };
        let Some(a) = block.select(sel_block_header_a()).next() else {
            continue;
        };
        let href = a.value().attr("href").unwrap_or_default();
        out.categories.push(ParsedCategory {
            id,
            parent_category_id: None,
            title: text_of(a),
            description: None,
            url: absolutize(base, href).unwrap_or_default(),
            position: pos as i64,
        });
    }

    // Nested category nodes (e.g. "Legacy Engine Support"): these own forums
    // that are only fully listed on their own category page.
    for (pos, node) in doc.root_element().select(sel_node_category()).enumerate() {
        let Some(id) = class_id(node, "node--id") else {
            continue;
        };
        let Some(a) = node.select(sel_node_title_a()).next() else {
            continue;
        };
        let href = a.value().attr("href").unwrap_or_default();
        let title = text_of(a);
        if title.is_empty() {
            continue;
        }
        let parent = ancestor_category(node).or(page_category_id);
        let description = node
            .select(sel_node_desc())
            .next()
            .map(text_of)
            .filter(|s| !s.is_empty());
        out.categories.push(ParsedCategory {
            id,
            parent_category_id: parent,
            title,
            description,
            url: absolutize(base, href).unwrap_or_default(),
            position: 1000 + pos as i64,
        });
    }

    for (pos, node) in doc.root_element().select(sel_node_forum()).enumerate() {
        let Some(id) = class_id(node, "node--id") else {
            continue;
        };
        let category_id = ancestor_category(node).or(page_category_id);
        let parent_forum_id = ancestor_forum(node, id);
        if let Some(forum) = parse_forum_node(
            node,
            base,
            id,
            pos as i64,
            category_id,
            parent_forum_id,
        ) {
            out.forums.push(forum);
        }
    }

    out
}

pub fn parse_root(html: &str, base: &str) -> ParsedNodeList {
    parse_node_list(html, base, None)
}

#[derive(Debug, Clone)]
pub struct ParsedThreadItem {
    pub id: i64,
    pub title: String,
    pub prefix: Option<String>,
    pub url: String,
    pub author_name: Option<String>,
    pub author_id: Option<i64>,
    pub created_at: Option<i64>,
    pub reply_count: i64,
    pub view_count: i64,
    pub is_sticky: bool,
    pub is_locked: bool,
}

#[derive(Debug, Clone)]
pub struct ParsedForumPage {
    pub forum_title: Option<String>,
    pub items: Vec<ParsedThreadItem>,
    pub has_next: bool,
}

pub fn parse_forum_page(html: &str, base: &str) -> ParsedForumPage {
    let doc = Html::parse_document(html);
    let forum_title = doc
        .root_element()
        .select(sel_title_value())
        .next()
        .map(|el| text_of(el));

    let mut items = Vec::new();
    for item in doc.root_element().select(sel_struct_item()) {
        let Some(id) = class_id(item, "js-threadListItem-") else {
            continue;
        };
        let Some(title_a) = item
            .select(sel_struct_title_a())
            .filter(|a| {
                a.value()
                    .attr("href")
                    .map(|h| re_thread_id().is_match(h))
                    .unwrap_or(false)
            })
            .last()
        else {
            continue;
        };
        let href = title_a.value().attr("href").unwrap_or_default();
        let prefix = item
            .select(sel_struct_prefix())
            .next()
            .map(text_of)
            .filter(|s| !s.is_empty());

        let author_name = item
            .value()
            .attr("data-author")
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
        let author_id = item
            .select(sel_username())
            .next()
            .and_then(|a| a.value().attr("data-user-id"))
            .and_then(|s| s.parse().ok());
        let created_at = item.select(sel_start_date_time()).next().and_then(time_attr);

        let mut reply_count = 0;
        let mut view_count = 0;
        for dl in item.select(sel_meta_pairs()) {
            let label = dl.select(sel_dt()).next().map(|e| text_of(e)).unwrap_or_default();
            let value = dl.select(sel_dd()).next().map(|e| text_of(e)).unwrap_or_default();
            match label.as_str() {
                "Replies" => reply_count = parse_count(&value),
                "Views" => view_count = parse_count(&value),
                _ => {}
            }
        }

        let is_sticky = item.select(sel_status_sticky()).next().is_some()
            || item
                .ancestors()
                .filter_map(ElementRef::wrap)
                .any(|a| a.value().classes().any(|c| c == "structItemContainer-group--sticky"));
        let is_locked = item.select(sel_status_locked()).next().is_some();

        items.push(ParsedThreadItem {
            id,
            title: text_of(title_a),
            prefix,
            url: absolutize(base, href).unwrap_or_default(),
            author_name,
            author_id,
            created_at,
            reply_count,
            view_count,
            is_sticky,
            is_locked,
        });
    }

    ParsedForumPage {
        forum_title,
        items,
        has_next: has_next_page(&doc),
    }
}

/// Subforums listed on a forum's own page. XenForo renders a forum's children
/// as a `node-list` block above the thread list, so on a forum page the only
/// `node--forum` elements are its subforums (the thread list uses
/// `structItem--thread`). Each child gets the parent's id as `parent_forum_id`.
pub fn parse_subforums(html: &str, base: &str, parent_forum_id: i64) -> Vec<ParsedForum> {
    let doc = Html::parse_document(html);
    let mut out = Vec::new();
    for (pos, node) in doc.root_element().select(sel_node_forum()).enumerate() {
        let Some(id) = class_id(node, "node--id") else {
            continue;
        };
        if id == parent_forum_id {
            continue;
        }
        if let Some(forum) = parse_forum_node(
            node,
            base,
            id,
            pos as i64,
            None,
            Some(parent_forum_id),
        ) {
            out.push(forum);
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct ParsedAttachment {
    pub id: i64,
    pub url: String,
    pub name: Option<String>,
    pub thumb_url: Option<String>,
    pub is_image: bool,
    pub size: Option<String>,
    pub width: Option<i64>,
    pub height: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct ParsedPost {
    pub id: i64,
    pub position: i64,
    pub author_name: Option<String>,
    pub author_id: Option<i64>,
    pub author_title: Option<String>,
    pub avatar_url: Option<String>,
    pub created_at: Option<i64>,
    pub edited_at: Option<i64>,
    pub bbwrapper_html: String,
    pub attachments: Vec<ParsedAttachment>,
    pub reactions_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedThreadPage {
    pub title: Option<String>,
    pub prefix: Option<String>,
    pub tags: Vec<String>,
    pub forum_id: Option<i64>,
    pub forum_title: Option<String>,
    pub starter_id: Option<i64>,
    pub starter_name: Option<String>,
    pub started_at: Option<i64>,
    pub posts: Vec<ParsedPost>,
    pub page_count: u32,
    pub has_next: bool,
}

pub fn parse_thread_page(html: &str, base: &str) -> ParsedThreadPage {
    let doc = Html::parse_document(html);
    let (prefix, title) = match doc.root_element().select(sel_title_value()).next() {
        Some(tv) => {
            let (p, t) = split_prefix_title(tv);
            (p, (!t.is_empty()).then_some(t))
        }
        None => (None, None),
    };

    let tags = doc
        .root_element()
        .select(sel_p_description())
        .next()
        .map(parse_tags)
        .unwrap_or_default();

    // Last /forums/ link in the breadcrumb trail is the containing forum.
    let mut forum_id = None;
    let mut forum_title = None;
    for a in doc.root_element().select(sel_breadcrumb_a()) {
        if let Some(href) = a.value().attr("href") {
            if let Some(fid) = forum_id_from_url(href) {
                forum_id = Some(fid);
                forum_title = Some(text_of(a));
            }
        }
    }

    let (mut starter_id, mut starter_name, mut started_at) = (None, None, None);
    if let Some(pd) = doc.root_element().select(sel_p_description()).next() {
        if let Some(u) = pd.select(sel_username()).next() {
            starter_id = u.value().attr("data-user-id").and_then(|s| s.parse().ok());
            let name = text_of(u);
            starter_name = (!name.is_empty()).then_some(name);
        }
        started_at = pd.select(sel_time()).next().and_then(time_attr);
    }

    let mut posts = Vec::new();
    for (idx, article) in doc.root_element().select(sel_message()).enumerate() {
        let Some(id) = article
            .value()
            .attr("data-content")
            .and_then(|c| c.strip_prefix("post-"))
            .and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };

        let author_name = article
            .value()
            .attr("data-author")
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
        let author_id = article
            .select(sel_msg_name_a())
            .next()
            .or_else(|| article.select(sel_msg_name_span()).next())
            .and_then(|el| el.value().attr("data-user-id"))
            .and_then(|s| s.parse().ok());
        let author_title = article
            .select(sel_msg_user_title())
            .next()
            .map(|e| text_of(e))
            .filter(|s| !s.is_empty());
        let avatar_url = article
            .select(sel_msg_avatar_img())
            .next()
            .and_then(|img| img.value().attr("src"))
            .and_then(|src| absolutize(base, src));
        let created_at = article.select(sel_msg_main_time()).next().and_then(time_attr);
        let edited_at = article.select(sel_msg_last_edit_time()).next().and_then(time_attr);

        // Position shown as "#N" in the attribution bar; fall back to order.
        let position = article
            .select(sel_msg_position_a())
            .filter_map(|a| {
                let t = text_of(a);
                t.strip_prefix('#').and_then(|n| n.replace(',', "").parse::<i64>().ok())
            })
            .next()
            .unwrap_or(idx as i64 + 1);

        // Only the bbWrapper is de-rendered to BBCode; the message-attachments
        // block is parsed separately.
        let bbwrapper_html = article
            .select(sel_msg_bb_wrapper())
            .next()
            .map(|el| el.inner_html())
            .unwrap_or_default();
        let attachments = parse_message_attachments(article, base);
        if bbwrapper_html.is_empty() && attachments.is_empty() {
            continue;
        }

        // The footer's .reactionsBar gets .is-active when the post has reactions;
        // its .reactionsBar-link points at the reaction list.
        let reactions_url = article
            .select(sel_reactions_bar())
            .next()
            .filter(|b| has_class(*b, "is-active"))
            .and_then(|b| b.select(sel_reactions_bar_link()).next())
            .and_then(|a| a.value().attr("href"))
            .and_then(|h| absolutize(base, h));

        posts.push(ParsedPost {
            id,
            position,
            author_name,
            author_id,
            author_title,
            avatar_url,
            created_at,
            edited_at,
            bbwrapper_html,
            attachments,
            reactions_url,
        });
    }

    ParsedThreadPage {
        title,
        prefix,
        tags,
        forum_id,
        forum_title,
        starter_id,
        starter_name,
        started_at,
        posts,
        page_count: max_page(&doc),
        has_next: has_next_page(&doc),
    }
}

/// Parses the `message-attachments` block of a post (separate from the
/// bbWrapper). Attachments can be any file type; images carry a thumbnail.
fn parse_message_attachments(article: ElementRef, base: &str) -> Vec<ParsedAttachment> {
    match article.select(sel_msg_attachments()).next() {
        Some(section) => parse_attachment_files(section, base),
        None => Vec::new(),
    }
}

/// Like [`parse_message_attachments`] but only the element's *own* attachments —
/// the first `message-attachments` that is not nested inside a comments block
/// (`message-responses`). Used for profile posts, whose comments carry their own.
fn parse_own_attachments(article: ElementRef, base: &str) -> Vec<ParsedAttachment> {
    match article
        .select(sel_msg_attachments())
        .find(|att| !has_ancestor_class(*att, "message-responses"))
    {
        Some(section) => parse_attachment_files(section, base),
        None => Vec::new(),
    }
}

fn has_ancestor_class(el: ElementRef, class: &str) -> bool {
    el.ancestors()
        .filter_map(ElementRef::wrap)
        .any(|a| has_class(a, class))
}

/// Parses the `li.file` entries of a single `message-attachments` section.
fn parse_attachment_files(section: ElementRef, base: &str) -> Vec<ParsedAttachment> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"\.(\d+)/?$").unwrap());
    let mut out = Vec::new();
    for file in section.select(sel_attachment_file()) {
        let Some(prev) = file.select(sel_file_preview()).next() else {
            continue;
        };
        let href = prev.value().attr("href").unwrap_or_default();
        let Some(id) = re
            .captures(href.trim_end_matches('/'))
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i64>().ok())
        else {
            continue;
        };
        let Some(url) = absolutize(base, href) else {
            continue;
        };
        let img = prev.select(sel_img()).next();
        let is_image = img.is_some();
        let thumb_url = img
            .and_then(|i| i.value().attr("src"))
            .and_then(|s| absolutize(base, s));
        let width = img
            .and_then(|i| i.value().attr("width"))
            .and_then(|s| s.parse().ok());
        let height = img
            .and_then(|i| i.value().attr("height"))
            .and_then(|s| s.parse().ok());
        let name = file
            .select(sel_file_name())
            .next()
            .map(text_of)
            .filter(|s| !s.is_empty());
        let size = file.select(sel_file_meta()).next().and_then(|m| {
            // "868 KB · Views: 2" -> "868 KB"
            let t = text_of(m);
            let s = t.split('·').next().unwrap_or("").trim().to_string();
            (!s.is_empty()).then_some(s)
        });
        out.push(ParsedAttachment {
            id,
            url,
            name,
            thumb_url,
            is_image,
            size,
            width,
            height,
        });
    }
    out
}

#[derive(Debug, Clone)]
pub struct ParsedBanner {
    pub name: String,
    pub image_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedMember {
    pub id: i64,
    pub username: String,
    pub user_title: Option<String>,
    pub location: Option<String>,
    pub joined_at: Option<i64>,
    pub last_seen_at: Option<i64>,
    pub message_count: i64,
    pub reaction_score: i64,
    pub points: i64,
    pub avatar_url: Option<String>,
    pub is_staff: bool,
    pub banner: Option<ParsedBanner>,
    pub medal_count: i64,
}

pub fn parse_member_page(html: &str, base: &str, url: &str) -> Option<ParsedMember> {
    let doc = Html::parse_document(html);
    let id = member_id_from_url(url)?;
    let name_el = doc.root_element().select(sel_member_name()).next()?;
    let username = text_of(name_el);
    if username.is_empty() {
        return None;
    }

    let user_title = doc
        .root_element()
        .select(sel_member_user_title())
        .next()
        .map(|e| text_of(e))
        .filter(|s| !s.is_empty());

    // Location is the link inside the blurb ("From <place>").
    let mut location = None;
    for blurb in doc.root_element().select(sel_member_blurb()) {
        for a in blurb.select(sel_a()) {
            if a.value()
                .attr("href")
                .map(|h| h.contains("location-info"))
                .unwrap_or(false)
            {
                location = Some(text_of(a));
            }
        }
    }

    // Scope stat reading to the member header so unrelated pairs elsewhere on
    // the page (e.g. inside profile posts) cannot interfere.
    let header = doc
        .root_element()
        .select(sel_member_header())
        .next()
        .unwrap_or_else(|| doc.root_element());

    let mut joined_at = None;
    let mut last_seen_at = None;
    let mut message_count = 0;
    let mut reaction_score = 0;
    let mut points = 0;
    let mut medal_count = 0;

    for (label, value) in read_pairs(header) {
        match label.as_str() {
            "Messages" => message_count = parse_count(&value),
            "Reaction score" => reaction_score = parse_count(&value),
            "Points" => points = parse_count(&value),
            "Medals" => medal_count = parse_count(&value),
            _ => {}
        }
    }
    for dl in header.select(sel_pairs()) {
        let label = dl.select(sel_dt()).next().map(|e| text_of(e)).unwrap_or_default();
        let time = dl.select(sel_time()).next().and_then(time_attr);
        match label.as_str() {
            "Joined" => joined_at = joined_at.or(time),
            "Last seen" => last_seen_at = last_seen_at.or(time),
            _ => {}
        }
    }

    let avatar_url = doc
        .root_element()
        .select(sel_member_avatar_img())
        .next()
        .and_then(|img| img.value().attr("src"))
        .and_then(|src| absolutize(base, src));

    let (mut is_staff, mut banner) = (false, None);
    if let Some(banners) = doc.root_element().select(sel_member_banners()).next() {
        is_staff = banners.select(sel_banner_staff()).next().is_some();
        if let Some(hidden) = banners.select(sel_banner_hidden()).next() {
            if let Some(img) = hidden.select(sel_img()).next() {
                let name = img
                    .value()
                    .attr("alt")
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty());
                if let Some(name) = name {
                    let image_url = img.value().attr("src").and_then(|src| absolutize(base, src));
                    banner = Some(ParsedBanner { name, image_url });
                }
            }
        }
    }

    Some(ParsedMember {
        id,
        username,
        user_title,
        location,
        joined_at,
        last_seen_at,
        message_count,
        reaction_score,
        points,
        avatar_url,
        is_staff,
        banner,
        medal_count,
    })
}

#[derive(Debug, Clone)]
pub struct ParsedFollow {
    pub id: i64,
    pub username: String,
    pub avatar_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedTrophy {
    pub name: String,
    pub value: i64,
    pub description: Option<String>,
    pub awarded_at: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedAbout {
    pub about_you: Option<String>,
    pub signature: Option<String>,
    pub birthday: Option<String>,
    pub website: Option<String>,
    pub location: Option<String>,
    pub about_me: Option<String>,
    pub first_language: Option<String>,
    pub primarily_uses: Option<String>,
    pub interests: Option<String>,
    pub gender: Option<String>,
    pub occupation: Option<String>,
    pub yahoo: Option<String>,
    pub skype: Option<String>,
    pub facebook: Option<String>,
    pub twitter: Option<String>,
    pub following: Vec<ParsedFollow>,
    pub followers: Vec<ParsedFollow>,
    pub trophies: Vec<ParsedTrophy>,
}

fn re_age_suffix() -> &'static regex::Regex {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"\s*\(Age:[^)]*\)\s*$").unwrap())
}

/// Parses a member's About tab into structured fields, follow lists and
/// trophies. bbcode blocks (About you / Signature) are returned as HTML so they
/// can be stored and rewritten like post bodies.
pub fn parse_about_page(html: &str, base: &str) -> ParsedAbout {
    let doc = Html::parse_document(html);
    let mut out = ParsedAbout::default();
    let Some(block) = doc.root_element().select(sel_about_content()).next() else {
        return out;
    };

    for dl in block.select(sel_pairs()) {
        let field = dl.value().attr("data-field").map(|s| s.to_string());
        let label = dl.select(sel_dt()).next().map(text_of).unwrap_or_default();
        let Some(dd) = dl.select(sel_dd()).next() else {
            continue;
        };
        let value = text_of(dd);
        if value.is_empty() {
            continue;
        }
        let key = field.as_deref().unwrap_or(label.as_str());
        match key {
            "about_me" => out.about_me = Some(value),
            "first_language" => out.first_language = Some(value),
            "primarily_uses" => out.primarily_uses = Some(value),
            "interests" => out.interests = Some(value),
            "gender" => out.gender = Some(value),
            "occupation" => out.occupation = Some(value),
            "yahoo" => out.yahoo = Some(value),
            "skype" => out.skype = Some(value),
            "facebook" => out.facebook = Some(value),
            "twitter" => out.twitter = Some(value),
            "Birthday" => {
                // Drop the live "(Age: NN)" suffix; the year is enough to recompute.
                out.birthday = Some(re_age_suffix().replace(&value, "").trim().to_string());
            }
            "Website" => out.website = Some(value),
            "Location" => out.location = Some(value),
            _ => {}
        }
    }

    for row in block.select(sel_block_row()) {
        let header = row
            .select(sel_block_text_header())
            .next()
            .map(text_of)
            .unwrap_or_default();
        match header.as_str() {
            "" => {
                // The headerless bbWrapper row is the "About you" text.
                if out.about_you.is_none() {
                    if let Some(bb) = row.select(sel_bb_wrapper()).next() {
                        let h = bb.inner_html();
                        if !h.trim().is_empty() {
                            out.about_you = Some(h);
                        }
                    }
                }
            }
            "Signature" => {
                if let Some(bb) = row.select(sel_bb_wrapper()).next() {
                    out.signature = Some(bb.inner_html());
                }
            }
            "Following" => out.following = parse_follow_list(row, base),
            "Followers" => out.followers = parse_follow_list(row, base),
            "Trophies" => out.trophies = parse_trophy_list(row),
            _ => {}
        }
    }

    out
}

fn parse_follow_list(row: ElementRef, base: &str) -> Vec<ParsedFollow> {
    let mut out = Vec::new();
    for a in row.select(sel_listheap_a()) {
        let Some(id) = a
            .value()
            .attr("data-user-id")
            .and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };
        let img = a.select(sel_img()).next();
        let username = img
            .and_then(|i| i.value().attr("alt"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                a.value()
                    .attr("href")
                    .and_then(|h| h.split('/').nth(2).map(|s| s.to_string()))
            })
            .unwrap_or_else(|| id.to_string());
        let avatar_url = img
            .and_then(|i| i.value().attr("src"))
            .and_then(|src| absolutize(base, src));
        out.push(ParsedFollow {
            id,
            username,
            avatar_url,
        });
    }
    out
}

fn parse_trophy_list(row: ElementRef) -> Vec<ParsedTrophy> {
    let mut out = Vec::new();
    for cr in row.select(sel_trophy_row()) {
        let name = cr
            .select(sel_content_row_header())
            .next()
            .map(text_of)
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let value = cr
            .select(sel_content_row_figure())
            .next()
            .map(|e| parse_count(&text_of(e)))
            .unwrap_or(0);
        let description = cr
            .select(sel_content_row_minor())
            .next()
            .map(text_of)
            .filter(|s| !s.is_empty());
        let awarded_at = cr.select(sel_time()).next().and_then(time_attr);
        out.push(ParsedTrophy {
            name,
            value,
            description,
            awarded_at,
        });
    }
    out
}

#[derive(Debug, Clone)]
pub struct ParsedMedal {
    pub name: String,
    pub image_url: Option<String>,
    pub description: Option<String>,
    pub awarded_at: Option<i64>,
}

/// The text of `.contentRow-minor` with the `<time>` removed and the leading
/// separator/dot stripped — i.e. the medal/trophy description line.
fn minor_description(minor: ElementRef) -> Option<String> {
    let full = minor.text().collect::<String>();
    let time_text = minor
        .select(sel_time())
        .next()
        .map(|t| t.text().collect::<String>())
        .unwrap_or_default();
    let without_time = if time_text.is_empty() {
        full
    } else {
        full.replacen(&time_text, "", 1)
    };
    let trimmed = without_time
        .trim()
        .trim_start_matches(['.', '·', '•', '-', ' ', '\n', '\t', '\r']);
    let desc = trimmed.split_whitespace().collect::<Vec<_>>().join(" ");
    (!desc.is_empty()).then_some(desc)
}

/// Parses the member `/medals` page (the bd Medals add-on layout). Each medal
/// row carries an image (CSS background), a name, an awarded date and a
/// description. Medals are catalogued like trophies (keyed by name).
pub fn parse_medals_page(html: &str, base: &str) -> Vec<ParsedMedal> {
    let doc = Html::parse_document(html);
    let mut out = Vec::new();
    for row in doc.root_element().select(sel_medal_row()) {
        let name = row
            .select(sel_content_row_header())
            .next()
            .map(text_of)
            .unwrap_or_default();
        if name.is_empty() {
            continue;
        }
        let image_url = row
            .select(sel_medal_image())
            .next()
            .and_then(|el| bg_image_url(el, base));
        let minor = row.select(sel_content_row_minor()).next();
        let awarded_at = minor
            .and_then(|m| m.select(sel_time()).next())
            .and_then(time_attr);
        let description = minor.and_then(minor_description);
        out.push(ParsedMedal {
            name,
            image_url,
            description,
            awarded_at,
        });
    }
    out
}

#[derive(Debug, Clone)]
pub struct ParsedProfilePost {
    pub id: i64,
    pub author_id: Option<i64>,
    pub author_name: Option<String>,
    pub avatar_url: Option<String>,
    pub created_at: Option<i64>,
    pub html: String,
    pub reactions_url: Option<String>,
    pub attachments: Vec<ParsedAttachment>,
    pub comments: Vec<ParsedComment>,
    pub comment_loader_url: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParsedComment {
    pub id: i64,
    pub author_id: Option<i64>,
    pub author_name: Option<String>,
    pub created_at: Option<i64>,
    pub html: String,
    pub attachments: Vec<ParsedAttachment>,
    pub reactions_url: Option<String>,
}

/// Parses the comment rows within a scope (a profile post article, or the
/// load-previous page root). Reaction-summary rows and the loader are skipped.
fn parse_comment_rows(scope: ElementRef, base: &str) -> Vec<ParsedComment> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"profile-post-comment-(\d+)").unwrap());
    let mut out = Vec::new();
    for row in scope.select(sel_message_response_row()) {
        // Comment rows carry a .comment-contentWrapper; reaction/loader rows don't.
        let Some(wrapper) = row.select(sel_comment_wrapper()).next() else {
            continue;
        };
        let id = row
            .select(sel_comment_lb())
            .next()
            .and_then(|lb| lb.value().attr("data-lb-id"))
            .or_else(|| {
                row.select(sel_anchor_target())
                    .next()
                    .and_then(|a| a.value().attr("id"))
            })
            .and_then(|s| re.captures(s))
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i64>().ok());
        let Some(id) = id else { continue };

        let author_link = wrapper.select(sel_a_userid()).next();
        let author_id = author_link
            .and_then(|a| a.value().attr("data-user-id"))
            .and_then(|s| s.parse().ok());
        let author_name = author_link.map(text_of).filter(|s| !s.is_empty());
        let created_at = row
            .select(sel_comment_footer())
            .next()
            .and_then(|f| f.select(sel_time()).next())
            .and_then(time_attr);
        let html = row
            .select(sel_comment_body())
            .next()
            .map(|b| b.inner_html())
            .unwrap_or_default();
        let attachments = parse_message_attachments(row, base);
        let reactions_url = row
            .select(sel_comment_reactions())
            .next()
            .filter(|r| has_class(*r, "is-active"))
            .and_then(|r| r.select(sel_reactions_bar_link()).next())
            .and_then(|a| a.value().attr("href"))
            .and_then(|h| absolutize(base, h));
        out.push(ParsedComment {
            id,
            author_id,
            author_name,
            created_at,
            html,
            attachments,
            reactions_url,
        });
    }
    out
}

pub fn parse_comments_page(html: &str, base: &str) -> (Vec<ParsedComment>, Option<String>) {
    let doc = Html::parse_document(html);
    let root = doc.root_element();
    let comments = parse_comment_rows(root, base);
    let next = root
        .select(sel_comment_loader())
        .next()
        .and_then(|a| a.value().attr("href"))
        .and_then(|h| absolutize(base, h));
    (comments, next)
}

#[derive(Debug, Clone)]
pub struct ParsedReaction {
    pub reaction_id: i64,
    pub name: Option<String>,
    pub author_id: i64,
    pub author_name: Option<String>,
    pub author_avatar: Option<String>,
    pub reacted_at: Option<i64>,
}

#[derive(Debug, Clone, Default)]
pub struct ParsedReactionsPage {
    pub reactions: Vec<ParsedReaction>,
    pub next_url: Option<String>,
}

pub fn parse_reactions_page(html: &str, base: &str) -> ParsedReactionsPage {
    let doc = Html::parse_document(html);
    let mut out = ParsedReactionsPage::default();
    let Some(list) = doc.root_element().select(sel_reaction_list()).next() else {
        return out;
    };
    for row in list.select(sel_block_row_separated()) {
        let Some(react_el) = row.select(sel_reaction_el()).next() else {
            continue;
        };
        let Some(reaction_id) = react_el
            .value()
            .attr("data-reaction-id")
            .and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };
        let name = react_el
            .select(sel_img())
            .next()
            .and_then(|i| i.value().attr("alt"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let Some(author_link) = row
            .select(sel_content_row_figure())
            .next()
            .and_then(|fig| fig.select(sel_a()).next())
        else {
            continue;
        };
        let Some(author_id) = author_link
            .value()
            .attr("data-user-id")
            .and_then(|s| s.parse::<i64>().ok())
            .or_else(|| author_link.value().attr("href").and_then(member_id_from_url))
        else {
            continue;
        };
        let author_img = author_link.select(sel_img()).next();
        let author_name = author_img
            .and_then(|i| i.value().attr("alt"))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let author_avatar = author_img
            .and_then(|i| i.value().attr("src"))
            .and_then(|s| absolutize(base, s));

        let reacted_at = row
            .select(sel_content_row_extra())
            .next()
            .and_then(|e| e.select(sel_time()).next())
            .and_then(time_attr);

        out.reactions.push(ParsedReaction {
            reaction_id,
            name,
            author_id,
            author_name,
            author_avatar,
            reacted_at,
        });
    }

    out.next_url = list
        .select(sel_block_footer_next())
        .next()
        .and_then(|a| a.value().attr("href"))
        .and_then(|h| absolutize(base, h));
    out
}

/// Profile (wall) posts shown on a member's profile page, with full content.
/// The author may differ from the wall owner (anyone can post on a wall), so
/// the poster's id/name/avatar are captured per post.
pub fn parse_profile_posts(html: &str, base: &str) -> (Vec<ParsedProfilePost>, bool) {
    let doc = Html::parse_document(html);
    let mut out = Vec::new();
    for article in doc.root_element().select(sel_profile_post()) {
        let Some(id) = article
            .value()
            .attr("data-content")
            .and_then(|c| c.strip_prefix("profile-post-"))
            .and_then(|s| s.parse::<i64>().ok())
        else {
            continue;
        };
        let author_name = article
            .value()
            .attr("data-author")
            .map(|s| s.to_string())
            .filter(|s| !s.is_empty());
        let author_id = article
            .select(sel_profile_post_user())
            .find_map(|el| el.value().attr("data-user-id").and_then(|s| s.parse().ok()));
        let avatar_url = article
            .select(sel_profile_post_avatar())
            .next()
            .and_then(|img| img.value().attr("src"))
            .and_then(|src| absolutize(base, src));
        let created_at = article.select(sel_time()).next().and_then(time_attr);
        // Profile posts render their body as `.message-body .bbWrapper` (no
        // `.message-userContent` wrapper), so match any bbWrapper in the article.
        let html_out = article
            .select(sel_bb_wrapper())
            .next()
            .map(|el| el.inner_html())
            .unwrap_or_default();
        if html_out.trim().is_empty() {
            continue;
        }
        let reactions_url = article
            .select(sel_response_row_reactions())
            .next()
            .filter(|r| has_class(*r, "is-active"))
            .and_then(|r| r.select(sel_reactions_bar_link()).next())
            .and_then(|a| a.value().attr("href"))
            .and_then(|h| absolutize(base, h));

        let attachments = parse_own_attachments(article, base);
        let responses = article.select(sel_message_responses()).next();
        let comments = responses
            .map(|r| parse_comment_rows(r, base))
            .unwrap_or_default();
        let comment_loader_url = article
            .select(sel_comment_loader())
            .next()
            .and_then(|a| a.value().attr("href"))
            .and_then(|h| absolutize(base, h));

        out.push(ParsedProfilePost {
            id,
            author_id,
            author_name,
            avatar_url,
            created_at,
            html: html_out,
            reactions_url,
            attachments,
            comments,
            comment_loader_url,
        });
    }
    (out, has_next_page(&doc))
}

pub fn parse_search_results(html: &str, base: &str) -> (Vec<String>, bool) {
    let doc = Html::parse_document(html);
    let mut seen = HashSet::new();
    let mut urls = Vec::new();
    for row in doc.root_element().select(sel_content_row()) {
        for a in row.select(sel_a()) {
            let Some(href) = a.value().attr("href") else {
                continue;
            };
            if let Some(tid) = thread_id_from_url(href) {
                if seen.insert(tid) {
                    urls.push(format!("{}/threads/{}/", base.trim_end_matches('/'), tid));
                }
                break;
            }
        }
    }
    (urls, has_next_page(&doc))
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "https://forums.rpgmakerweb.com";

    /// Captured live pages; tests are skipped when RMW_FIXTURES is unset.
    fn fixture(name: &str) -> Option<String> {
        let dir = std::env::var("RMW_FIXTURES").ok()?;
        std::fs::read_to_string(std::path::Path::new(&dir).join(name)).ok()
    }

    #[test]
    fn count_parsing() {
        assert_eq!(parse_count("4,684"), 4684);
        assert_eq!(parse_count("122K"), 122_000);
        assert_eq!(parse_count("2.4M"), 2_400_000);
        assert_eq!(parse_count(""), 0);
    }

    #[test]
    fn url_ids() {
        assert_eq!(
            thread_id_from_url("https://x.com/threads/what-the-rtp.87916/page-3"),
            Some(87916)
        );
        assert_eq!(member_id_from_url("/members/avery.5315/"), Some(5315));
        assert_eq!(forum_id_from_url("/forums/rpg-maker-mz-support.131/"), Some(131));
        assert_eq!(page_from_url("/threads/a.1/page-7"), 7);
        assert_eq!(page_from_url("/threads/a.1/"), 1);
    }

    #[test]
    fn parses_root_capture() {
        let Some(html) = fixture("root.html") else { return };
        let list = parse_root(&html, BASE);
        assert!(list.categories.len() >= 10, "categories: {}", list.categories.len());
        assert!(list.forums.len() >= 20, "forums: {}", list.forums.len());
        // Forum 199 is the announcement forum; counts drift with live data, so
        // only assert they parsed as positive numbers.
        let f199 = list.forums.iter().find(|f| f.id == 199).expect("forum 199 present");
        assert!(f199.thread_count >= 1, "thread_count: {}", f199.thread_count);
        assert!(f199.message_count >= 1, "message_count: {}", f199.message_count);
        let categorized = list.forums.iter().filter(|f| f.category_id.is_some()).count();
        assert!(categorized >= 20, "categorized forums: {categorized}");
        let nested = list
            .categories
            .iter()
            .find(|c| c.id == 141)
            .expect("nested category 141 present");
        assert!(nested.parent_category_id.is_some(), "nested category needs a parent");
    }

    #[test]
    fn parses_category_capture() {
        let Some(html) = fixture("category.html") else { return };
        let list = parse_node_list(&html, BASE, Some(139));
        assert!(list.forums.len() >= 5, "category forums: {}", list.forums.len());
        assert!(
            list.forums.iter().all(|f| f.category_id == Some(139)),
            "all forums belong to the category page"
        );
    }

    #[test]
    fn parses_search_capture() {
        let Some(html) = fixture("search.html") else { return };
        let (urls, _) = parse_search_results(&html, BASE);
        for u in &urls {
            assert!(u.contains("/threads/"), "unexpected url {u}");
        }
    }

    #[test]
    fn parses_about_capture() {
        let Some(html) = fixture("about.html") else { return };
        let a = parse_about_page(&html, BASE);
        assert!(a.about_you.as_deref().unwrap_or("").contains("m I."));
        assert!(a.birthday.as_deref().unwrap_or("").starts_with("Feb 21, 2001"));
        assert!(!a.birthday.as_deref().unwrap_or("").contains("Age"));
        assert_eq!(a.website.as_deref(), Some("https://dragonrefuge.net/"));
        assert_eq!(a.primarily_uses.as_deref(), Some("RMMZ"));
        assert_eq!(a.gender.as_deref(), Some("Male"));
        assert_eq!(a.skype.as_deref(), Some("skype-handler"));
        assert!(a.signature.as_deref().unwrap_or("").contains("bbImage"));
        assert!(a.following.len() >= 5, "following: {}", a.following.len());
        assert!(a.followers.len() >= 4, "followers: {}", a.followers.len());
        let cherry = a.following.iter().find(|f| f.id == 60916).expect("cherry followed");
        assert_eq!(cherry.username, "Cherry");
        assert!(cherry.avatar_url.is_some());
        assert_eq!(a.trophies.len(), 4);
        let kcb = a.trophies.iter().find(|t| t.name == "Keeps Coming Back").expect("trophy");
        assert_eq!(kcb.value, 5);
        assert!(kcb.awarded_at.is_some());
        assert!(kcb.description.as_deref().unwrap_or("").contains("30 messages"));
    }

    #[test]
    fn parses_thread_starter() {
        let Some(html) = fixture("thread.html") else { return };
        let page = parse_thread_page(&html, BASE);
        assert_eq!(page.starter_id, Some(5315));
        assert_eq!(page.starter_name.as_deref(), Some("Avery"));
        assert!(page.started_at.is_some());
    }

    #[test]
    fn parses_forum_capture() {
        let Some(html) = fixture("forum.html") else { return };
        let page = parse_forum_page(&html, BASE);
        assert!(page.items.len() >= 10, "thread items: {}", page.items.len());
        let t = page.items.iter().find(|t| t.id == 87916).expect("thread 87916");
        assert_eq!(t.author_name.as_deref(), Some("Avery"));
        assert!(t.reply_count >= 90, "replies: {}", t.reply_count);
        assert!(t.view_count > 100_000, "views: {}", t.view_count);
        assert!(t.is_sticky);
        assert!(t.created_at.is_some());
        assert!(page.has_next);
    }

    #[test]
    fn parses_thread_capture() {
        let Some(html) = fixture("thread.html") else { return };
        let page = parse_thread_page(&html, BASE);
        assert!(page.posts.len() >= 10, "posts: {}", page.posts.len());
        let p = &page.posts[0];
        assert_eq!(p.id, 801085);
        assert_eq!(p.position, 1);
        assert_eq!(p.author_name.as_deref(), Some("Avery"));
        assert_eq!(p.author_id, Some(5315));
        assert!(p.created_at.is_some());
        assert!(!p.bbwrapper_html.is_empty());
        assert!(page.page_count >= 5, "page_count: {}", page.page_count);
        assert!(page.forum_id.is_some());
    }

    #[test]
    fn parses_member_capture() {
        let Some(html) = fixture("member.html") else { return };
        let m = parse_member_page(&html, BASE, "https://forums.rpgmakerweb.com/members/avery.5315/")
            .expect("member parsed");
        assert_eq!(m.id, 5315);
        assert_eq!(m.username, "Avery");
        assert!(m.message_count >= 4_000, "messages: {}", m.message_count);
        assert!(m.reaction_score >= 30_000, "reactions: {}", m.reaction_score);
        assert!(m.joined_at.is_some());
        assert!(m.avatar_url.is_some());
    }

    #[test]
    fn parses_comments_and_own_attachments_inline() {
        let html = r##"<article class="message message--simple" data-content="profile-post-999" data-author="Owner">
          <a href="/members/owner.7/" class="username" data-user-id="7">Owner</a>
          <div class="message-body"><div class="bbWrapper">Hello wall</div></div>
          <div class="lbContainer js-lbContainer" data-lb-id="profile-post-999">
            <section class="message-attachments"><ul class="attachmentList">
              <li class="file file--linked"><a class="file-preview" href="/attachments/pic-png.111/"></a><span class="file-name">pic.png</span></li>
            </ul></section>
          </div>
          <footer class="message-footer"><section class="message-responses">
            <div class="message-responseRow u-jsOnly js-commentLoader"><a href="/profile-posts/999/load-previous?before=123">View previous comments…</a></div>
            <div class="message-responseRow ">
              <span class="u-anchorTarget" id="profile-post-comment-555"></span>
              <div class="comment-contentWrapper">
                <a href="/members/bob.42/" class="username comment-user" data-user-id="42">Bob</a>
                <div class="lbContainer js-lbContainer" data-lb-id="profile-post-comment-555">
                  <article class="comment-body"><div class="bbWrapper">Nice post!</div></article>
                  <section class="message-attachments"><ul class="attachmentList">
                    <li class="file file--linked"><a class="file-preview" href="/attachments/doc-pdf.222/"></a><span class="file-name">doc.pdf</span></li>
                  </ul></section>
                </div>
              </div>
              <footer class="comment-footer"><div class="actionBar"><div class="actionBar-set">
                <span class="actionBar-action"><time data-time="1700000000">x</time></span></div>
                <div class="comment-reactions js-commentReactionsList is-active"><a class="reactionsBar-link" href="/profile-posts/comments/555/reactions">Like</a></div>
              </div></footer>
            </div>
          </section></footer>
        </article>"##;
        let (posts, _) = parse_profile_posts(html, BASE);
        assert_eq!(posts.len(), 1);
        let p = &posts[0];
        assert_eq!(p.id, 999);
        assert_eq!(p.attachments.len(), 1);
        assert_eq!(p.attachments[0].id, 111);
        assert!(p.comment_loader_url.as_deref().unwrap_or("").contains("load-previous"));
        assert_eq!(p.comments.len(), 1);
        let c = &p.comments[0];
        assert_eq!(c.id, 555);
        assert_eq!(c.author_id, Some(42));
        assert_eq!(c.author_name.as_deref(), Some("Bob"));
        assert_eq!(c.created_at, Some(1700000000));
        assert!(c.html.contains("Nice post!"));
        assert_eq!(c.attachments.len(), 1);
        assert_eq!(c.attachments[0].id, 222);
        assert!(c
            .reactions_url
            .as_deref()
            .unwrap_or("")
            .contains("/profile-posts/comments/555/reactions"));

        let (comments, next) = parse_comments_page(html, BASE);
        assert_eq!(comments.len(), 1);
        assert!(next.as_deref().unwrap_or("").contains("load-previous"));
    }

    #[test]
    fn comment_url_ids() {
        assert_eq!(
            comment_id_from_url("/profile-posts/comments/477960/reactions"),
            Some(477960)
        );
        assert_eq!(profile_post_id_from_url("/profile-posts/comments/477960/reactions"), None);
        assert_eq!(
            profile_post_id_from_url("/profile-posts/162587/load-previous?before=1"),
            Some(162587)
        );
    }

    #[test]
    fn parses_subforums_inline() {
        let html = r##"
        <div class="p-body-pageContent">
          <div class="block">
            <div class="block-container">
              <ol class="block-body">
                <div class="node node--id181 node--depth2 node--forum node--read">
                  <div class="node-body">
                    <h3 class="node-title"><a href="/forums/rpg-maker-mz-software-updates.181/">Software Updates</a></h3>
                    <div class="node-description">Patch notes</div>
                    <div class="node-stats">
                      <dl class="pairs pairs--justified"><dt>Threads</dt><dd>42</dd></dl>
                      <dl class="pairs pairs--justified"><dt>Messages</dt><dd>1,337</dd></dl>
                    </div>
                  </div>
                </div>
                <div class="node node--id183 node--depth2 node--forum node--unread">
                  <div class="node-body">
                    <h3 class="node-title"><a href="/forums/rpg-maker-mz-feedback.183/">Feedback</a></h3>
                  </div>
                </div>
              </ol>
            </div>
          </div>
          <div class="block">
            <div class="structItemContainer">
              <div class="structItem structItem--thread js-threadListItem-999"></div>
            </div>
          </div>
        </div>"##;
        let subs = parse_subforums(html, BASE, 180);
        assert_eq!(subs.len(), 2, "expected 2 subforums");
        let s181 = subs.iter().find(|f| f.id == 181).expect("subforum 181");
        assert_eq!(s181.parent_forum_id, Some(180));
        assert_eq!(s181.title, "Software Updates");
        assert!(s181.url.ends_with("/forums/rpg-maker-mz-software-updates.181/"));
        assert_eq!(s181.thread_count, 42);
        assert_eq!(s181.message_count, 1337);
        assert!(subs.iter().any(|f| f.id == 183 && f.parent_forum_id == Some(180)));
    }

    #[test]
    fn parses_reactions_inline() {
        let html = r##"
        <ol class="block-body js-reactionList-0">
          <li class="block-row block-row--separated">
            <div class="contentRow">
              <div class="contentRow-figure">
                <a href="/members/dark_ansem.163341/" class="avatar avatar--s" data-user-id="163341">
                  <img src="/data/avatars/s/163/163341.jpg" alt="Dark_Ansem" />
                </a>
              </div>
              <div class="contentRow-main">
                <div class="contentRow-extra ">
                  <span class="reaction reaction--right reaction--1" data-reaction-id="1"><i></i><img class="reaction-sprite js-reaction" alt="Like" title="Like" /></span>
                  <time class="u-dt" data-time="1759821473">Oct 7, 2025</time>
                </div>
                <h3 class="contentRow-header"><a href="/members/dark_ansem.163341/" class="username" data-user-id="163341">Dark_Ansem</a></h3>
              </div>
            </div>
          </li>
          <li class="block-footer">
            <span class="block-footer-controls"><a href="/posts/852208/reactions?reaction_id=0&amp;list_only=1&amp;page=2" class="button">Continue…</a></span>
          </li>
        </ol>"##;
        let p = parse_reactions_page(html, BASE);
        assert_eq!(p.reactions.len(), 1);
        let r = &p.reactions[0];
        assert_eq!(r.reaction_id, 1);
        assert_eq!(r.name.as_deref(), Some("Like"));
        assert_eq!(r.author_id, 163341);
        assert_eq!(r.author_name.as_deref(), Some("Dark_Ansem"));
        assert_eq!(r.reacted_at, Some(1759821473));
        assert!(p.next_url.as_deref().unwrap_or("").contains("page=2"));
    }

    #[test]
    fn parses_medals_inline() {
        let html = r##"
        <div class="block-body">
          <li class="block-row block-row--separated">
            <div class="contentRow">
              <span class="contentRow-figure">
                <div class="bdMedal_medalImage bdMedal_medalListImage"
                     style="background-image: url('/data/medal/90_175.jpg');">&nbsp;</div>
              </span>
              <div class="contentRow-main">
                <h3 class="contentRow-header">Spring Fairy</h3>
                <div class="contentRow-minor">
                  <time class="u-dt" data-time="1750457755">Jun 21, 2025</time>.
                  Joined the Asset Jam!
                  https://itch.io/jam/x
                </div>
              </div>
            </div>
          </li>
        </div>"##;
        let medals = parse_medals_page(html, BASE);
        assert_eq!(medals.len(), 1);
        let m = &medals[0];
        assert_eq!(m.name, "Spring Fairy");
        assert_eq!(
            m.image_url.as_deref(),
            Some("https://forums.rpgmakerweb.com/data/medal/90_175.jpg")
        );
        assert_eq!(m.awarded_at, Some(1750457755));
        assert_eq!(m.description.as_deref(), Some("Joined the Asset Jam! https://itch.io/jam/x"));
    }

    #[test]
    fn parses_profile_posts_capture() {
        let Some(html) = fixture("member.html") else { return };
        let (posts, _) = parse_profile_posts(&html, BASE);
        assert!(!posts.is_empty(), "expected profile posts on member page");
        assert!(posts.iter().all(|p| !p.html.is_empty()));
    }
}
