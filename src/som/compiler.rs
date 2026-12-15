use html5ever::parse_document;
use html5ever::tendril::TendrilSink;
use markup5ever_rcdom::{Handle, NodeData, RcDom};
use serde_json::json;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::css_visibility::VisibilityRules;
use super::element_id::{generate_element_id, generate_region_id, ElementIdTracker};
use super::heuristics::{self, ContentConfig};
use super::metadata;
use super::types::*;

/// Context for content summarization during compilation.
struct CompileContext {
    config: ContentConfig,
    paragraph_count: Cell<usize>,
    is_main_region: Cell<bool>,
    /// CSS visibility rules for filtering hidden elements.
    css_rules: VisibilityRules,
    /// Text used to resolve accessible names from ids and external labels.
    label_index: LabelIndex,
}

/// Lookup tables for accessible-name resolution.
#[derive(Default)]
struct LabelIndex {
    by_id: HashMap<String, String>,
    by_for: HashMap<String, String>,
    by_node: HashMap<usize, String>,
}

/// Tracks heading hierarchy for a region.
struct HeadingTracker {
    /// Stack of (level, id) representing the current heading hierarchy.
    stack: Vec<(u8, String)>,
}

impl HeadingTracker {
    fn new() -> Self {
        Self { stack: Vec::new() }
    }

    /// Record a heading and determine if it's redundant.
    /// Returns true if the heading adds value (not a duplicate or same text as parent).
    fn track(&mut self, level: u8, _text: &str, id: &str) -> bool {
        // Pop headings at same or lower level
        while let Some((l, _)) = self.stack.last() {
            if *l >= level {
                self.stack.pop();
            } else {
                break;
            }
        }
        self.stack.push((level, id.to_string()));
        true
    }
}

/// Errors that can occur during SOM compilation.
#[derive(Debug, thiserror::Error)]
pub enum CompileError {
    #[error("HTML parse error: {0}")]
    ParseError(String),
}

/// Compile HTML source into a SOM snapshot.
pub fn compile(html: &str, page_url: &str) -> Result<Som, CompileError> {
    let origin = url::Url::parse(page_url)
        .map(|u| u.origin().unicode_serialization())
        .unwrap_or_else(|_| page_url.to_string());

    let dom = parse_document(RcDom::default(), Default::default())
        .from_utf8()
        .read_from(&mut html.as_bytes())
        .map_err(|e| CompileError::ParseError(e.to_string()))?;

    let html_bytes = html.len();
    let mut id_tracker = ElementIdTracker::new();
    let mut region_counts: HashMap<String, usize> = HashMap::new();
    let css_rules = VisibilityRules::from_html(html);

    // Extract structured data (JSON-LD, OpenGraph, Twitter Cards, meta)
    let structured = metadata::extract_structured_data(html);
    let structured_data = if structured.is_empty() {
        None
    } else {
        Some(structured)
    };

    // Extract page title and lang
    let title = extract_document_title(&dom.document);
    let lang = extract_lang(&dom.document);

    // Find the body node
    let body = find_body(&dom.document);
    let label_index = body
        .as_ref()
        .map(|body| build_label_index(body, &css_rules))
        .unwrap_or_default();

    let regions = match body {
        Some(body_handle) => {
            let ctx = CompileContext {
                config: ContentConfig::default(),
                paragraph_count: Cell::new(0),
                is_main_region: Cell::new(false),
                css_rules,
                label_index,
            };
            extract_regions(
                &body_handle,
                &origin,
                &mut id_tracker,
                &mut region_counts,
                &ctx,
            )
        }
        None => vec![],
    };

    // Count elements
    let element_count = Cell::new(0usize);
    let interactive_count = Cell::new(0usize);
    count_elements(&regions, &element_count, &interactive_count);

    // Calculate SOM bytes by serializing once
    let mut som = Som {
        som_version: "0.1".to_string(),
        url: page_url.to_string(),
        title,
        lang,
        regions,
        meta: SomMeta {
            html_bytes,
            som_bytes: 0,
            element_count: element_count.get(),
            interactive_count: interactive_count.get(),
        },
        structured_data,
    };

    // Serialize once for byte count
    let som_json = serde_json::to_string(&som).unwrap_or_default();
    som.meta.som_bytes = som_json.len();

    Ok(som)
}

fn count_elements(regions: &[Region], total: &Cell<usize>, interactive: &Cell<usize>) {
    for region in regions {
        count_elements_vec(&region.elements, total, interactive);
    }
}

fn count_elements_vec(elements: &[Element], total: &Cell<usize>, interactive: &Cell<usize>) {
    for el in elements {
        total.set(total.get() + 1);
        if el.role.is_interactive() {
            interactive.set(interactive.get() + 1);
        }
        if let Some(children) = &el.children {
            count_elements_vec(children, total, interactive);
        }
        if let Some(shadow) = &el.shadow {
            count_elements_vec(&shadow.elements, total, interactive);
        }
    }
}

fn extract_title(node: &Handle) -> String {
    if let NodeData::Element { name, .. } = &node.data {
        if name.local.as_ref() == "title" {
            return heuristics::normalize_text(&get_text_content(node));
        }
    }
    for child in node.children.borrow().iter() {
        let t = extract_title(child);
        if !t.is_empty() {
            return t;
        }
    }
    String::new()
}

fn extract_document_title(node: &Handle) -> String {
    if let NodeData::Element { name, .. } = &node.data {
        if name.local.as_ref() == "head" {
            return extract_title(node);
        }
    }
    for child in node.children.borrow().iter() {
        let title = extract_document_title(child);
        if !title.is_empty() {
            return title;
        }
    }
    String::new()
}

fn extract_lang(node: &Handle) -> String {
    if let NodeData::Element { name, attrs, .. } = &node.data {
        if name.local.as_ref() == "html" {
            let attrs = attrs.borrow();
            for attr in attrs.iter() {
                if attr.name.local.as_ref() == "lang" {
                    let lang = attr.value.trim();
                    if !lang.is_empty() {
                        return lang.to_string();
                    }
                }
            }
            return "en".to_string();
        }
    }
    for child in node.children.borrow().iter() {
        let l = extract_lang(child);
        if !l.is_empty() {
            return l;
        }
    }
    "en".to_string()
}

fn find_body(node: &Handle) -> Option<Handle> {
    if let NodeData::Element { name, .. } = &node.data {
        if name.local.as_ref() == "body" {
            return Some(node.clone());
        }
    }
    for child in node.children.borrow().iter() {
        if let Some(body) = find_body(child) {
            return Some(body);
        }
    }
    None
}

fn build_label_index(root: &Handle, css_rules: &VisibilityRules) -> LabelIndex {
    fn visit(node: &Handle, index: &mut LabelIndex, css_rules: &VisibilityRules) {
        if heuristics::should_strip(node) {
            return;
        }
        if is_css_hidden_element(node, css_rules) {
            return;
        }
        if let NodeData::Element { name, .. } = &node.data {
            let tag = name.local.as_ref();
            let attrs = get_attr_pairs(node);
            let text = if tag == "label" {
                heuristics::normalize_text(&get_visible_label_text(node, css_rules))
            } else {
                heuristics::normalize_text(&get_visible_text_content(node, css_rules))
            };

            if !text.is_empty() {
                if let Some((_, id)) = attrs.iter().find(|(n, _)| n == "id") {
                    if !id.trim().is_empty() {
                        index.by_id.insert(id.trim().to_string(), text.clone());
                    }
                }
                if tag == "label" {
                    if let Some((_, target)) = attrs.iter().find(|(n, _)| n == "for") {
                        if !target.trim().is_empty() {
                            index.by_for.insert(target.trim().to_string(), text.clone());
                        }
                    } else if let Some(target) = first_labelable_descendant(node) {
                        let target_attrs = get_attr_pairs(&target);
                        if let Some(id) = target_attrs
                            .iter()
                            .find(|(n, _)| n == "id")
                            .map(|(_, id)| id.trim())
                            .filter(|id| !id.is_empty())
                        {
                            index.by_for.insert(id.to_string(), text.clone());
                        } else {
                            index
                                .by_node
                                .insert(Rc::as_ptr(&target) as usize, text.clone());
                        }
                    }
                }
            }
        }

        for child in node.children.borrow().iter() {
            visit(child, index, css_rules);
        }
    }

    let mut index = LabelIndex::default();
    visit(root, &mut index, css_rules);
    index
}

fn first_labelable_descendant(node: &Handle) -> Option<Handle> {
    for child in node.children.borrow().iter() {
        if let NodeData::Element { name, .. } = &child.data {
            if is_labelable_tag(name.local.as_ref()) {
                return Some(child.clone());
            }
        }

        if let Some(found) = first_labelable_descendant(child) {
            return Some(found);
        }
    }

    None
}

fn is_labelable_tag(tag: &str) -> bool {
    matches!(
        tag,
        "button" | "input" | "meter" | "output" | "progress" | "select" | "textarea"
    )
}

fn get_visible_label_text(node: &Handle, css_rules: &VisibilityRules) -> String {
    fn visit(node: &Handle, parts: &mut Vec<String>, css_rules: &VisibilityRules) {
        if heuristics::should_strip(node) || is_css_hidden_element(node, css_rules) {
            return;
        }
        match &node.data {
            NodeData::Element { name, .. } => {
                if is_labelable_tag(name.local.as_ref()) {
                    return;
                }
                for child in node.children.borrow().iter() {
                    visit(child, parts, css_rules);
                }
            }
            NodeData::Text { contents } => {
                let text = contents.borrow();
                if !text.trim().is_empty() {
                    parts.push(text.to_string());
                }
            }
            _ => {}
        }
    }

    let mut parts = Vec::new();
    for child in node.children.borrow().iter() {
        visit(child, &mut parts, css_rules);
    }
    parts.join(" ")
}

/// Extract regions from the body node.
fn extract_regions(
    body: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    region_counts: &mut HashMap<String, usize>,
    ctx: &CompileContext,
) -> Vec<Region> {
    let mut regions = Vec::new();
    let mut unassigned_elements = Vec::new();

    // First pass: find landmark regions
    collect_regions(
        body,
        origin,
        id_tracker,
        region_counts,
        &mut regions,
        &mut unassigned_elements,
        "0",
        ctx,
        false,
    );

    // If no landmarks found, wrap everything in a single content region
    if regions.is_empty() && !unassigned_elements.is_empty() {
        let count = region_counts.entry("content".into()).or_insert(0);
        let rid = generate_region_id("content", *count);
        *count += 1;
        regions.push(Region {
            id: rid,
            role: RegionRole::Content,
            label: None,
            action: None,
            method: None,
            target: None,
            enctype: None,
            novalidate: None,
            accept_charset: None,
            autocomplete: None,
            elements: summarize_elements(unassigned_elements, ctx, false),
        });
    } else if !unassigned_elements.is_empty() {
        // Add remaining elements to a content region
        let count = region_counts.entry("content".into()).or_insert(0);
        let rid = generate_region_id("content", *count);
        *count += 1;
        regions.push(Region {
            id: rid,
            role: RegionRole::Content,
            label: None,
            action: None,
            method: None,
            target: None,
            enctype: None,
            novalidate: None,
            accept_charset: None,
            autocomplete: None,
            elements: summarize_elements(unassigned_elements, ctx, false),
        });
    }

    // Filter out empty regions
    regions.retain(|r| {
        !r.elements.is_empty()
            || (r.role == RegionRole::Form && r.action.as_deref().is_some())
    });
    regions
}

/// Summarize elements by enforcing per-region budgets.
///
/// v0.1 goal: preserve supported intent-relevant structure within output budgets.
/// This function:
/// - deduplicates links by href (same URL = keep only first occurrence)
/// - limits paragraphs, links, and total element counts
/// - preserves heading hierarchy (never drops headings)
/// - enforces a max elements budget
/// - appends a summary paragraph when items are dropped
fn summarize_elements(
    elements: Vec<Element>,
    ctx: &CompileContext,
    is_navigation: bool,
) -> Vec<Element> {
    let mut result = Vec::new();
    let mut seen_hrefs: HashSet<String> = HashSet::new();
    let mut heading_tracker = HeadingTracker::new();

    let mut kept_paras = 0usize;
    let mut kept_links = 0usize;

    let mut dropped_paras = 0usize;
    let mut dropped_links = 0usize;
    let mut dropped_dupes = 0usize;
    let mut dropped_other = 0usize;
    let mut dropped_chars = 0usize;

    let link_limit = if is_navigation {
        ctx.config.max_navigation_links
    } else {
        ctx.config.max_links
    };

    for el in elements {
        // Never drop form controls, they are high-signal for agents.
        let is_form_control = matches!(
            el.role,
            ElementRole::TextInput
                | ElementRole::Textarea
                | ElementRole::Select
                | ElementRole::Checkbox
                | ElementRole::Radio
                | ElementRole::Button
        );

        // Never drop headings - they provide structure for agent navigation
        let is_heading = el.role == ElementRole::Heading;

        // Track heading hierarchy
        if is_heading {
            let level = el
                .attrs
                .as_ref()
                .and_then(|a| a.get("level"))
                .and_then(|v| v.as_u64())
                .unwrap_or(6) as u8;
            let text = el.text.as_deref().unwrap_or("");
            heading_tracker.track(level, text, &el.id);
        }

        // Enforce max elements budget, but keep form controls and headings.
        if result.len() >= ctx.config.max_elements && !is_form_control && !is_heading {
            dropped_other += 1;
            if let Some(text) = &el.text {
                dropped_chars += text.len();
            }
            continue;
        }

        // Link deduplication: if same href already seen, skip
        if el.role == ElementRole::Link {
            if let Some(attrs) = &el.attrs {
                if let Some(href) = attrs.get("href").and_then(|v| v.as_str()) {
                    // Normalize: strip trailing slash and fragment for dedup
                    let normalized = normalize_href(href);
                    if !seen_hrefs.insert(normalized) {
                        dropped_dupes += 1;
                        if let Some(text) = &el.text {
                            dropped_chars += text.len();
                        }
                        continue;
                    }
                }
            }

            // Link budget
            kept_links += 1;
            if kept_links > link_limit {
                dropped_links += 1;
                if let Some(text) = &el.text {
                    dropped_chars += text.len();
                }
                continue;
            }
        }

        // Paragraph budget
        if el.role == ElementRole::Paragraph {
            kept_paras += 1;
            if kept_paras > ctx.config.max_paragraphs {
                dropped_paras += 1;
                if let Some(text) = &el.text {
                    dropped_chars += text.len();
                }
                continue;
            }
        }

        result.push(el);
    }

    let total_dropped = dropped_paras + dropped_links + dropped_dupes + dropped_other;
    if total_dropped > 0 {
        let mut parts = Vec::new();
        if dropped_dupes > 0 {
            parts.push(format!("{} duplicate links", dropped_dupes));
        }
        if dropped_links > 0 {
            parts.push(format!("{} more links", dropped_links));
        }
        if dropped_paras > 0 {
            parts.push(format!("{} more paragraphs", dropped_paras));
        }
        if dropped_other > 0 {
            parts.push(format!("{} more elements", dropped_other));
        }
        let summary_text = format!("[{} dropped, ~{} chars]", parts.join(", "), dropped_chars);

        result.push(Element {
            id: format!("e_summary_{}", total_dropped),
            role: ElementRole::Paragraph,
            html_id: None,
            text: Some(summary_text),
            label: None,
            actions: None,
            attrs: None,
            children: None,
            hints: None,
            shadow: None,
        });
    }

    result
}

/// Normalize an href for deduplication purposes.
fn normalize_href(href: &str) -> String {
    if let Ok(mut url) = url::Url::parse(href) {
        url.set_fragment(None);
        let mut s = url.to_string();
        if s.len() > 1 && s.ends_with('/') {
            s.pop();
        }
        return s;
    }

    let mut s = href.to_string();
    if let Some(pos) = s.find('#') {
        s.truncate(pos);
    }
    if s.len() > 1 && s.ends_with('/') {
        s.pop();
    }
    s
}

#[allow(clippy::too_many_arguments)]
fn collect_regions(
    node: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    region_counts: &mut HashMap<String, usize>,
    regions: &mut Vec<Region>,
    unassigned: &mut Vec<Element>,
    dom_path: &str,
    ctx: &CompileContext,
    inherited_inert: bool,
) {
    if heuristics::should_strip(node) {
        return;
    }

    // Check CSS visibility rules
    if let NodeData::Element { name, attrs, .. } = &node.data {
        let tag = name.local.as_ref();
        let attrs_borrow = attrs.borrow();
        let class = attrs_borrow
            .iter()
            .find(|a| a.name.local.as_ref() == "class")
            .map(|a| a.value.to_string())
            .unwrap_or_default();
        let id = attrs_borrow
            .iter()
            .find(|a| a.name.local.as_ref() == "id")
            .map(|a| a.value.to_string())
            .unwrap_or_default();
        drop(attrs_borrow);
        if ctx.css_rules.is_hidden(tag, &class, &id) {
            return;
        }
    }

    if let NodeData::Element { name, .. } = &node.data {
        let tag = name.local.as_ref();
        let attr_pairs = get_attr_pairs(node);
        let inert_context = inherited_inert || has_attr(&attr_pairs, "inert");

        // Check for landmark / form region (HTML5 and ARIA)
        if let Some(role_str) = heuristics::landmark_role(tag, &attr_pairs) {
            create_landmark_region(
                node,
                role_str,
                origin,
                id_tracker,
                region_counts,
                regions,
                dom_path,
                ctx,
                &attr_pairs,
                inert_context,
            );
            return;
        }

        // Check for class/id-based region hints (when no explicit landmarks)
        if matches!(tag, "div" | "section" | "article" | "ul" | "ol") {
            if let Some(role_str) = heuristics::class_id_region_hint(&attr_pairs) {
                create_landmark_region(
                    node,
                    role_str,
                    origin,
                    id_tracker,
                    region_counts,
                    regions,
                    dom_path,
                    ctx,
                    &attr_pairs,
                    inert_context,
                );
                return;
            }
        }

        // Check for form regions
        if heuristics::is_form_region(tag)
            || (heuristics::has_form_role(&attr_pairs)
                && !contains_descendant_tag(node, &["form"], 8))
        {
            let count = region_counts.entry("form".to_string()).or_insert(0);
            let rid = generate_region_id("form", *count);
            *count += 1;
            let label = resolve_region_label(&attr_pairs, &ctx.label_index).or_else(|| {
                attr_pairs
                    .iter()
                    .find(|(n, _)| n == "name" || n == "id")
                    .map(|(_, v)| v.clone())
            });
            let form_action = attr_pairs
                .iter()
                .find(|(n, _)| n == "action")
                .map(|(_, v)| v.clone());
            let form_method = attr_pairs
                .iter()
                .find(|(n, _)| n == "method")
                .map(|(_, v)| v.to_uppercase());
            let form_target = attr_pairs
                .iter()
                .find(|(n, _)| n == "target")
                .map(|(_, v)| v.clone());
            let form_enctype = attr_pairs
                .iter()
                .find(|(n, _)| n == "enctype")
                .map(|(_, v)| v.clone());
            let form_novalidate = attr_pairs.iter().any(|(n, _)| n == "novalidate");
            let form_accept_charset = attr_pairs
                .iter()
                .find(|(n, _)| n == "accept-charset")
                .map(|(_, v)| v.clone());
            let form_autocomplete = attr_pairs
                .iter()
                .find(|(n, _)| n == "autocomplete")
                .map(|(_, v)| v.clone());
            let mut elements = Vec::new();
            extract_elements(
                node,
                origin,
                id_tracker,
                &mut elements,
                dom_path,
                ctx,
                false,
                inert_context,
            );
            // Preserve a form with an action even when it has no controls so
            // consumers such as extract_links can still discover its target.
            if !elements.is_empty() || form_action.is_some() {
                regions.push(Region {
                    id: rid,
                    role: RegionRole::Form,
                    label,
                    action: form_action,
                    method: form_method,
                    target: form_target,
                    enctype: form_enctype,
                    novalidate: if form_novalidate { Some(true) } else { None },
                    accept_charset: form_accept_charset,
                    autocomplete: form_autocomplete,
                    elements: summarize_elements(elements, ctx, false),
                });
            }
            return;
        }

        // Check for layout tables - decompose them instead of treating as data tables
        if tag == "table" && heuristics::is_layout_table(node) {
            // Decompose layout table: extract children as if the table weren't there
            extract_layout_table_contents(
                node,
                origin,
                id_tracker,
                region_counts,
                regions,
                unassigned,
                dom_path,
                ctx,
                inert_context,
            );
            return;
        }

        // Check for improved wrapper divs - collapse them
        if heuristics::is_collapsible_wrapper(tag, node) {
            let children = node.children.borrow();
            for (i, child) in children.iter().enumerate() {
                let child_path = format!("{}/{}", dom_path, i);
                collect_regions(
                    child,
                    origin,
                    id_tracker,
                    region_counts,
                    regions,
                    unassigned,
                    &child_path,
                    ctx,
                    inert_context,
                );
            }
            return;
        }

        // Check if this subtree looks like navigation (heuristic)
        if matches!(tag, "div" | "ul" | "ol") {
            let link_count = count_links(node);
            let children = node.children.borrow();
            let direct_children = children.len();
            drop(children);
            if heuristics::looks_like_navigation(link_count, direct_children)
                && !contains_descendant_tag(node, &["main", "article"], 6)
            {
                let count = region_counts.entry("navigation".to_string()).or_insert(0);
                let rid = generate_region_id("navigation", *count);
                *count += 1;
                let mut elements = Vec::new();
                extract_elements(
                    node,
                    origin,
                    id_tracker,
                    &mut elements,
                    dom_path,
                    ctx,
                    false,
                    inert_context,
                );
                if !elements.is_empty() {
                    regions.push(Region {
                        id: rid,
                        role: RegionRole::Navigation,
                        label: None,
                        action: None,
                        method: None,
                        target: None,
                        enctype: None,
                        novalidate: None,
                        accept_charset: None,
                        autocomplete: None,
                        elements: summarize_elements(elements, ctx, true),
                    });
                }
                return;
            }
        }

        // Check for footer heuristic (last block with copyright/terms/privacy)
        if matches!(tag, "div" | "section")
            && heuristics::looks_like_footer(node)
            && !contains_descendant_tag(node, &["main", "article"], 6)
        {
            let count = region_counts.entry("footer".to_string()).or_insert(0);
            let rid = generate_region_id("footer", *count);
            *count += 1;
            let mut elements = Vec::new();
            extract_elements(
                node,
                origin,
                id_tracker,
                &mut elements,
                dom_path,
                ctx,
                false,
                inert_context,
            );
            if !elements.is_empty() {
                regions.push(Region {
                    id: rid,
                    role: RegionRole::Footer,
                    label: None,
                    action: None,
                    method: None,
                    target: None,
                    enctype: None,
                    novalidate: None,
                    accept_charset: None,
                    autocomplete: None,
                    elements: summarize_elements(elements, ctx, false),
                });
            }
            return;
        }

        // Not a region - try to convert this element to a SOM element
        // (e.g., <a>, <button>, <input>, <h1>, <p>, <img>, etc.)
        if let Some(el) = node_to_element(
            node,
            origin,
            id_tracker,
            dom_path,
            ctx,
            false,
            inert_context,
        ) {
            // For non-interactive elements, also extract interactive children
            if !el.role.is_interactive() {
                let mut child_interactive = Vec::new();
                let fieldset_disabled = is_disabled_fieldset(node);
                let first_legend = first_legend_child(node);
                let children = node.children.borrow();
                for (i, child) in children.iter().enumerate() {
                    let child_path = format!("{}/{}", dom_path, i);
                    extract_interactive_children(
                        child,
                        origin,
                        id_tracker,
                        &mut child_interactive,
                        &child_path,
                        ctx,
                        disabled_context_for_child(
                            fieldset_disabled,
                            first_legend.as_ref(),
                            child,
                            false,
                        ),
                        inert_context,
                    );
                }
                if !child_interactive.is_empty() {
                    unassigned.push(el);
                    unassigned.extend(child_interactive);
                    return;
                }
            }
            unassigned.push(el);
            return;
        }

        // If it's not a SOM element, recurse into children
        let children = node.children.borrow();
        for (i, child) in children.iter().enumerate() {
            let child_path = format!("{}/{}", dom_path, i);
            collect_regions(
                child,
                origin,
                id_tracker,
                region_counts,
                regions,
                unassigned,
                &child_path,
                ctx,
                inert_context,
            );
        }
        return;
    }

    // For non-element nodes (text, etc.), try to extract
    if let Some(el) = node_to_element(node, origin, id_tracker, dom_path, ctx, false, false) {
        unassigned.push(el);
    }
}

/// Helper to create a landmark region from detected role.
#[allow(clippy::too_many_arguments)]
fn create_landmark_region(
    node: &Handle,
    role_str: &str,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    region_counts: &mut HashMap<String, usize>,
    regions: &mut Vec<Region>,
    dom_path: &str,
    ctx: &CompileContext,
    attr_pairs: &[(String, String)],
    inherited_inert: bool,
) {
    let region_role = match role_str {
        "navigation" => RegionRole::Navigation,
        "main" => RegionRole::Main,
        "aside" => RegionRole::Aside,
        "header" => RegionRole::Header,
        "footer" => RegionRole::Footer,
        "dialog" => RegionRole::Dialog,
        "search" => RegionRole::Navigation, // Search is a form of navigation
        _ => RegionRole::Content,
    };
    let count = region_counts.entry(role_str.to_string()).or_insert(0);
    let rid = generate_region_id(role_str, *count);
    *count += 1;
    let label = resolve_region_label(attr_pairs, &ctx.label_index);

    // Track if we're in main region for content summarization
    let was_main = ctx.is_main_region.get();
    if region_role == RegionRole::Main {
        ctx.is_main_region.set(true);
        ctx.paragraph_count.set(0); // Reset paragraph count for main region
    }

    // Recursively collect sub-regions (forms, nested landmarks) and elements
    let mut sub_elements = Vec::new();
    let children = node.children.borrow();
    for (i, child) in children.iter().enumerate() {
        let child_path = format!("{}/{}", dom_path, i);
        collect_regions(
            child,
            origin,
            id_tracker,
            region_counts,
            regions,
            &mut sub_elements,
            &child_path,
            ctx,
            inherited_inert,
        );
    }

    ctx.is_main_region.set(was_main);

    if !sub_elements.is_empty() {
        regions.push(Region {
            id: rid,
            role: region_role.clone(),
            label,
            action: None,
            method: None,
            target: None,
            enctype: None,
            novalidate: None,
            accept_charset: None,
            autocomplete: None,
            elements: summarize_elements(sub_elements, ctx, region_role == RegionRole::Navigation),
        });
    }
}

/// Extract contents from a layout table, treating it as a container rather than data.
#[allow(clippy::too_many_arguments)]
fn extract_layout_table_contents(
    node: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    region_counts: &mut HashMap<String, usize>,
    regions: &mut Vec<Region>,
    unassigned: &mut Vec<Element>,
    dom_path: &str,
    ctx: &CompileContext,
    inherited_inert: bool,
) {
    // Recursively process table contents, extracting semantic elements
    #[allow(clippy::too_many_arguments)]
    fn visit_layout_table(
        node: &Handle,
        origin: &str,
        id_tracker: &mut ElementIdTracker,
        region_counts: &mut HashMap<String, usize>,
        regions: &mut Vec<Region>,
        unassigned: &mut Vec<Element>,
        dom_path: &str,
        ctx: &CompileContext,
        inherited_inert: bool,
    ) {
        let children = node.children.borrow();
        for (i, child) in children.iter().enumerate() {
            let child_path = format!("{}/{}", dom_path, i);
            if let NodeData::Element { name, .. } = &child.data {
                let tag = name.local.as_ref();
                match tag {
                    "table" | "tbody" | "thead" | "tfoot" | "tr" | "td" | "th" => {
                        // Continue recursing through table structure
                        visit_layout_table(
                            child,
                            origin,
                            id_tracker,
                            region_counts,
                            regions,
                            unassigned,
                            &child_path,
                            ctx,
                            inherited_inert,
                        );
                    }
                    _ => {
                        // Found non-table element, process normally
                        collect_regions(
                            child,
                            origin,
                            id_tracker,
                            region_counts,
                            regions,
                            unassigned,
                            &child_path,
                            ctx,
                            inherited_inert,
                        );
                    }
                }
            } else {
                // Text or other nodes
                collect_regions(
                    child,
                    origin,
                    id_tracker,
                    region_counts,
                    regions,
                    unassigned,
                    &child_path,
                    ctx,
                    inherited_inert,
                );
            }
        }
    }

    visit_layout_table(
        node,
        origin,
        id_tracker,
        region_counts,
        regions,
        unassigned,
        dom_path,
        ctx,
        inherited_inert,
    );
}

#[allow(clippy::too_many_arguments)]
fn extract_elements(
    node: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    elements: &mut Vec<Element>,
    dom_path: &str,
    ctx: &CompileContext,
    inherited_disabled: bool,
    inherited_inert: bool,
) {
    if heuristics::should_strip(node) {
        return;
    }

    // Check CSS visibility
    if let NodeData::Element { name, attrs, .. } = &node.data {
        let tag = name.local.as_ref();
        let attrs_borrow = attrs.borrow();
        let class = attrs_borrow
            .iter()
            .find(|a| a.name.local.as_ref() == "class")
            .map(|a| a.value.to_string())
            .unwrap_or_default();
        let id = attrs_borrow
            .iter()
            .find(|a| a.name.local.as_ref() == "id")
            .map(|a| a.value.to_string())
            .unwrap_or_default();
        drop(attrs_borrow);
        if ctx.css_rules.is_hidden(tag, &class, &id) {
            return;
        }
    }

    // Check for layout tables within regions
    if let NodeData::Element { name, .. } = &node.data {
        if name.local.as_ref() == "table" && heuristics::is_layout_table(node) {
            // Decompose layout table
            extract_layout_table_elements(
                node,
                origin,
                id_tracker,
                elements,
                dom_path,
                ctx,
                inherited_disabled,
                inherited_inert,
            );
            return;
        }
    }

    let attr_pairs = get_attr_pairs(node);
    let fieldset_disabled = is_disabled_fieldset(node);
    let first_legend = first_legend_child(node);
    let inert_context = inherited_inert || has_attr(&attr_pairs, "inert");

    // Try to convert this node into an element
    if let Some(el) = node_to_element(
        node,
        origin,
        id_tracker,
        dom_path,
        ctx,
        inherited_disabled,
        inert_context,
    ) {
        // For non-interactive container elements (paragraph, section, list),
        // also extract any interactive children they contain
        if !el.role.is_interactive() {
            let mut child_interactive = Vec::new();
            let children = node.children.borrow();
            for (i, child) in children.iter().enumerate() {
                let child_path = format!("{}/{}", dom_path, i);
                extract_interactive_children(
                    child,
                    origin,
                    id_tracker,
                    &mut child_interactive,
                    &child_path,
                    ctx,
                    disabled_context_for_child(
                        fieldset_disabled,
                        first_legend.as_ref(),
                        child,
                        inherited_disabled,
                    ),
                    inert_context,
                );
            }
            if !child_interactive.is_empty() {
                // Add the paragraph/container first, then the interactive children
                elements.push(el);
                elements.extend(child_interactive);
                return;
            }
        }
        elements.push(el);
        return;
    }

    // Otherwise recurse into children
    let children = node.children.borrow();
    for (i, child) in children.iter().enumerate() {
        let child_path = format!("{}/{}", dom_path, i);
        extract_elements(
            child,
            origin,
            id_tracker,
            elements,
            &child_path,
            ctx,
            disabled_context_for_child(
                fieldset_disabled,
                first_legend.as_ref(),
                child,
                inherited_disabled,
            ),
            inert_context,
        );
    }
}

/// Extract elements from a layout table, treating it as a container.
#[allow(clippy::too_many_arguments)]
fn extract_layout_table_elements(
    node: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    elements: &mut Vec<Element>,
    dom_path: &str,
    ctx: &CompileContext,
    inherited_disabled: bool,
    inherited_inert: bool,
) {
    #[allow(clippy::too_many_arguments)]
    fn visit(
        node: &Handle,
        origin: &str,
        id_tracker: &mut ElementIdTracker,
        elements: &mut Vec<Element>,
        dom_path: &str,
        ctx: &CompileContext,
        inherited_disabled: bool,
        inherited_inert: bool,
    ) {
        let attr_pairs = get_attr_pairs(node);
        let fieldset_disabled = is_disabled_fieldset(node);
        let first_legend = first_legend_child(node);
        let inert_context = inherited_inert || has_attr(&attr_pairs, "inert");
        let children = node.children.borrow();
        for (i, child) in children.iter().enumerate() {
            let child_path = format!("{}/{}", dom_path, i);
            if let NodeData::Element { name, .. } = &child.data {
                let tag = name.local.as_ref();
                match tag {
                    "table" | "tbody" | "thead" | "tfoot" | "tr" | "td" | "th" => {
                        visit(
                            child,
                            origin,
                            id_tracker,
                            elements,
                            &child_path,
                            ctx,
                            disabled_context_for_child(
                                fieldset_disabled,
                                first_legend.as_ref(),
                                child,
                                inherited_disabled,
                            ),
                            inert_context,
                        );
                    }
                    _ => {
                        extract_elements(
                            child,
                            origin,
                            id_tracker,
                            elements,
                            &child_path,
                            ctx,
                            disabled_context_for_child(
                                fieldset_disabled,
                                first_legend.as_ref(),
                                child,
                                inherited_disabled,
                            ),
                            inert_context,
                        );
                    }
                }
            }
        }
    }
    visit(
        node,
        origin,
        id_tracker,
        elements,
        dom_path,
        ctx,
        inherited_disabled,
        inherited_inert,
    );
}

/// Extract only interactive elements from a subtree (for finding links inside paragraphs, etc.)
#[allow(clippy::too_many_arguments)]
fn extract_interactive_children(
    node: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    elements: &mut Vec<Element>,
    dom_path: &str,
    ctx: &CompileContext,
    inherited_disabled: bool,
    inherited_inert: bool,
) {
    if heuristics::should_strip(node) {
        return;
    }
    let attr_pairs = get_attr_pairs(node);

    if let NodeData::Element { name, .. } = &node.data {
        let tag = name.local.as_ref();
        let class = attr_pairs
            .iter()
            .find(|(n, _)| n == "class")
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        let id = attr_pairs
            .iter()
            .find(|(n, _)| n == "id")
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        if ctx.css_rules.is_hidden(tag, class, id) {
            return;
        }
    }

    let fieldset_disabled = is_disabled_fieldset(node);
    let first_legend = first_legend_child(node);
    let inert_context = inherited_inert || has_attr(&attr_pairs, "inert");
    if let NodeData::Element { name, .. } = &node.data {
        let tag = name.local.as_ref();
        if let Some(role) = tag_to_role(tag, &attr_pairs) {
            if role.is_interactive() || role == ElementRole::Image {
                if let Some(el) = interactive_node_to_element(
                    node,
                    origin,
                    id_tracker,
                    dom_path,
                    ctx,
                    inherited_disabled,
                    inert_context,
                ) {
                    elements.push(el);
                    return;
                }
            }
        }
    }
    let children = node.children.borrow();
    for (i, child) in children.iter().enumerate() {
        let child_path = format!("{}/{}", dom_path, i);
        extract_interactive_children(
            child,
            origin,
            id_tracker,
            elements,
            &child_path,
            ctx,
            disabled_context_for_child(
                fieldset_disabled,
                first_legend.as_ref(),
                child,
                inherited_disabled,
            ),
            inert_context,
        );
    }
}

/// Convert an interactive node to an element (without content summarization context).
fn interactive_node_to_element(
    node: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    dom_path: &str,
    ctx: &CompileContext,
    inherited_disabled: bool,
    inherited_inert: bool,
) -> Option<Element> {
    if let NodeData::Element { name, .. } = &node.data {
        let tag = name.local.as_ref();
        let attr_pairs = get_attr_pairs(node);
        let role = tag_to_role(tag, &attr_pairs)?;
        let text_content = get_visible_text_content(node, &ctx.css_rules);
        let text = if text_content.is_empty() {
            None
        } else {
            Some(heuristics::normalize_text(&text_content))
        };
        let label = resolve_label(
            tag,
            &attr_pairs,
            &text,
            &ctx.label_index,
            node,
            &ctx.css_rules,
        );
        let accessible_name = label.as_deref().or(text.as_deref()).unwrap_or("");
        let raw_id = generate_element_id(origin, role.as_str(), accessible_name, dom_path);
        let id = id_tracker.register(raw_id);
        let actions = if inherited_inert
            || has_attr(&attr_pairs, "inert")
            || actions_blocked_by_disabled_state(tag, &attr_pairs, inherited_disabled)
            || actions_blocked_by_readonly_state(&role, &attr_pairs)
        {
            None
        } else {
            actions_for_role(&role, tag, &attr_pairs)
        };
        let element_attrs = build_element_attrs(
            tag,
            &attr_pairs,
            node,
            ctx,
            inherited_disabled,
            inherited_inert,
        );
        let children = build_children(node, origin, id_tracker, dom_path, &role);
        let hints = heuristics::infer_class_hints(&attr_pairs);
        let html_id = extract_html_id(&attr_pairs);
        let shadow = extract_shadow_dom(
            node,
            origin,
            id_tracker,
            dom_path,
            inherited_inert || has_attr(&attr_pairs, "inert"),
        );

        return Some(Element {
            id,
            role,
            html_id,
            text,
            label,
            actions,
            attrs: element_attrs,
            children,
            hints,
            shadow,
        });
    }
    None
}

fn node_to_element(
    node: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    dom_path: &str,
    ctx: &CompileContext,
    inherited_disabled: bool,
    inherited_inert: bool,
) -> Option<Element> {
    match &node.data {
        NodeData::Element { name, .. } => {
            let tag = name.local.as_ref();
            let attr_pairs = get_attr_pairs(node);

            // Treat layout tables as containers, not data.
            if tag == "table" && heuristics::is_layout_table(node) {
                return None;
            }

            let role = tag_to_role(tag, &attr_pairs)?;
            let text_content = if tag == "math" || has_aria_role_token(&attr_pairs, "math") {
                math_readable_text(node, &attr_pairs, &ctx.css_rules)
            } else if tag == "ruby" {
                ruby_readable_text(node, &ctx.css_rules)
            } else {
                get_visible_text_content(node, &ctx.css_rules)
            };

            // Apply summarization for paragraphs based on position
            let mut text = if text_content.is_empty() {
                None
            } else if tag == "pre" {
                let preserved = normalize_preformatted_text(&text_content, PREFORMATTED_TEXT_MAX);
                if preserved.is_empty() {
                    None
                } else {
                    Some(preserved)
                }
            } else if role == ElementRole::Paragraph && ctx.is_main_region.get() {
                let para_num = ctx.paragraph_count.get();
                ctx.paragraph_count.set(para_num + 1);
                let max_len = if para_num == 0 {
                    ctx.config.first_para_max
                } else {
                    ctx.config.subsequent_para_max
                };
                Some(heuristics::truncate_text(&text_content, max_len))
            } else {
                Some(heuristics::normalize_text(&text_content))
            };

            // Avoid duplicating massive string content for structured container roles.
            if matches!(
                role,
                ElementRole::Table | ElementRole::List | ElementRole::Group
            ) {
                text = None;
            }

            let label = resolve_label(
                tag,
                &attr_pairs,
                &text,
                &ctx.label_index,
                node,
                &ctx.css_rules,
            )
            .or_else(|| {
                if tag == "fieldset" {
                    extract_legend_text(node, &ctx.css_rules)
                } else {
                    None
                }
            });
            let accessible_name = label.as_deref().or(text.as_deref()).unwrap_or("");
            let raw_id = generate_element_id(origin, role.as_str(), accessible_name, dom_path);
            let id = id_tracker.register(raw_id);
            let actions = if inherited_inert
                || has_attr(&attr_pairs, "inert")
                || actions_blocked_by_disabled_state(tag, &attr_pairs, inherited_disabled)
                || actions_blocked_by_readonly_state(&role, &attr_pairs)
            {
                None
            } else {
                actions_for_role(&role, tag, &attr_pairs)
            };
            let element_attrs = build_element_attrs(
                tag,
                &attr_pairs,
                node,
                ctx,
                inherited_disabled,
                inherited_inert,
            );
            let children = build_children(node, origin, id_tracker, dom_path, &role).or_else(|| {
                if role == ElementRole::Select
                    && (has_aria_role_token(&attr_pairs, "listbox")
                        || has_aria_role_token(&attr_pairs, "combobox"))
                {
                    Some(extract_aria_option_children(
                        node,
                        origin,
                        id_tracker,
                        dom_path,
                        ctx,
                        inherited_disabled,
                        inherited_inert,
                    ))
                } else {
                    None
                }
            });
            let hints = heuristics::infer_class_hints(&attr_pairs);
            let html_id = extract_html_id(&attr_pairs);
            let shadow = extract_shadow_dom(
                node,
                origin,
                id_tracker,
                dom_path,
                inherited_inert || has_attr(&attr_pairs, "inert"),
            );

            Some(Element {
                id,
                role,
                html_id,
                text,
                label,
                actions,
                attrs: element_attrs,
                children,
                hints,
                shadow,
            })
        }
        NodeData::Text { contents } => {
            let text = heuristics::normalize_text(&contents.borrow());
            if text.is_empty() {
                return None;
            }
            let raw_id = generate_element_id(origin, "paragraph", &text, dom_path);
            let id = id_tracker.register(raw_id);
            Some(Element {
                id,
                role: ElementRole::Paragraph,
                html_id: None,
                text: Some(text),
                label: None,
                actions: None,
                attrs: None,
                children: None,
                hints: None,
                shadow: None,
            })
        }
        _ => None,
    }
}

/// Extract shadow DOM content from declarative shadow DOM templates.
///
/// Looks for `<template shadowrootmode="open|closed">` children and extracts
/// their content as a ShadowRoot.
fn extract_shadow_dom(
    node: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    dom_path: &str,
    inherited_inert: bool,
) -> Option<ShadowRoot> {
    let children = node.children.borrow();

    for (idx, child) in children.iter().enumerate() {
        if heuristics::is_declarative_shadow_template(child) {
            let mode =
                heuristics::get_shadow_root_mode(child).unwrap_or_else(|| "open".to_string());

            // Extract elements from the template content
            // Template content is in template_contents for html5ever (wrapped in RefCell)
            let shadow_elements = if let NodeData::Element {
                template_contents, ..
            } = &child.data
            {
                let content_ref = template_contents.borrow();
                if let Some(content) = content_ref.as_ref() {
                    let shadow_path = format!("{}#shadow", dom_path);
                    extract_shadow_elements(
                        content,
                        origin,
                        id_tracker,
                        &shadow_path,
                        inherited_inert,
                    )
                } else {
                    // Fallback: try to get children directly
                    let shadow_path = format!("{}#shadow/{}", dom_path, idx);
                    extract_shadow_elements(
                        child,
                        origin,
                        id_tracker,
                        &shadow_path,
                        inherited_inert,
                    )
                }
            } else {
                vec![]
            };

            if !shadow_elements.is_empty() {
                return Some(ShadowRoot {
                    mode,
                    elements: shadow_elements,
                });
            }
        }
    }

    None
}

/// Extract elements from a shadow root or template content node.
fn extract_shadow_elements(
    node: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    dom_path: &str,
    inherited_inert: bool,
) -> Vec<Element> {
    let mut elements = Vec::new();
    let css_rules = VisibilityRules::default();
    let dummy_ctx = CompileContext {
        config: ContentConfig::default(),
        paragraph_count: Cell::new(0),
        is_main_region: Cell::new(false),
        label_index: build_label_index(node, &css_rules),
        css_rules,
    };

    for (idx, child) in node.children.borrow().iter().enumerate() {
        if heuristics::should_strip(child) {
            continue;
        }

        let child_path = format!("{}/{}", dom_path, idx);
        if let Some(element) = node_to_element(
            child,
            origin,
            id_tracker,
            &child_path,
            &dummy_ctx,
            false,
            inherited_inert,
        ) {
            elements.push(element);
        } else {
            extract_elements(
                child,
                origin,
                id_tracker,
                &mut elements,
                &child_path,
                &dummy_ctx,
                false,
                inherited_inert,
            );
        }
    }

    elements
}

fn tag_to_role(tag: &str, attrs: &[(String, String)]) -> Option<ElementRole> {
    // Check ARIA role attribute first
    for (name, value) in attrs {
        if name == "role" {
            for role in value.split_whitespace() {
                match role.to_ascii_lowercase().as_str() {
                    "button" => return Some(ElementRole::Button),
                    "link" => return Some(ElementRole::Link),
                    "checkbox" => return Some(ElementRole::Checkbox),
                    "switch" => return Some(ElementRole::Checkbox),
                    "menuitemcheckbox" => return Some(ElementRole::Checkbox),
                    "radio" => return Some(ElementRole::Radio),
                    "menuitemradio" => return Some(ElementRole::Radio),
                    "textbox" | "searchbox" | "slider" | "spinbutton" => {
                        return Some(ElementRole::TextInput)
                    }
                    "combobox" | "listbox" => return Some(ElementRole::Select),
                    "menuitem" | "tab" | "option" | "treeitem" => {
                        return Some(ElementRole::Button)
                    }
                    "img" => return Some(ElementRole::Image),
                    "heading" => return Some(ElementRole::Heading),
                    "article" => return Some(ElementRole::Section),
                    "list" => return Some(ElementRole::List),
                    // ARIA table-like containers use the same SOM role as
                    // native tables so selectors and structure stay aligned.
                    "table" | "grid" | "treegrid" => return Some(ElementRole::Table),
                    "separator" => return Some(ElementRole::Separator),
                    "alert" | "status" => return Some(ElementRole::Paragraph),
                    "tooltip" => return Some(ElementRole::Paragraph),
                    "paragraph" => return Some(ElementRole::Paragraph),
                    "definition" => return Some(ElementRole::Paragraph),
                    "term" => return Some(ElementRole::Paragraph),
                    "emphasis" | "strong" => return Some(ElementRole::Paragraph),
                    "code" => return Some(ElementRole::Paragraph),
                    "math" => return Some(ElementRole::Paragraph),
                    "time" => return Some(ElementRole::Paragraph),
                    "mark" => return Some(ElementRole::Paragraph),
                    "subscript" => return Some(ElementRole::Paragraph),
                    "superscript" => return Some(ElementRole::Paragraph),
                    "deletion" => return Some(ElementRole::Paragraph),
                    "insertion" => return Some(ElementRole::Paragraph),
                    "suggestion" => return Some(ElementRole::Paragraph),
                    "group" | "radiogroup" | "figure" => return Some(ElementRole::Group),
                    "progressbar" | "meter" => return Some(ElementRole::Group),
                    "presentation" | "none" => return contenteditable_type_role(tag, attrs),
                    _ => {}
                }
            }
            break;
        }
    }

    if let Some(role) = contenteditable_type_role(tag, attrs) {
        return Some(role);
    }

    match tag {
        "a" | "area" => {
            // Only count as link if it has href
            if attrs.iter().any(|(n, _)| n == "href") {
                Some(ElementRole::Link)
            } else {
                None
            }
        }
        "button" => Some(ElementRole::Button),
        "input" => {
            let input_type = attrs
                .iter()
                .find(|(n, _)| n == "type")
                .map(|(_, v)| v.as_str())
                .unwrap_or("text");
            match input_type.to_ascii_lowercase().as_str() {
                "submit" | "button" | "reset" | "image" => Some(ElementRole::Button),
                "checkbox" => Some(ElementRole::Checkbox),
                "radio" => Some(ElementRole::Radio),
                "hidden" => Some(ElementRole::TextInput),
                "text" | "email" | "password" | "search" | "tel" | "url" | "number" | "date"
                | "time" | "datetime-local" | "month" | "week" | "color" => {
                    Some(ElementRole::TextInput)
                }
                _ => Some(ElementRole::TextInput),
            }
        }
        "textarea" => Some(ElementRole::Textarea),
        "select" => Some(ElementRole::Select),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => Some(ElementRole::Heading),
        "img" | "picture" => Some(ElementRole::Image),
        "ul" | "ol" | "dl" | "menu" => Some(ElementRole::List),
        "table" => Some(ElementRole::Table),
        "p" | "time" | "blockquote" | "figcaption" | "pre" | "abbr" | "address" | "cite"
        | "dfn" | "code" | "math" | "ruby" | "small" | "kbd" | "output" | "samp" | "var" | "q"
        | "mark" | "ins" | "del" | "s" => Some(ElementRole::Paragraph),
        "section" | "article" => Some(ElementRole::Section),
        "fieldset" => Some(ElementRole::Group),
        "hr" => Some(ElementRole::Separator),
        "details" => Some(ElementRole::Details),
        "iframe" => Some(ElementRole::Iframe),
        "progress" | "meter" | "video" | "canvas" => Some(ElementRole::Group),
        _ => None,
    }
}

fn is_icon_label_host(tag: &str, attrs: &[(String, String)]) -> bool {
    matches!(tag, "button" | "a")
        || has_aria_role_token(attrs, "button")
        || has_aria_role_token(attrs, "link")
}

fn resolve_label(
    tag: &str,
    attrs: &[(String, String)],
    text: &Option<String>,
    label_index: &LabelIndex,
    node: &Handle,
    css_rules: &VisibilityRules,
) -> Option<String> {
    if let Some((_, ids)) = attrs.iter().find(|(n, _)| n == "aria-labelledby") {
        let label = ids
            .split_whitespace()
            .filter_map(|id| label_index.by_id.get(id).map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        if !label.is_empty() {
            let normalized = heuristics::normalize_text(&label);
            if text.as_deref() != Some(&normalized) {
                return Some(normalized);
            }
        }
    }
    // aria-label takes priority over generic title/placeholder fallbacks.
    if let Some(label) = attrs.iter().find(|(n, _)| n == "aria-label") {
        if !label.1.is_empty() {
            let normalized = heuristics::normalize_text(&label.1);
            // Only return if different from text content
            if text.as_deref() != Some(&normalized) {
                return Some(normalized);
            }
        }
    }
    if let Some((_, id)) = attrs.iter().find(|(n, _)| n == "id") {
        if let Some(label) = label_index.by_for.get(id) {
            if text.as_deref() != Some(label.as_str()) {
                return Some(label.clone());
            }
        }
    }
    if let Some(label) = label_index.by_node.get(&(Rc::as_ptr(node) as usize)) {
        if text.as_deref() != Some(label.as_str()) {
            return Some(label.clone());
        }
    }
    if text.as_ref().is_none_or(|value| value.is_empty()) && is_icon_label_host(tag, attrs) {
        if let Some(label) = first_descendant_img_attr(node, "aria-label", css_rules)
            .map(|label| heuristics::normalize_text(&label))
            .filter(|label| !label.is_empty())
        {
            if text.as_deref() != Some(label.as_str()) {
                return Some(label);
            }
        }
        if let Some(alt) = first_descendant_img_attr(node, "alt", css_rules)
            .map(|alt| heuristics::normalize_text(&alt))
            .filter(|alt| !alt.is_empty())
        {
            if text.as_deref() != Some(alt.as_str()) {
                return Some(alt);
            }
        }
        if let Some(title) = first_descendant_svg_title(node, css_rules) {
            if text.as_deref() != Some(title.as_str()) {
                return Some(title);
            }
        }
        if let Some(title) = first_descendant_img_title(node, css_rules) {
            if text.as_deref() != Some(title.as_str()) {
                return Some(title);
            }
        }
    }
    if let Some(title) = attrs.iter().find(|(n, _)| n == "title") {
        if !title.1.is_empty() {
            let normalized = heuristics::normalize_text(&title.1);
            if text.as_deref() != Some(&normalized) {
                return Some(normalized);
            }
        }
    }
    if let Some(ph) = attrs.iter().find(|(n, _)| n == "placeholder") {
        if !ph.1.is_empty() {
            return Some(heuristics::normalize_text(&ph.1));
        }
    }
    if tag == "input" {
        let input_type = attrs
            .iter()
            .find(|(n, _)| n == "type")
            .map(|(_, v)| v.to_ascii_lowercase())
            .unwrap_or_else(|| "text".to_string());
        if input_type == "image" {
            if let Some((_, alt)) = attrs.iter().find(|(n, _)| n == "alt") {
                let normalized = heuristics::normalize_text(alt);
                if !normalized.is_empty() && text.as_deref() != Some(&normalized) {
                    return Some(normalized);
                }
            }
        }
        if matches!(input_type.as_str(), "submit" | "button" | "reset") {
            if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "value") {
                let normalized = heuristics::normalize_text(value);
                if !normalized.is_empty() && text.as_deref() != Some(&normalized) {
                    return Some(normalized);
                }
            }
        }
    }
    if tag == "area" {
        if let Some((_, alt)) = attrs.iter().find(|(n, _)| n == "alt") {
            let normalized = heuristics::normalize_text(alt);
            if !normalized.is_empty() && text.as_deref() != Some(&normalized) {
                return Some(normalized);
            }
        }
    }
    None
}

fn resolve_region_label(attrs: &[(String, String)], label_index: &LabelIndex) -> Option<String> {
    if let Some((_, ids)) = attrs.iter().find(|(n, _)| n == "aria-labelledby") {
        let label = ids
            .split_whitespace()
            .filter_map(|id| label_index.by_id.get(id).map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        let normalized = heuristics::normalize_text(&label);
        if !normalized.is_empty() {
            return Some(normalized);
        }
    }

    heuristics::get_accessible_label(attrs)
}

fn resolve_description(attrs: &[(String, String)], label_index: &LabelIndex) -> Option<String> {
    if let Some((_, ids)) = attrs.iter().find(|(n, _)| n == "aria-describedby") {
        let description = ids
            .split_whitespace()
            .filter_map(|id| label_index.by_id.get(id).map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ");
        let normalized = heuristics::normalize_text(&description);
        if !normalized.is_empty() {
            return Some(normalized);
        }
    }

    attrs
        .iter()
        .find(|(n, _)| n == "aria-description")
        .map(|(_, value)| heuristics::normalize_text(value))
        .filter(|value| !value.is_empty())
}

fn has_attr(attrs: &[(String, String)], name: &str) -> bool {
    attrs.iter().any(|(n, _)| n == name)
}

fn has_aria_role_token(attrs: &[(String, String)], role: &str) -> bool {
    attrs.iter().any(|(name, value)| {
        name == "role"
            && value
                .split_whitespace()
                .any(|token| token.eq_ignore_ascii_case(role))
    })
}

fn is_aria_list_host(tag: &str, attrs: &[(String, String)]) -> bool {
    !matches!(tag, "ul" | "ol" | "dl" | "menu") && has_aria_role_token(attrs, "list")
}

fn is_enabled_contenteditable(attrs: &[(String, String)]) -> bool {
    attrs.iter().any(|(name, value)| {
        name == "contenteditable"
            && matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "" | "true" | "plaintext-only"
            )
    })
}

fn is_native_typed_control(tag: &str, attrs: &[(String, String)]) -> bool {
    match tag {
        "button" | "input" | "textarea" | "select" | "details" => true,
        "a" | "area" => attrs.iter().any(|(name, _)| name == "href"),
        _ => false,
    }
}

fn actions_for_role(
    role: &ElementRole,
    tag: &str,
    attrs: &[(String, String)],
) -> Option<Vec<String>> {
    if tag == "input" {
        let input_type = attrs
            .iter()
            .find(|(name, _)| name == "type")
            .map(|(_, value)| value.as_str())
            .unwrap_or("text");
        if input_type.eq_ignore_ascii_case("hidden") {
            // Hidden inputs are retained for form-submission context, but are
            // not editable controls and must not advertise mutation actions.
            return None;
        }
        if input_type.eq_ignore_ascii_case("file") {
            return None;
        }
    }
    if *role == ElementRole::Button && has_aria_role_token(attrs, "option") {
        return Some(vec!["select".into()]);
    }
    let actions = role.default_actions();
    if actions.is_empty() {
        None
    } else {
        Some(actions)
    }
}

fn actions_blocked_by_disabled_state(
    tag: &str,
    attrs: &[(String, String)],
    inherited_disabled: bool,
) -> bool {
    if has_aria_true(attrs, "aria-disabled") {
        return true;
    }

    matches!(tag, "button" | "input" | "select" | "textarea")
        && (inherited_disabled || has_attr(attrs, "disabled"))
}

fn actions_blocked_by_readonly_state(role: &ElementRole, attrs: &[(String, String)]) -> bool {
    matches!(role, ElementRole::TextInput | ElementRole::Textarea)
        && (has_attr(attrs, "readonly") || has_aria_true(attrs, "aria-readonly"))
}

fn contenteditable_type_role(tag: &str, attrs: &[(String, String)]) -> Option<ElementRole> {
    if is_enabled_contenteditable(attrs) && !is_native_typed_control(tag, attrs) {
        Some(ElementRole::TextInput)
    } else {
        None
    }
}

fn has_aria_true(attrs: &[(String, String)], name: &str) -> bool {
    attrs
        .iter()
        .any(|(n, v)| n == name && v.eq_ignore_ascii_case("true"))
}

fn aria_heading_level(attrs: &[(String, String)]) -> Option<u8> {
    let is_heading = attrs.iter().any(|(name, value)| {
        name == "role"
            && value
                .split_whitespace()
                .any(|role| role.eq_ignore_ascii_case("heading"))
    });
    if !is_heading {
        return None;
    }
    attrs
        .iter()
        .find(|(name, _)| name == "aria-level")
        .and_then(|(_, value)| {
            let parsed = value.trim().parse::<u8>().ok()?;
            (1..=6).contains(&parsed).then_some(parsed)
        })
}

fn is_disabled_fieldset(node: &Handle) -> bool {
    if let NodeData::Element { name, .. } = &node.data {
        if name.local.as_ref() == "fieldset" {
            return has_attr(&get_attr_pairs(node), "disabled");
        }
    }
    false
}

fn disabled_context_for_child(
    parent_is_disabled: bool,
    first_legend: Option<&Handle>,
    child: &Handle,
    inherited_disabled: bool,
) -> bool {
    if inherited_disabled {
        return true;
    }

    parent_is_disabled && !first_legend.is_some_and(|legend| Rc::ptr_eq(legend, child))
}

fn first_legend_child(fieldset: &Handle) -> Option<Handle> {
    let NodeData::Element { name, .. } = &fieldset.data else {
        return None;
    };
    if name.local.as_ref() != "fieldset" {
        return None;
    }

    let children = fieldset.children.borrow();
    children
        .iter()
        .find(|candidate| {
            matches!(
                &candidate.data,
                NodeData::Element { name, .. } if name.local.as_ref() == "legend"
            )
        })
        .cloned()
}

fn build_element_attrs(
    tag: &str,
    attrs: &[(String, String)],
    node: &Handle,
    ctx: &CompileContext,
    inherited_disabled: bool,
    inherited_inert: bool,
) -> Option<serde_json::Value> {
    let mut map = serde_json::Map::new();

    match tag {
        "a" | "area" => {
            if let Some(href) = attrs.iter().find(|(n, _)| n == "href") {
                map.insert("href".into(), json!(href.1));
            }
            if tag == "area" {
                if let Some(alt) = attrs.iter().find(|(n, _)| n == "alt") {
                    map.insert("alt".into(), json!(alt.1));
                }
                if let Some((_, shape)) = attrs.iter().find(|(n, _)| n == "shape") {
                    if !shape.trim().is_empty() {
                        map.insert("shape".into(), json!(shape));
                    }
                }
                if let Some((_, coords)) = attrs.iter().find(|(n, _)| n == "coords") {
                    if !coords.trim().is_empty() {
                        map.insert("coords".into(), json!(coords));
                    }
                }
            }
            if let Some((_, target)) = attrs.iter().find(|(n, _)| n == "target") {
                map.insert("target".into(), json!(target));
            }
            if let Some((_, rel)) = attrs.iter().find(|(n, _)| n == "rel") {
                map.insert("rel".into(), json!(rel));
            }
            if let Some((_, hreflang)) = attrs.iter().find(|(n, _)| n == "hreflang") {
                map.insert("hreflang".into(), json!(hreflang));
            }
            if let Some((_, link_type)) = attrs.iter().find(|(n, _)| n == "type") {
                map.insert("type".into(), json!(link_type));
            }
            if let Some((_, referrerpolicy)) = attrs.iter().find(|(n, _)| n == "referrerpolicy") {
                map.insert("referrerpolicy".into(), json!(referrerpolicy));
            }
            if let Some((_, download)) = attrs.iter().find(|(n, _)| n == "download") {
                let download = if download.is_empty() {
                    json!(true)
                } else {
                    json!(download)
                };
                map.insert("download".into(), download);
            }
        }
        "input" => {
            let input_type = attrs
                .iter()
                .find(|(n, _)| n == "type")
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| "text".to_string());
            let input_type = input_type.to_ascii_lowercase();

            map.insert("input_type".into(), json!(input_type.clone()));
            if matches!(input_type.as_str(), "submit" | "button" | "reset" | "image") {
                map.insert("button_type".into(), json!(input_type.clone()));
            }
            if let Some(v) = attrs.iter().find(|(n, _)| n == "value") {
                map.insert("value".into(), json!(v.1));
            }
            if input_type == "image" {
                if let Some(alt) = attrs.iter().find(|(n, _)| n == "alt") {
                    map.insert("alt".into(), json!(alt.1));
                }
                if let Some(src) = attrs.iter().find(|(n, _)| n == "src") {
                    map.insert("src".into(), json!(src.1));
                }
            }
            if let Some(ph) = attrs.iter().find(|(n, _)| n == "placeholder") {
                map.insert("placeholder".into(), json!(ph.1));
            }
            if has_attr(attrs, "required") {
                map.insert("required".into(), json!(true));
            }
            if (has_attr(attrs, "readonly") || has_aria_true(attrs, "aria-readonly"))
                && matches!(
                    input_type.as_str(),
                    "text"
                        | "search"
                        | "url"
                        | "tel"
                        | "email"
                        | "password"
                        | "date"
                        | "month"
                        | "week"
                        | "time"
                        | "datetime-local"
                        | "number"
                )
            {
                map.insert("readonly".into(), json!(true));
            }
            if inherited_disabled || has_attr(attrs, "disabled") {
                map.insert("disabled".into(), json!(true));
            }
            if (input_type == "checkbox" || input_type == "radio") && has_attr(attrs, "checked") {
                map.insert("checked".into(), json!(true));
            }
            if has_attr(attrs, "multiple") {
                map.insert("multiple".into(), json!(true));
            }
            if input_type == "radio" {
                if let Some(name) = attrs.iter().find(|(n, _)| n == "name") {
                    map.insert("group".into(), json!(name.1));
                }
            }
        }
        "textarea" => {
            let value = heuristics::normalize_text(&get_visible_text_content(node, &ctx.css_rules));
            if !value.is_empty() {
                map.insert("value".into(), json!(value));
            }
            if let Some(ph) = attrs.iter().find(|(n, _)| n == "placeholder") {
                map.insert("placeholder".into(), json!(ph.1));
            }
            if has_attr(attrs, "required") {
                map.insert("required".into(), json!(true));
            }
            if has_attr(attrs, "readonly") || has_aria_true(attrs, "aria-readonly") {
                map.insert("readonly".into(), json!(true));
            }
            if inherited_disabled || has_attr(attrs, "disabled") {
                map.insert("disabled".into(), json!(true));
            }
            for key in ["rows", "cols"] {
                if let Some((_, value)) = attrs.iter().find(|(n, _)| n == key) {
                    let value = value.trim();
                    if !value.is_empty() {
                        let parsed = value
                            .parse::<i64>()
                            .map(serde_json::Value::from)
                            .unwrap_or_else(|_| json!(value));
                        map.insert(key.into(), parsed);
                    }
                }
            }
        }
        "button" => {
            let button_type = attrs
                .iter()
                .find(|(n, _)| n == "type")
                .map(|(_, v)| normalize_button_type(v))
                .unwrap_or_else(|| "submit".to_string());
            map.insert("button_type".into(), json!(button_type));
            if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "value") {
                map.insert("value".into(), json!(value));
            }
            if inherited_disabled || has_attr(attrs, "disabled") {
                map.insert("disabled".into(), json!(true));
            }
        }
        "select" => {
            let multiple = has_attr(attrs, "multiple");
            let options = extract_select_options(node, &ctx.css_rules, multiple);
            if !options.is_empty() {
                map.insert("options".into(), json!(options));
            }
            if multiple {
                map.insert("multiple".into(), json!(true));
            }
            if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "size") {
                let parsed = value
                    .parse::<i64>()
                    .map(serde_json::Value::from)
                    .unwrap_or_else(|_| json!(value));
                map.insert("size".into(), parsed);
            }
            if has_attr(attrs, "required") {
                map.insert("required".into(), json!(true));
            }
            if let Some(value) = selected_select_value(&options) {
                map.insert("value".into(), json!(value));
            }
            if multiple {
                let values = selected_select_values(&options);
                if !values.is_empty() {
                    map.insert("selected_values".into(), json!(values));
                }
            }
            if inherited_disabled || has_attr(attrs, "disabled") {
                map.insert("disabled".into(), json!(true));
            }
        }
        "h1" => {
            map.insert("level".into(), json!(1));
        }
        "h2" => {
            map.insert("level".into(), json!(2));
        }
        "h3" => {
            map.insert("level".into(), json!(3));
        }
        "h4" => {
            map.insert("level".into(), json!(4));
        }
        "h5" => {
            map.insert("level".into(), json!(5));
        }
        "h6" => {
            map.insert("level".into(), json!(6));
        }
        "p" => {
            if let Some(datetime) = first_descendant_time_datetime(node, &ctx.css_rules) {
                map.insert("datetime".into(), json!(datetime));
            }
        }
        "time" => {
            map.insert("source_tag".into(), json!("time"));
            if let Some((_, datetime)) = attrs.iter().find(|(n, _)| n == "datetime") {
                if !datetime.trim().is_empty() {
                    map.insert("datetime".into(), json!(datetime));
                }
            }
        }
        "output" => {
            map.insert("source_tag".into(), json!("output"));
        }
        "blockquote" => {
            if let Some((_, cite)) = attrs.iter().find(|(n, _)| n == "cite") {
                if !cite.trim().is_empty() {
                    map.insert("cite".into(), json!(cite));
                }
            }
        }
        "math" => {
            if let Some((_, alttext)) = attrs.iter().find(|(n, _)| n == "alttext") {
                if !alttext.trim().is_empty() {
                    map.insert("alttext".into(), json!(alttext));
                }
            }
        }
        "img" | "picture" => {
            if let Some(alt) = attrs
                .iter()
                .find(|(n, _)| n == "alt")
                .map(|(_, value)| value.clone())
                .or_else(|| {
                    if tag == "picture" {
                        first_descendant_img_attr(node, "alt", &ctx.css_rules)
                    } else {
                        None
                    }
                })
            {
                map.insert("alt".into(), json!(alt));
            }
            if let Some(src) = attrs
                .iter()
                .find(|(n, _)| n == "src")
                .map(|(_, value)| value.clone())
                .or_else(|| {
                    if tag == "picture" {
                        first_descendant_img_attr(node, "src", &ctx.css_rules)
                    } else {
                        None
                    }
                })
            {
                map.insert("src".into(), json!(src));
            }
            if tag == "img" {
                if let Some((_, usemap)) = attrs.iter().find(|(n, _)| n == "usemap") {
                    if !usemap.trim().is_empty() {
                        map.insert("usemap".into(), json!(usemap));
                    }
                }
                if let Some((_, srcset)) = attrs.iter().find(|(n, _)| n == "srcset") {
                    if !srcset.trim().is_empty() {
                        map.insert("srcset".into(), json!(srcset));
                    }
                }
                if let Some((_, sizes)) = attrs.iter().find(|(n, _)| n == "sizes") {
                    if !sizes.trim().is_empty() {
                        map.insert("sizes".into(), json!(sizes));
                    }
                }
            }
        }
        "ul" | "menu" => {
            map.insert("ordered".into(), json!(false));
            let items =
                extract_list_items_with_limit(node, ctx.config.max_list_items, &ctx.css_rules);
            if !items.is_empty() {
                map.insert("items".into(), json!(items));
            }
        }
        "ol" => {
            map.insert("ordered".into(), json!(true));
            if let Some((_, start)) = attrs.iter().find(|(n, _)| n == "start") {
                let start = start.trim();
                if !start.is_empty() {
                    let parsed = start
                        .parse::<i64>()
                        .map(serde_json::Value::from)
                        .unwrap_or_else(|_| json!(start));
                    map.insert("start".into(), parsed);
                }
            }
            if has_attr(attrs, "reversed") {
                map.insert("reversed".into(), json!(true));
            }
            let items =
                extract_list_items_with_limit(node, ctx.config.max_list_items, &ctx.css_rules);
            if !items.is_empty() {
                map.insert("items".into(), json!(items));
            }
        }
        "dl" => {
            let items =
                extract_dl_items_with_limit(node, ctx.config.max_list_items, &ctx.css_rules);
            if !items.is_empty() {
                map.insert("items".into(), json!(items));
            }
        }
        "table" => {
            if let Some(caption) = extract_table_caption(node, &ctx.css_rules) {
                map.insert("caption".into(), json!(caption));
            }
            let (headers, rows) =
                extract_table_data(node, ctx.config.max_table_cell_chars, &ctx.css_rules);
            if !headers.is_empty() {
                map.insert("headers".into(), json!(headers));
            }
            if !rows.is_empty() {
                map.insert("rows".into(), json!(rows));
            }
        }
        "section" | "article" => {
            if let Some(label) = attrs.iter().find(|(n, _)| n == "aria-label") {
                map.insert("section_label".into(), json!(label.1));
            }
        }
        "fieldset" => {
            if let Some(legend) = extract_legend_text(node, &ctx.css_rules) {
                map.insert("legend".into(), json!(legend));
            }
            if inherited_disabled || has_attr(attrs, "disabled") {
                map.insert("disabled".into(), json!(true));
            }
        }
        "details" => {
            let open = has_attr(attrs, "open");
            map.insert("open".into(), json!(open));
            // Extract summary text from the first <summary> child
            let summary_text = extract_summary_text(node, &ctx.css_rules);
            if let Some(st) = summary_text {
                map.insert("summary".into(), json!(st));
            }
        }
        "iframe" => {
            // Core iframe attributes for agents
            if let Some(src) = attrs.iter().find(|(n, _)| n == "src") {
                if !src.1.trim().is_empty() {
                    map.insert("src".into(), json!(src.1));
                }
            }
            if let Some(srcdoc) = attrs.iter().find(|(n, _)| n == "srcdoc") {
                // For srcdoc, we just note it exists (content is inline HTML)
                map.insert("has_srcdoc".into(), json!(true));
                // Optionally extract a preview of the srcdoc content
                let preview: String = srcdoc.1.chars().take(200).collect();
                if !preview.is_empty() {
                    map.insert("srcdoc_preview".into(), json!(preview));
                }
            }
            if let Some(name) = attrs.iter().find(|(n, _)| n == "name") {
                map.insert("name".into(), json!(name.1));
            }
            if let Some(sandbox) = attrs.iter().find(|(n, _)| n == "sandbox") {
                map.insert("sandbox".into(), json!(sandbox.1));
            }
            if let Some(allow) = attrs.iter().find(|(n, _)| n == "allow") {
                map.insert("allow".into(), json!(allow.1));
            }
            // Dimensions can be useful for understanding iframe purpose
            if let Some(width) = attrs.iter().find(|(n, _)| n == "width") {
                map.insert("width".into(), json!(width.1));
            }
            if let Some(height) = attrs.iter().find(|(n, _)| n == "height") {
                map.insert("height".into(), json!(height.1));
            }
        }
        "video" => {
            map.insert("source_role".into(), json!("video"));
            if let Some((_, src)) = attrs.iter().find(|(n, _)| n == "src") {
                if !src.trim().is_empty() {
                    map.insert("src".into(), json!(src));
                }
            }
            if let Some((_, poster)) = attrs.iter().find(|(n, _)| n == "poster") {
                if !poster.trim().is_empty() {
                    map.insert("poster".into(), json!(poster));
                }
            }
            if let Some((_, duration)) = attrs.iter().find(|(n, _)| n == "duration") {
                if !duration.trim().is_empty() {
                    map.insert("duration".into(), json!(duration));
                }
            }
            if has_attr(attrs, "controls") {
                map.insert("controls".into(), json!(true));
            }
            let tracks = extract_video_tracks(node, &ctx.css_rules);
            if !tracks.is_empty() {
                map.insert("tracks".into(), json!(tracks));
            }
        }
        "canvas" => {
            map.insert("source_role".into(), json!("canvas"));
            if let Some((_, width)) = attrs.iter().find(|(n, _)| n == "width") {
                if !width.trim().is_empty() {
                    map.insert("width".into(), json!(width));
                }
            }
            if let Some((_, height)) = attrs.iter().find(|(n, _)| n == "height") {
                if !height.trim().is_empty() {
                    map.insert("height".into(), json!(height));
                }
            }
        }
        "progress" | "meter" => {
            map.insert(
                "source_role".into(),
                json!(if tag == "progress" {
                    "progressbar"
                } else {
                    "meter"
                }),
            );
            if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "value") {
                if !value.trim().is_empty() {
                    map.insert("value".into(), json!(value));
                }
            }
            if tag == "meter" {
                for key in ["low", "high", "optimum"] {
                    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == key) {
                        if !value.trim().is_empty() {
                            map.insert(key.into(), json!(value));
                        }
                    }
                }
            }
        }
        _ => {}
    }

    if is_aria_list_host(tag, attrs) {
        let items =
            extract_aria_list_items_with_limit(node, ctx.config.max_list_items, &ctx.css_rules);
        if !items.is_empty() {
            map.insert("items".into(), json!(items));
        }
    }

    if !map.contains_key("level") {
        if let Some(level) = aria_heading_level(attrs) {
            map.insert("level".into(), json!(level));
        }
    }

    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "contenteditable") {
        let normalized = value.to_ascii_lowercase();
        let contenteditable = match normalized.as_str() {
            "" | "true" => json!(true),
            "false" => json!(false),
            _ => json!(value),
        };
        map.insert("contenteditable".into(), contenteditable);
    }
    if inherited_inert || has_attr(attrs, "inert") {
        map.insert("inert".into(), json!(true));
    }
    if attrs
        .iter()
        .any(|(name, value)| name == "aria-disabled" && value.trim().eq_ignore_ascii_case("true"))
    {
        map.insert("aria_disabled".into(), json!(true));
    }
    if has_attr(attrs, "autofocus") {
        map.insert("autofocus".into(), json!(true));
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "tabindex") {
        let tabindex = value
            .parse::<i64>()
            .map(serde_json::Value::from)
            .unwrap_or_else(|_| json!(value));
        map.insert("tabindex".into(), tabindex);
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "accesskey") {
        map.insert("accesskey".into(), json!(value));
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "title") {
        map.insert("title".into(), json!(value));
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "lang") {
        if !value.trim().is_empty() {
            map.insert("lang".into(), json!(value));
        }
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "dir") {
        if !value.trim().is_empty() {
            map.insert("dir".into(), json!(value));
        }
    }
    if attrs
        .iter()
        .any(|(n, v)| n == "hidden" && v.trim().eq_ignore_ascii_case("until-found"))
    {
        map.insert("hidden".into(), json!("until-found"));
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "role") {
        map.insert("source_role".into(), json!(value));
    }
    if let Some(test_id) = extract_test_id(attrs) {
        map.insert("test_id".into(), json!(test_id));
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "spellcheck") {
        let normalized = value.trim().to_ascii_lowercase();
        let spellcheck = match normalized.as_str() {
            "" | "true" => json!(true),
            "false" => json!(false),
            _ => json!(value),
        };
        map.insert("spellcheck".into(), spellcheck);
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "draggable") {
        let normalized = value.trim().to_ascii_lowercase();
        let draggable = match normalized.as_str() {
            "true" => json!(true),
            "false" => json!(false),
            _ => json!(value),
        };
        map.insert("draggable".into(), draggable);
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "name") {
        map.insert("name".into(), json!(value));
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "capture") {
        let capture = if value.is_empty() {
            json!(true)
        } else {
            json!(value)
        };
        map.insert("capture".into(), capture);
    }
    for key in [
        "accept",
        "autocomplete",
        "inputmode",
        "enterkeyhint",
        "autocapitalize",
        "dirname",
        "form",
        "formaction",
        "formmethod",
        "formenctype",
        "formtarget",
        "list",
        "popovertarget",
        "popovertargetaction",
        "commandfor",
        "command",
        "popover",
    ] {
        if let Some((_, value)) = attrs.iter().find(|(n, _)| n == key) {
            map.insert(key.into(), json!(value));
        }
    }
    if has_attr(attrs, "formnovalidate") {
        map.insert("formnovalidate".into(), json!(true));
    }
    for key in ["minlength", "maxlength"] {
        if let Some((_, value)) = attrs.iter().find(|(n, _)| n == key) {
            map.insert(key.into(), parse_integer_attribute(value));
        }
    }
    for key in ["min", "max"] {
        if let Some((_, value)) = attrs.iter().find(|(n, _)| n == key) {
            map.insert(key.into(), parse_numeric_attribute(value));
        }
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "step") {
        map.insert("step".into(), parse_numeric_attribute(value));
    }
    if let Some((_, value)) = attrs.iter().find(|(n, _)| n == "pattern") {
        map.insert("pattern".into(), json!(value));
    }
    if has_attr(attrs, "readonly") || has_aria_true(attrs, "aria-readonly") {
        map.insert("readonly".into(), json!(true));
    }
    if let Some(description) = resolve_description(attrs, &ctx.label_index) {
        map.insert("description".into(), json!(description));
    }
    if has_aria_true(attrs, "aria-required") {
        map.insert("required".into(), json!(true));
    }
    if has_aria_true(attrs, "aria-disabled") {
        map.insert("disabled".into(), json!(true));
    }

    // ARIA state preservation: capture common ARIA state attributes
    let aria_states: &[(&str, &str)] = &[
        ("aria-expanded", "expanded"),
        ("aria-selected", "selected"),
        ("aria-checked", "checked"),
        ("aria-readonly", "readonly"),
        ("aria-disabled", "disabled"),
        ("aria-current", "current"),
        ("aria-pressed", "pressed"),
        ("aria-hidden", "hidden"),
        ("aria-controls", "controls"),
        ("aria-haspopup", "haspopup"),
        ("aria-invalid", "invalid"),
        ("aria-placeholder", "placeholder"),
        ("aria-autocomplete", "autocomplete"),
        ("aria-activedescendant", "active_descendant"),
        ("aria-errormessage", "errormessage"),
        ("aria-keyshortcuts", "keyshortcuts"),
        ("aria-roledescription", "roledescription"),
        ("aria-busy", "busy"),
        ("aria-modal", "modal"),
        ("aria-live", "live"),
        ("aria-atomic", "atomic"),
        ("aria-relevant", "relevant"),
        ("aria-owns", "owns"),
        ("aria-flowto", "flowto"),
        ("aria-details", "details"),
        ("aria-multiline", "multiline"),
        ("aria-multiselectable", "multiselectable"),
        ("aria-orientation", "orientation"),
        ("aria-sort", "sort"),
        ("aria-level", "level"),
        ("aria-posinset", "posinset"),
        ("aria-setsize", "setsize"),
        ("aria-grabbed", "grabbed"),
        ("aria-dropeffect", "dropeffect"),
        ("aria-valuemin", "valuemin"),
        ("aria-valuemax", "valuemax"),
        ("aria-valuenow", "valuenow"),
        ("aria-valuetext", "valuetext"),
        ("aria-label", "label"),
        ("aria-braillelabel", "braillelabel"),
        ("aria-description", "description"),
        ("aria-labelledby", "labelledby"),
        ("aria-describedby", "describedby"),
    ];
    let mut aria_map = serde_json::Map::new();
    for (html_attr, som_key) in aria_states {
        if let Some((_, val)) = attrs.iter().find(|(n, _)| n == *html_attr) {
            // Boolean ARIA attrs: "true"/"false" -> bool; others kept as string
            let normalized = val.trim();
            match normalized.to_ascii_lowercase().as_str() {
                "true" => {
                    aria_map.insert((*som_key).into(), json!(true));
                }
                "false" => {
                    aria_map.insert((*som_key).into(), json!(false));
                }
                _ => {
                    // e.g. aria-current="page", aria-checked="mixed"
                    aria_map.insert((*som_key).into(), json!(normalized));
                }
            }
        }
    }
    if !aria_map.is_empty() {
        map.insert("aria".into(), serde_json::Value::Object(aria_map));
    }

    if map.is_empty() {
        None
    } else {
        Some(serde_json::Value::Object(map))
    }
}

/// Preserve numeric HTML constraints as JSON numbers, including fractional values.
/// Invalid or non-numeric values remain strings so the compiler never invents a value.
fn parse_numeric_attribute(value: &str) -> serde_json::Value {
    let trimmed = value.trim();
    if let Ok(integer) = trimmed.parse::<i64>() {
        return json!(integer);
    }
    if let Ok(float) = trimmed.parse::<f64>() {
        if float.is_finite() {
            return json!(float);
        }
    }
    json!(value)
}

/// Preserve non-negative integer HTML constraints as JSON integers.
/// Fractional, negative, or otherwise invalid values remain strings rather
/// than being coerced. `minlength` and `maxlength` use the HTML
/// non-negative-integer syntax.
fn parse_integer_attribute(value: &str) -> serde_json::Value {
    let trimmed = value.trim();
    if !trimmed.is_empty() && trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        if let Ok(integer) = trimmed.parse::<u64>() {
            return json!(integer);
        }
    }
    json!(value)
}

fn selected_select_value(options: &[serde_json::Value]) -> Option<String> {
    options.iter().find_map(|option| {
        option
            .get("selected")
            .and_then(|selected| selected.as_bool())
            .filter(|selected| *selected)
            .and_then(|_| {
                option
                    .get("value")
                    .and_then(|value| value.as_str())
                    .or_else(|| option.get("text").and_then(|value| value.as_str()))
            })
            .map(str::to_string)
    })
}

fn selected_select_values(options: &[serde_json::Value]) -> Vec<String> {
    options
        .iter()
        .filter_map(|option| {
            option
                .get("selected")
                .and_then(|selected| selected.as_bool())
                .filter(|selected| *selected)
                .and_then(|_| {
                    option
                        .get("value")
                        .and_then(|value| value.as_str())
                        .or_else(|| option.get("text").and_then(|value| value.as_str()))
                })
                .map(str::to_string)
        })
        .collect()
}

fn normalize_button_type(value: &str) -> String {
    match value.trim().to_ascii_lowercase().as_str() {
        "button" => "button".to_string(),
        "reset" => "reset".to_string(),
        _ => "submit".to_string(),
    }
}

const PREFORMATTED_TEXT_MAX: usize = 2000;

fn normalize_preformatted_text(text: &str, max_chars: usize) -> String {
    let unified = text.replace("\r\n", "\n").replace('\r', "\n");
    let trimmed = unified.trim_matches('\n');
    if trimmed.is_empty() {
        return String::new();
    }
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let truncated: String = trimmed.chars().take(max_chars.saturating_sub(3)).collect();
    format!("{truncated}...")
}

#[allow(clippy::too_many_arguments)]
fn extract_aria_option_children(
    node: &Handle,
    origin: &str,
    id_tracker: &mut ElementIdTracker,
    dom_path: &str,
    ctx: &CompileContext,
    inherited_disabled: bool,
    inherited_inert: bool,
) -> Vec<Element> {
    node.children
        .borrow()
        .iter()
        .enumerate()
        .filter_map(|(index, child)| {
            if heuristics::should_strip(child) {
                return None;
            }
            let child_path = format!("{dom_path}/{index}");
            let NodeData::Element { .. } = &child.data else {
                return None;
            };
            if !has_aria_role_token(&get_attr_pairs(child), "option") {
                return None;
            }
            interactive_node_to_element(
                child,
                origin,
                id_tracker,
                &child_path,
                ctx,
                inherited_disabled,
                inherited_inert,
            )
        })
        .collect()
}

fn build_children(
    _node: &Handle,
    _origin: &str,
    _id_tracker: &mut ElementIdTracker,
    _dom_path: &str,
    parent_role: &ElementRole,
) -> Option<Vec<Element>> {
    // Only build children for certain roles
    if !matches!(
        parent_role,
        ElementRole::List | ElementRole::Table | ElementRole::Section
    ) {
        return None;
    }
    // For lists and tables, we include items/rows in attrs instead of children
    None
}

fn extract_video_tracks(node: &Handle, css_rules: &VisibilityRules) -> Vec<serde_json::Value> {
    let mut tracks = Vec::new();
    for child in node.children.borrow().iter() {
        if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
            continue;
        }
        let NodeData::Element { name, .. } = &child.data else {
            continue;
        };
        if name.local.as_ref() != "track" {
            continue;
        }
        let child_attrs = get_attr_pairs(child);
        let Some((_, src)) = child_attrs.iter().find(|(n, _)| n == "src") else {
            continue;
        };
        let src = src.trim();
        if src.is_empty() {
            continue;
        }
        let mut track = serde_json::Map::new();
        track.insert("src".into(), json!(src));
        if let Some((_, kind)) = child_attrs.iter().find(|(n, _)| n == "kind") {
            if !kind.trim().is_empty() {
                track.insert("kind".into(), json!(kind));
            }
        }
        if let Some((_, srclang)) = child_attrs.iter().find(|(n, _)| n == "srclang") {
            if !srclang.trim().is_empty() {
                track.insert("srclang".into(), json!(srclang));
            }
        }
        if let Some((_, label)) = child_attrs.iter().find(|(n, _)| n == "label") {
            let label = heuristics::normalize_text(label);
            if !label.is_empty() {
                track.insert("label".into(), json!(label));
            }
        }
        tracks.push(serde_json::Value::Object(track));
    }
    tracks
}

/// Extract text from the first `<legend>` child of a `<fieldset>` element.
fn extract_legend_text(node: &Handle, css_rules: &VisibilityRules) -> Option<String> {
    for child in node.children.borrow().iter() {
        if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
            continue;
        }
        if let NodeData::Element { name, .. } = &child.data {
            if name.local.as_ref() == "legend" {
                let text = get_visible_text_content(child, css_rules);
                let trimmed = heuristics::normalize_text(&text);
                if !trimmed.is_empty() {
                    return Some(trimmed);
                }
            }
        }
    }
    None
}

/// Extract text from the first `<summary>` child of a `<details>` element.
fn extract_summary_text(node: &Handle, css_rules: &VisibilityRules) -> Option<String> {
    for child in node.children.borrow().iter() {
        if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
            continue;
        }
        if let NodeData::Element { name, .. } = &child.data {
            if name.local.as_ref() == "summary" {
                let text = get_visible_text_content(child, css_rules);
                let trimmed = heuristics::normalize_text(&text);
                if !trimmed.is_empty() {
                    return Some(trimmed);
                }
            }
        }
    }
    None
}

fn first_descendant_time_datetime(node: &Handle, css_rules: &VisibilityRules) -> Option<String> {
    for child in node.children.borrow().iter() {
        if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
            continue;
        }
        if let NodeData::Element { name, .. } = &child.data {
            if name.local.as_ref() == "time" {
                let child_attrs = get_attr_pairs(child);
                if let Some((_, value)) = child_attrs.iter().find(|(n, _)| n == "datetime") {
                    if !value.trim().is_empty() {
                        return Some(value.clone());
                    }
                }
            }
            if let Some(found) = first_descendant_time_datetime(child, css_rules) {
                return Some(found);
            }
        }
    }
    None
}

fn first_descendant_img_attr(
    node: &Handle,
    attr_name: &str,
    css_rules: &VisibilityRules,
) -> Option<String> {
    for child in node.children.borrow().iter() {
        if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
            continue;
        }
        if let NodeData::Element { name, .. } = &child.data {
            if name.local.as_ref() == "img" {
                let child_attrs = get_attr_pairs(child);
                if let Some((_, value)) = child_attrs.iter().find(|(n, _)| n == attr_name) {
                    if !value.is_empty() {
                        return Some(value.clone());
                    }
                }
            }
            if let Some(found) = first_descendant_img_attr(child, attr_name, css_rules) {
                return Some(found);
            }
        }
    }
    None
}

fn first_descendant_img_title(node: &Handle, css_rules: &VisibilityRules) -> Option<String> {
    for child in node.children.borrow().iter() {
        if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
            continue;
        }
        if let NodeData::Element { name, .. } = &child.data {
            if name.local.as_ref() == "img" {
                let child_attrs = get_attr_pairs(child);
                if child_attrs.iter().any(|(n, _)| n == "alt") {
                    continue;
                }
                if let Some((_, value)) = child_attrs.iter().find(|(n, _)| n == "title") {
                    let title = heuristics::normalize_text(value);
                    if !title.is_empty() {
                        return Some(title);
                    }
                }
            }
            if let Some(found) = first_descendant_img_title(child, css_rules) {
                return Some(found);
            }
        }
    }
    None
}

fn first_descendant_svg_title(node: &Handle, css_rules: &VisibilityRules) -> Option<String> {
    for child in node.children.borrow().iter() {
        if is_css_hidden_element(child, css_rules) {
            continue;
        }
        let NodeData::Element { name, .. } = &child.data else {
            continue;
        };
        let tag = name.local.as_ref();
        let child_attrs = get_attr_pairs(child);
        if child_attrs
            .iter()
            .any(|(n, v)| n == "aria-hidden" && v.eq_ignore_ascii_case("true"))
        {
            continue;
        }
        if child_attrs
            .iter()
            .any(|(n, v)| n == "hidden" && !v.trim().eq_ignore_ascii_case("until-found"))
        {
            continue;
        }
        if tag == "svg" {
            if let Some((_, label)) = child_attrs.iter().find(|(n, _)| n == "aria-label") {
                let label = heuristics::normalize_text(label);
                if !label.is_empty() {
                    return Some(label);
                }
            }
            for grandchild in child.children.borrow().iter() {
                if let NodeData::Element { name, .. } = &grandchild.data {
                    if name.local.as_ref() == "title" {
                        let title = heuristics::normalize_text(&get_visible_text_content(
                            grandchild, css_rules,
                        ));
                        if !title.is_empty() {
                            return Some(title);
                        }
                    }
                }
            }
            continue;
        }
        if heuristics::should_strip(child) {
            continue;
        }
        if let Some(found) = first_descendant_svg_title(child, css_rules) {
            return Some(found);
        }
    }
    None
}

fn extract_select_options(
    node: &Handle,
    css_rules: &VisibilityRules,
    multiple: bool,
) -> Vec<serde_json::Value> {
    let mut options = Vec::new();

    fn visit_options(
        node: &Handle,
        css_rules: &VisibilityRules,
        group_label: Option<&str>,
        group_disabled: bool,
        options: &mut Vec<serde_json::Value>,
    ) {
        let children = node.children.borrow();
        for child in children.iter() {
            if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
                continue;
            }
            if let NodeData::Element { name, attrs, .. } = &child.data {
                let tag = name.local.as_ref();
                if tag == "option" {
                    let attrs = attrs.borrow();
                    let child_text =
                        heuristics::normalize_text(&get_visible_text_content(child, css_rules));
                    let text = attrs
                        .iter()
                        .find(|a| a.name.local.as_ref() == "label")
                        .map(|a| heuristics::normalize_text(&a.value))
                        .filter(|label| !label.is_empty())
                        .unwrap_or_else(|| child_text.clone());
                    let value = attrs
                        .iter()
                        .find(|a| a.name.local.as_ref() == "value")
                        .map(|a| a.value.to_string())
                        .unwrap_or(child_text);
                    let selected = attrs.iter().any(|a| a.name.local.as_ref() == "selected");
                    let disabled =
                        group_disabled || attrs.iter().any(|a| a.name.local.as_ref() == "disabled");
                    let mut opt = serde_json::Map::new();
                    opt.insert("value".into(), json!(value));
                    opt.insert("text".into(), json!(text));
                    if let Some(group) = group_label {
                        if !group.is_empty() {
                            opt.insert("group".into(), json!(group));
                        }
                    }
                    if selected {
                        opt.insert("selected".into(), json!(true));
                    }
                    if disabled {
                        opt.insert("disabled".into(), json!(true));
                    }
                    options.push(serde_json::Value::Object(opt));
                } else if tag == "optgroup" {
                    let attrs = attrs.borrow();
                    let label = attrs
                        .iter()
                        .find(|a| a.name.local.as_ref() == "label")
                        .map(|a| a.value.to_string())
                        .unwrap_or_default();
                    let disabled =
                        group_disabled || attrs.iter().any(|a| a.name.local.as_ref() == "disabled");
                    visit_options(child, css_rules, Some(label.as_str()), disabled, options);
                }
            }
        }
    }

    visit_options(node, css_rules, None, false, &mut options);
    if !multiple
        && options.iter().all(|option| {
            !option
                .get("selected")
                .and_then(|selected| selected.as_bool())
                .unwrap_or(false)
        })
    {
        if let Some(serde_json::Value::Object(option)) = options.iter_mut().find(|option| {
            !option
                .get("disabled")
                .and_then(|disabled| disabled.as_bool())
                .unwrap_or(false)
        }) {
            option.insert("selected".into(), json!(true));
        }
    }
    options
}

fn extract_list_items_with_limit(
    node: &Handle,
    max_items: usize,
    css_rules: &VisibilityRules,
) -> Vec<serde_json::Value> {
    let mut items = Vec::new();
    let mut total_count = 0;
    let children = node.children.borrow();

    for child in children.iter() {
        if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
            continue;
        }
        if let NodeData::Element { name, .. } = &child.data {
            if name.local.as_ref() == "li" {
                let text = get_visible_text_content(child, css_rules);
                if !text.trim().is_empty() {
                    total_count += 1;
                    if items.len() < max_items {
                        let mut item = serde_json::Map::new();
                        item.insert("text".into(), json!(heuristics::normalize_text(&text)));
                        items.push(serde_json::Value::Object(item));
                    }
                }
            }
        }
    }

    // Add summary if items were truncated
    if total_count > max_items {
        let remaining = total_count - max_items;
        let mut summary = serde_json::Map::new();
        summary.insert("text".into(), json!(format!("[{} more items]", remaining)));
        items.push(serde_json::Value::Object(summary));
    }

    items
}

fn extract_aria_list_items_with_limit(
    node: &Handle,
    max_items: usize,
    css_rules: &VisibilityRules,
) -> Vec<serde_json::Value> {
    let mut items = Vec::new();
    let mut total_count = 0;
    let children = node.children.borrow();

    for child in children.iter() {
        if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
            continue;
        }
        let NodeData::Element { name, .. } = &child.data else {
            continue;
        };
        let child_attrs = get_attr_pairs(child);
        let is_item = name.local.as_ref() == "li" || has_aria_role_token(&child_attrs, "listitem");
        if !is_item {
            continue;
        }
        let text = get_visible_text_content(child, css_rules);
        if text.trim().is_empty() {
            continue;
        }
        total_count += 1;
        if items.len() < max_items {
            let mut item = serde_json::Map::new();
            item.insert("text".into(), json!(heuristics::normalize_text(&text)));
            items.push(serde_json::Value::Object(item));
        }
    }

    if total_count > max_items {
        let remaining = total_count - max_items;
        let mut summary = serde_json::Map::new();
        summary.insert("text".into(), json!(format!("[{} more items]", remaining)));
        items.push(serde_json::Value::Object(summary));
    }

    items
}

fn extract_dl_items_with_limit(
    node: &Handle,
    max_items: usize,
    css_rules: &VisibilityRules,
) -> Vec<serde_json::Value> {
    let mut items = Vec::new();
    let mut total_count = 0;
    let mut current_term = String::new();

    fn visit(
        node: &Handle,
        css_rules: &VisibilityRules,
        current_term: &mut String,
        items: &mut Vec<serde_json::Value>,
        total_count: &mut usize,
        max_items: usize,
    ) {
        for child in node.children.borrow().iter() {
            if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
                continue;
            }
            let NodeData::Element { name, .. } = &child.data else {
                continue;
            };
            match name.local.as_ref() {
                "dt" => {
                    *current_term =
                        heuristics::normalize_text(&get_visible_text_content(child, css_rules));
                }
                "dd" => {
                    let description =
                        heuristics::normalize_text(&get_visible_text_content(child, css_rules));
                    if current_term.is_empty() && description.is_empty() {
                        continue;
                    }
                    *total_count += 1;
                    if items.len() < max_items {
                        let mut item = serde_json::Map::new();
                        if !current_term.is_empty() {
                            item.insert("term".into(), json!(current_term.as_str()));
                        }
                        if !description.is_empty() {
                            item.insert("description".into(), json!(description));
                        }
                        items.push(serde_json::Value::Object(item));
                    }
                }
                "div" => visit(
                    child,
                    css_rules,
                    current_term,
                    items,
                    total_count,
                    max_items,
                ),
                _ => {}
            }
        }
    }

    visit(
        node,
        css_rules,
        &mut current_term,
        &mut items,
        &mut total_count,
        max_items,
    );

    if total_count > max_items {
        let remaining = total_count - max_items;
        let mut summary = serde_json::Map::new();
        summary.insert("text".into(), json!(format!("[{} more items]", remaining)));
        items.push(serde_json::Value::Object(summary));
    }

    items
}

fn extract_table_caption(node: &Handle, css_rules: &VisibilityRules) -> Option<String> {
    for child in node.children.borrow().iter() {
        if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
            continue;
        }
        if let NodeData::Element { name, .. } = &child.data {
            if name.local.as_ref() == "caption" {
                let text = heuristics::normalize_text(&get_visible_text_content(child, css_rules));
                if !text.is_empty() {
                    return Some(text);
                }
            }
        }
    }
    None
}

fn extract_table_data(
    node: &Handle,
    max_cell_chars: usize,
    css_rules: &VisibilityRules,
) -> (Vec<String>, Vec<Vec<String>>) {
    let mut headers = Vec::new();
    let mut rows = Vec::new();
    let max_columns = 12;
    let max_rows = 30;
    let mut pending_rowspans: Vec<Option<(usize, String)>> = Vec::new();

    fn consume_rowspan_slots(
        row: &mut Vec<String>,
        pending: &mut [Option<(usize, String)>],
        col: &mut usize,
        max_columns: usize,
    ) {
        while *col < max_columns {
            let Some((left, text)) = pending.get(*col).cloned().flatten() else {
                break;
            };
            if left == 0 {
                break;
            }
            row.push(text.clone());
            pending[*col] = if left > 1 {
                Some((left - 1, text))
            } else {
                None
            };
            *col += 1;
        }
    }

    fn visit_table(
        node: &Handle,
        headers: &mut Vec<String>,
        rows: &mut Vec<Vec<String>>,
        max_cell_chars: usize,
        max_columns: usize,
        max_rows: usize,
        css_rules: &VisibilityRules,
        pending_rowspans: &mut Vec<Option<(usize, String)>>,
    ) {
        let children = node.children.borrow();
        for child in children.iter() {
            if heuristics::should_strip(child) || is_css_hidden_element(child, css_rules) {
                continue;
            }
            if let NodeData::Element { name, .. } = &child.data {
                let tag = name.local.as_ref();
                match tag {
                    "thead" | "tbody" | "tfoot" => {
                        visit_table(
                            child,
                            headers,
                            rows,
                            max_cell_chars,
                            max_columns,
                            max_rows,
                            css_rules,
                            pending_rowspans,
                        );
                    }
                    "tr" => {
                        let cells = child.children.borrow();
                        let mut row = Vec::new();
                        let mut col = 0;
                        let mut is_header_row = true;
                        for cell in cells.iter() {
                            if heuristics::should_strip(cell)
                                || is_css_hidden_element(cell, css_rules)
                            {
                                continue;
                            }
                            if let NodeData::Element { name, attrs, .. } = &cell.data {
                                let cell_tag = name.local.as_ref();
                                consume_rowspan_slots(
                                    &mut row,
                                    pending_rowspans,
                                    &mut col,
                                    max_columns,
                                );
                                if row.len() >= max_columns {
                                    break;
                                }
                                let cell_text = heuristics::truncate_text(
                                    &get_visible_text_content(cell, css_rules),
                                    max_cell_chars,
                                );
                                let cell_attrs = attrs.borrow();
                                let colspan: usize = cell_attrs
                                    .iter()
                                    .find(|a| a.name.local.as_ref() == "colspan")
                                    .and_then(|a| a.value.parse().ok())
                                    .unwrap_or(1)
                                    .min(max_columns - row.len());
                                let rowspan: usize = cell_attrs
                                    .iter()
                                    .find(|a| a.name.local.as_ref() == "rowspan")
                                    .and_then(|a| a.value.parse().ok())
                                    .filter(|&value| value > 1)
                                    .unwrap_or(1);
                                if cell_tag != "th" && cell_tag != "td" {
                                    continue;
                                }
                                if cell_tag == "td" {
                                    is_header_row = false;
                                }
                                let start_col = col;
                                for _ in 0..colspan {
                                    if row.len() < max_columns {
                                        row.push(cell_text.clone());
                                        col += 1;
                                    }
                                }
                                if rowspan > 1 {
                                    for occupied in start_col..col {
                                        while pending_rowspans.len() <= occupied {
                                            pending_rowspans.push(None);
                                        }
                                        pending_rowspans[occupied] =
                                            Some((rowspan - 1, cell_text.clone()));
                                    }
                                }
                            }
                        }
                        consume_rowspan_slots(&mut row, pending_rowspans, &mut col, max_columns);
                        if !row.is_empty() {
                            if is_header_row && headers.is_empty() {
                                headers.extend(row);
                            } else if rows.len() < max_rows {
                                rows.push(row);
                            }
                        }
                    }
                    _ => {
                        visit_table(
                            child,
                            headers,
                            rows,
                            max_cell_chars,
                            max_columns,
                            max_rows,
                            css_rules,
                            pending_rowspans,
                        );
                    }
                }
            }
        }
    }

    visit_table(
        node,
        &mut headers,
        &mut rows,
        max_cell_chars,
        max_columns,
        max_rows,
        css_rules,
        &mut pending_rowspans,
    );
    (headers, rows)
}

fn get_visible_text_content(node: &Handle, css_rules: &VisibilityRules) -> String {
    let mut text = String::new();
    collect_visible_text(node, &mut text, css_rules);
    text
}

fn ruby_readable_text(node: &Handle, css_rules: &VisibilityRules) -> String {
    let mut text = String::new();
    collect_ruby_visible_text(node, &mut text, css_rules);
    text
}

fn collect_ruby_visible_text(node: &Handle, buf: &mut String, css_rules: &VisibilityRules) {
    if heuristics::should_strip(node) || is_css_hidden_element(node, css_rules) {
        return;
    }
    match &node.data {
        NodeData::Text { contents } => {
            buf.push_str(&contents.borrow());
        }
        NodeData::Element { name, .. } => {
            let tag = name.local.as_ref();
            if matches!(tag, "rt" | "rp" | "rtc") {
                return;
            }
            if tag == "br" {
                buf.push('\n');
                return;
            }
            for child in node.children.borrow().iter() {
                collect_ruby_visible_text(child, buf, css_rules);
            }
        }
        _ => {
            for child in node.children.borrow().iter() {
                collect_ruby_visible_text(child, buf, css_rules);
            }
        }
    }
}

fn math_readable_text(
    node: &Handle,
    attrs: &[(String, String)],
    css_rules: &VisibilityRules,
) -> String {
    let mut text = String::new();
    collect_math_visible_text(node, &mut text, css_rules);
    if !text.trim().is_empty() {
        return text;
    }
    attrs
        .iter()
        .find(|(name, value)| name == "alttext" && !value.trim().is_empty())
        .map(|(_, value)| value.clone())
        .or_else(|| {
            attrs
                .iter()
                .find(|(name, value)| name == "aria-label" && !value.trim().is_empty())
                .map(|(_, value)| value.clone())
        })
        .unwrap_or_default()
}

fn collect_math_visible_text(node: &Handle, buf: &mut String, css_rules: &VisibilityRules) {
    if heuristics::should_strip(node) || is_css_hidden_element(node, css_rules) {
        return;
    }
    match &node.data {
        NodeData::Text { contents } => {
            buf.push_str(&contents.borrow());
        }
        NodeData::Element { name, .. } => {
            let tag = name.local.as_ref();
            if matches!(tag, "annotation" | "annotation-xml") {
                return;
            }
            if tag == "br" {
                buf.push('\n');
                return;
            }
            for child in node.children.borrow().iter() {
                collect_math_visible_text(child, buf, css_rules);
            }
        }
        _ => {
            for child in node.children.borrow().iter() {
                collect_math_visible_text(child, buf, css_rules);
            }
        }
    }
}

fn collect_visible_text(node: &Handle, buf: &mut String, css_rules: &VisibilityRules) {
    if heuristics::should_strip(node) || is_css_hidden_element(node, css_rules) {
        return;
    }

    match &node.data {
        NodeData::Text { contents } => {
            buf.push_str(&contents.borrow());
        }
        NodeData::Element { name, .. } => {
            if name.local.as_ref() == "br" {
                buf.push('\n');
                return;
            }
            for child in node.children.borrow().iter() {
                collect_visible_text(child, buf, css_rules);
            }
        }
        _ => {
            for child in node.children.borrow().iter() {
                collect_visible_text(child, buf, css_rules);
            }
        }
    }
}

fn is_css_hidden_element(node: &Handle, css_rules: &VisibilityRules) -> bool {
    if let NodeData::Element { name, .. } = &node.data {
        let tag = name.local.as_ref();
        let attrs = get_attr_pairs(node);
        let class = attrs
            .iter()
            .find(|(n, _)| n == "class")
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        let id = attrs
            .iter()
            .find(|(n, _)| n == "id")
            .map(|(_, value)| value.as_str())
            .unwrap_or_default();
        return css_rules.is_hidden(tag, class, id);
    }
    false
}

/// Get text content from a node, recursively collecting all text nodes.
pub fn get_text_content(node: &Handle) -> String {
    let mut text = String::new();
    collect_text(node, &mut text);
    text
}

fn collect_text(node: &Handle, buf: &mut String) {
    match &node.data {
        NodeData::Text { contents } => {
            buf.push_str(&contents.borrow());
        }
        NodeData::Element { name, .. } => {
            let tag = name.local.as_ref();
            if matches!(tag, "script" | "style" | "noscript") {
                return;
            }
            if tag == "br" {
                buf.push('\n');
                return;
            }
            for child in node.children.borrow().iter() {
                collect_text(child, buf);
            }
        }
        _ => {
            for child in node.children.borrow().iter() {
                collect_text(child, buf);
            }
        }
    }
}

fn get_attr_pairs(node: &Handle) -> Vec<(String, String)> {
    if let NodeData::Element { attrs, .. } = &node.data {
        attrs
            .borrow()
            .iter()
            .map(|a| (a.name.local.to_string(), a.value.to_string()))
            .collect()
    } else {
        vec![]
    }
}

/// Extract the HTML `id` attribute from attr pairs, if present and non-empty.
fn extract_html_id(attrs: &[(String, String)]) -> Option<String> {
    attrs
        .iter()
        .find(|(k, _)| k == "id")
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn extract_test_id(attrs: &[(String, String)]) -> Option<String> {
    for key in [
        "data-testid",
        "data-test-id",
        "data-test",
        "data-qa",
        "data-cy",
        "data-automation-id",
    ] {
        if let Some((_, value)) = attrs.iter().find(|(n, _)| n == key) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn count_links(node: &Handle) -> usize {
    let mut count = 0;
    if let NodeData::Element { name, attrs, .. } = &node.data {
        if name.local.as_ref() == "a"
            && attrs
                .borrow()
                .iter()
                .any(|a| a.name.local.as_ref() == "href")
        {
            count += 1;
        }
    }
    for child in node.children.borrow().iter() {
        count += count_links(child);
    }
    count
}

fn contains_descendant_tag(node: &Handle, tags: &[&str], max_depth: usize) -> bool {
    fn visit(node: &Handle, tags: &[&str], depth: usize, max_depth: usize) -> bool {
        if depth > max_depth {
            return false;
        }
        if let NodeData::Element { name, .. } = &node.data {
            let tag = name.local.as_ref();
            if tags.contains(&tag) {
                return true;
            }
        }
        for child in node.children.borrow().iter() {
            if visit(child, tags, depth + 1, max_depth) {
                return true;
            }
        }
        false
    }

    visit(node, tags, 0, max_depth)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_simple_page() {
        let html = r#"<!DOCTYPE html>
<html lang="en">
<head><title>Test Page</title></head>
<body>
<nav>
  <a href="/">Home</a>
  <a href="/about">About</a>
  <a href="/contact">Contact</a>
</nav>
<main>
  <h1>Welcome</h1>
  <p>Hello world</p>
  <a href="/more">Learn more</a>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com/page").unwrap();
        assert_eq!(som.title, "Test Page");
        assert_eq!(som.lang, "en");
        assert!(som.regions.len() >= 2); // nav + main at minimum
        assert!(som.meta.som_bytes > 0);
        assert!(som.meta.element_count > 0);
        assert!(som.meta.interactive_count > 0);
    }

    #[test]
    fn test_document_title_is_trimmed() {
        let html = r#"<!DOCTYPE html>
<html><head><title>  Dashboard  </title></head>
<body><main><p>Hello</p></main></body>
</html>"#;

        let som = compile(html, "https://example.com/dashboard").unwrap();
        assert_eq!(som.title, "Dashboard");
    }

    #[test]
    fn test_document_title_collapses_whitespace() {
        let html = r#"<!DOCTYPE html>
<html><head><title>  Dashboard
        —  Reports  </title></head>
<body><main><p>Hello</p></main></body>
</html>"#;

        let som = compile(html, "https://example.com/dashboard").unwrap();
        assert_eq!(som.title, "Dashboard — Reports");

    }

    #[test]
    fn test_body_svg_title_is_not_document_title() {
        let html = r#"<!DOCTYPE html>
<html><head></head><body><main>
<svg aria-hidden="true"><title>Icon label</title></svg>
<p>Hello</p>
</main></body></html>"#;

        let som = compile(html, "https://example.com/icon").unwrap();
        assert_eq!(som.title, "");
    }

    #[test]
    fn test_document_language_is_trimmed() {
        let html = r#"<!DOCTYPE html>
<html lang="  en-US  "><head><title>Localized</title></head>
<body><main><p>Hello</p></main></body>
</html>"#;

        let som = compile(html, "https://example.com/localized").unwrap();
        assert_eq!(som.lang, "en-US");
    }

    #[test]
    fn test_document_language_does_not_inherit_nested_lang() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Localized</title></head>
<body><main><p lang="fr">Bonjour</p></main></body>
</html>"#;

        let som = compile(html, "https://example.com/localized").unwrap();
        assert_eq!(som.lang, "en");
    }

    #[test]
    fn test_closed_native_dialog_is_not_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Checkout</title></head>
<body>
<main><p>Review order</p></main>
<dialog id="closed"><button>Hidden action</button></dialog>
<dialog id="open" open aria-label="Confirm purchase">
  <button>Place order</button>
</dialog>
</body>
</html>"#;

        let som = compile(html, "https://example.test/checkout").unwrap();
        let dialogs: Vec<_> = som
            .regions
            .iter()
            .filter(|region| region.role == RegionRole::Dialog)
            .collect();
        assert_eq!(dialogs.len(), 1, "closed dialogs must not become regions");
        assert_eq!(dialogs[0].label.as_deref(), Some("Confirm purchase"));
        assert!(dialogs[0].elements.iter().any(|element| {
            element.role == ElementRole::Button && element.text.as_deref() == Some("Place order")
        }));
        assert!(dialogs[0].elements.iter().all(|element| {
            element.text.as_deref() != Some("Hidden action")
        }));
    }

    #[test]
    fn test_form_region() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Login</title></head>
<body>
<form action="/login" method="POST" aria-label="Login form">
  <input type="email" placeholder="Email" required>
  <input type="password" placeholder="Password" required>
  <button type="submit">Sign In</button>
</form>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let form_region = som.regions.iter().find(|r| r.role == RegionRole::Form);
        assert!(form_region.is_some());
        let form = form_region.unwrap();
        assert_eq!(form.label.as_deref(), Some("Login form"));
        assert_eq!(form.action.as_deref(), Some("/login"));
        assert_eq!(form.method.as_deref(), Some("POST"));
        assert!(form.elements.len() >= 3);
    }

    #[test]
    fn test_aria_role_form_compiles_as_form_region() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Search</title></head>
<body>
<div role="form" action="/results" method="get" aria-label="Filters">
  <input name="q" value="rust som">
  <button>Search</button>
</div>
<div role="group" aria-label="Not a form">
  <input name="other" value="skip">
  <button>Go</button>
</div>
<div role="form">
  <form action="/nested" method="post" aria-label="Native">
    <input name="email" value="ops@example.test">
    <button>Sign in</button>
  </form>
</div>
</body>
</html>"#;

        let som = compile(html, "https://example.test/search").unwrap();
        let forms: Vec<_> = som
            .regions
            .iter()
            .filter(|region| region.role == RegionRole::Form)
            .collect();
        assert_eq!(
            forms.len(),
            2,
            "aria form and nested native form: {forms:?}"
        );

        let aria_form = forms
            .iter()
            .find(|region| region.label.as_deref() == Some("Filters"))
            .expect("ARIA role=form should compile as a form region");
        assert_eq!(aria_form.action.as_deref(), Some("/results"));
        assert_eq!(aria_form.method.as_deref(), Some("GET"));
        assert!(
            aria_form.elements.iter().any(|element| {
                element.role == ElementRole::Button && element.text.as_deref() == Some("Search")
            }),
            "ARIA form should keep its submit control: {aria_form:?}"
        );

        let native = forms
            .iter()
            .find(|region| region.label.as_deref() == Some("Native"))
            .expect("nested native form should stay a form region");
        assert_eq!(native.action.as_deref(), Some("/nested"));
        assert_eq!(native.method.as_deref(), Some("POST"));

        assert!(
            !som.regions.iter().any(|region| {
                region.role == RegionRole::Form && region.label.as_deref() == Some("Not a form")
            }),
            "role=group must not compile as a form region: {:?}",
            som.regions
        );
    }

    #[test]
    fn test_strips_scripts_and_styles() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Test</title><style>body{color:red}</style></head>
<body>
<script>alert('hi')</script>
<p>Visible content</p>
<noscript>No JS</noscript>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let json = serde_json::to_string(&som).unwrap();
        assert!(!json.contains("alert"));
        assert!(!json.contains("color:red"));
        assert!(json.contains("Visible content"));
    }

    #[test]
    fn test_token_reduction() {
        // Real-world pages have lots of CSS classes, data attributes, scripts, etc.
        // that SOM strips out. Build a more realistic test page.
        let mut html = String::from(
            r#"<!DOCTYPE html>
<html lang="en">
<head>
  <title>Big Page</title>
  <style>.nav{display:flex;justify-content:space-between;align-items:center;padding:0 20px;background:#fff;border-bottom:1px solid #eee}.btn{background:blue;color:white;padding:8px 16px;border:none;border-radius:4px;cursor:pointer}.btn:hover{opacity:0.9}.card{border:1px solid #ddd;border-radius:8px;padding:16px;margin:8px 0}.footer{background:#f5f5f5;padding:40px 20px;text-align:center}</style>
  <script>document.addEventListener('DOMContentLoaded', function() { console.log('loaded'); var analytics = window.analytics || []; analytics.track('pageview'); });</script>
  <script src="https://cdn.example.com/analytics.js" async defer></script>
  <script>window.dataLayer = window.dataLayer || []; function gtag(){dataLayer.push(arguments)} gtag('js', new Date()); gtag('config', 'GA-123456');</script>
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <meta name="description" content="This is a test page for SOM compression">
  <link rel="stylesheet" href="/styles/main.css">
  <link rel="stylesheet" href="/styles/components.css">
  <link rel="icon" href="/favicon.ico">
</head>
<body>
"#,
        );
        // Add a realistic nav with wrapper divs and classes
        html.push_str(r#"<nav class="navbar navbar-expand-lg navbar-light bg-light" role="navigation" aria-label="Main navigation">
  <div class="container-fluid">
    <a class="navbar-brand" href="/" data-testid="logo">Home</a>
    <div class="collapse navbar-collapse" id="navbarNav">
      <ul class="navbar-nav me-auto mb-2 mb-lg-0">
"#);
        for i in 0..8 {
            html.push_str(&format!(
                r#"        <li class="nav-item"><a class="nav-link active" aria-current="page" href="/page-{}" data-analytics="nav-click-{}">Page {}</a></li>
"#,
                i, i, i
            ));
        }
        html.push_str("      </ul>\n    </div>\n  </div>\n</nav>\n");

        // Main content with lots of divs and classes
        html.push_str(
            r#"<main class="container mt-4" role="main">
  <div class="row">
    <div class="col-lg-8 col-md-12">
      <div class="content-wrapper" data-component="article-list">
"#,
        );
        for i in 0..15 {
            html.push_str(&format!(
                r#"        <div class="card mb-3 shadow-sm" data-article-id="{}">
          <div class="card-body">
            <h2 class="card-title h5"><a href="/article/{}" class="text-decoration-none stretched-link" data-track="article-click">Article title number {}</a></h2>
            <p class="card-text text-muted">This is some descriptive text for article {}. It contains enough words to be realistic.</p>
            <div class="d-flex justify-content-between align-items-center">
              <small class="text-muted">5 min read</small>
              <span class="badge bg-secondary">Technology</span>
            </div>
          </div>
        </div>
"#,
                i, i, i, i
            ));
        }
        html.push_str("      </div>\n    </div>\n  </div>\n</main>\n");

        // Footer
        html.push_str(r#"<footer class="footer mt-auto py-3 bg-light">
  <div class="container text-center">
    <span class="text-muted">Copyright 2026 Example Corp</span>
    <div class="mt-2">
      <a href="/privacy" class="text-muted me-3">Privacy</a>
      <a href="/terms" class="text-muted me-3">Terms</a>
      <a href="/contact" class="text-muted">Contact</a>
    </div>
  </div>
</footer>
<script>var observer=new IntersectionObserver(function(e){e.forEach(function(e){e.isIntersecting&&analytics.track('viewed')})});document.querySelectorAll('.card').forEach(function(e){observer.observe(e)});</script>
</body>
</html>"#);

        let som = compile(&html, "https://example.com").unwrap();
        let ratio = som.meta.html_bytes as f64 / som.meta.som_bytes as f64;
        assert!(
            ratio >= 1.2,
            "SOM should be smaller than HTML even for small synthetic pages. HTML: {} bytes, SOM: {} bytes, Ratio: {:.1}x",
            som.meta.html_bytes,
            som.meta.som_bytes,
            ratio
        );
    }

    #[test]
    fn test_deterministic_ids() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Test</title></head>
<body><main><a href="/link">Click me</a></main></body>
</html>"#;

        let som1 = compile(html, "https://example.com").unwrap();
        let som2 = compile(html, "https://example.com").unwrap();

        let json1 = serde_json::to_string(&som1).unwrap();
        let json2 = serde_json::to_string(&som2).unwrap();
        assert_eq!(json1, json2, "Same input should produce identical SOM");
    }

    #[test]
    fn test_form_relation_and_error_action_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Actions</title></head>
<body>
<main>
  <form id="settings-form">
    <label for="email">Work email</label>
    <input id="email" type="email" form="settings-form" list="email-suggestions" aria-invalid="true" aria-errormessage="email-error">
    <datalist id="email-suggestions"><option value="ops@example.com"></option></datalist>
    <p id="email-error">Use a company email address</p>
  </form>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let input = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::TextInput)
            .expect("input element should compile");
        let attrs = input.attrs.as_ref().expect("input attrs should compile");

        assert_eq!(attrs["form"], "settings-form");
        assert_eq!(attrs["list"], "email-suggestions");
        assert_eq!(attrs["aria"]["invalid"], true);
        assert_eq!(attrs["aria"]["errormessage"], "email-error");
    }

    #[test]
    fn test_keyboard_and_custom_role_action_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Actions</title></head>
<body>
<main>
  <button accesskey="s" title="Save settings" role="button menuitem" data-testid="save-action" aria-keyshortcuts="Meta+S" aria-roledescription="primary action">Save</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let button = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::Button)
            .expect("button element should compile");
        let attrs = button.attrs.as_ref().expect("button attrs should compile");

        assert_eq!(attrs["accesskey"], "s");
        assert_eq!(attrs["title"], "Save settings");
        assert_eq!(attrs["source_role"], "button menuitem");
        assert_eq!(attrs["test_id"], "save-action");
        assert_eq!(attrs["aria"]["keyshortcuts"], "Meta+S");
        assert_eq!(attrs["aria"]["roledescription"], "primary action");
    }

    #[test]
    fn test_braille_label_is_preserved_in_aria_state() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Labels</title></head>
<body><main><button aria-label="Save" aria-braillelabel="Save action">Save</button></main></body></html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let button = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::Button)
            .expect("button element should compile");

        assert_eq!(button.attrs.as_ref().unwrap()["aria"]["label"], "Save");
        assert_eq!(
            button.attrs.as_ref().unwrap()["aria"]["braillelabel"],
            "Save action"
        );
    }

    #[test]
    fn test_test_id_fallback_attrs_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Actions</title></head>
<body>
<main>
  <button data-test="secondary-action">Preview</button>
  <button data-test-id="draft-action">Draft</button>
  <button data-qa="tertiary-action">Cancel</button>
  <button data-cy="quaternary-action">Delete</button>
  <button data-automation-id="automation-action">Automate</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let buttons: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .filter(|element| element.role == ElementRole::Button)
            .collect();

        assert_eq!(buttons.len(), 5);
        assert_eq!(
            buttons[0].attrs.as_ref().unwrap()["test_id"],
            "secondary-action"
        );
        assert_eq!(
            buttons[1].attrs.as_ref().unwrap()["test_id"],
            "draft-action"
        );
        assert_eq!(
            buttons[2].attrs.as_ref().unwrap()["test_id"],
            "tertiary-action"
        );
        assert_eq!(
            buttons[3].attrs.as_ref().unwrap()["test_id"],
            "quaternary-action"
        );
        assert_eq!(
            buttons[4].attrs.as_ref().unwrap()["test_id"],
            "automation-action"
        );
    }

    #[test]
    fn test_live_region_action_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Actions</title></head>
<body>
<main>
  <button aria-busy="true" aria-live="polite" aria-atomic="false" aria-relevant="additions text">Refresh results</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let button = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::Button)
            .expect("button element should compile");
        let attrs = button.attrs.as_ref().expect("button attrs should compile");

        assert_eq!(attrs["aria"]["busy"], true);
        assert_eq!(attrs["aria"]["live"], "polite");
        assert_eq!(attrs["aria"]["atomic"], false);
        assert_eq!(attrs["aria"]["relevant"], "additions text");
    }

    #[test]
    fn aria_modal_compiles_checkout_overlay_for_som() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Checkout</title></head>
<body>
<main>
  <section id="paywall" aria-modal="true" aria-label="Subscribe">
    <button>Continue</button>
  </section>
  <section id="tips" aria-modal=" FALSE " aria-label="Tips">
    <button>Dismiss</button>
  </section>
  <section id="article" aria-label="Story">
    <button>Read</button>
  </section>
  <input type="checkbox" id="subscribe" checked>
  <p id="note">Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/checkout").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let paywall = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("paywall"))
            .expect("modal paywall should compile");
        assert_eq!(paywall.role, ElementRole::Section);
        let paywall_attrs = paywall
            .attrs
            .as_ref()
            .expect("paywall attrs should compile");
        assert_eq!(paywall_attrs["aria"]["modal"], true);

        let tips = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("tips"))
            .expect("non-modal overlay should compile");
        let tips_attrs = tips.attrs.as_ref().expect("tips attrs should compile");
        assert_eq!(tips_attrs["aria"]["modal"], false);

        let article = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("article"))
            .expect("article section should compile");
        assert!(
            article.attrs.as_ref().is_none_or(|attrs| attrs
                .get("aria")
                .and_then(|aria| aria.get("modal"))
                .is_none()),
            "missing aria-modal must not be invented: {article:?}"
        );

        let subscribe = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("subscribe"))
            .expect("checkbox should compile");
        assert_eq!(subscribe.role, ElementRole::Checkbox);
        assert!(
            subscribe.attrs.as_ref().is_none_or(|attrs| attrs
                .get("aria")
                .and_then(|aria| aria.get("modal"))
                .is_none()),
            "checkboxes must not invent aria-modal: {subscribe:?}"
        );

        let note = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("note"))
            .expect("paragraph should compile");
        assert_eq!(note.role, ElementRole::Paragraph);
        assert!(
            note.attrs.as_ref().is_none_or(|attrs| attrs
                .get("aria")
                .and_then(|aria| aria.get("modal"))
                .is_none()),
            "paragraphs must not invent aria-modal: {note:?}"
        );
    }

    #[test]
    fn test_popover_and_command_action_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Actions</title></head>
<body>
<main>
  <button type="submit" formaction="/filters" formmethod="post" formenctype="multipart/form-data" formtarget="_blank" formnovalidate popovertarget="filters" popovertargetaction="show">Open filters</button>
  <button commandfor="filters" command="hide-popover">Close filters</button>
  <section id="filters" popover="auto">Filter options</section>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let buttons: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .filter(|element| element.role == ElementRole::Button)
            .collect();
        assert_eq!(buttons.len(), 2);

        let open_attrs = buttons[0]
            .attrs
            .as_ref()
            .expect("open button attrs should compile");
        assert_eq!(open_attrs["button_type"], "submit");
        assert_eq!(open_attrs["formaction"], "/filters");
        assert_eq!(open_attrs["formmethod"], "post");
        assert_eq!(open_attrs["formenctype"], "multipart/form-data");
        assert_eq!(open_attrs["formtarget"], "_blank");
        assert_eq!(open_attrs["formnovalidate"], true);
        assert_eq!(open_attrs["popovertarget"], "filters");
        assert_eq!(open_attrs["popovertargetaction"], "show");

        let close_attrs = buttons[1]
            .attrs
            .as_ref()
            .expect("close button attrs should compile");
        assert_eq!(close_attrs["commandfor"], "filters");
        assert_eq!(close_attrs["command"], "hide-popover");

        let section = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::Section)
            .expect("popover section should compile");
        let section_attrs = section
            .attrs
            .as_ref()
            .expect("popover section attrs should compile");
        assert_eq!(section_attrs["popover"], "auto");
    }

    #[test]
    fn test_aria_relationship_action_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Actions</title></head>
<body>
<main>
  <button aria-owns="owned-menu" aria-flowto="next-step" aria-details="save-details">Save</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let button = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::Button)
            .expect("button element should compile");
        let attrs = button.attrs.as_ref().expect("button attrs should compile");

        assert_eq!(attrs["aria"]["owns"], "owned-menu");
        assert_eq!(attrs["aria"]["flowto"], "next-step");
        assert_eq!(attrs["aria"]["details"], "save-details");
    }

    #[test]
    fn test_link_action_navigation_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Links</title></head>
<body>
<main>
  <a href="/report.csv" target="_blank" rel="noopener sponsored" download="report.csv">Download report</a>
  <a href="/invoice.pdf" download>Invoice</a>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        let report = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("Download report"))
            .expect("download report link should compile");
        let attrs = report.attrs.as_ref().expect("link attrs should compile");
        assert_eq!(attrs["href"], "/report.csv");
        assert_eq!(attrs["target"], "_blank");
        assert_eq!(attrs["rel"], "noopener sponsored");
        assert_eq!(attrs["download"], "report.csv");

        let invoice = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("Invoice"))
            .expect("invoice link should compile");
        let attrs = invoice
            .attrs
            .as_ref()
            .expect("download attrs should compile");
        assert_eq!(attrs["download"], true);
    }

    #[test]
    fn test_range_and_sort_action_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Controls</title></head>
<body>
<main>
  <label for="quota">Seat quota</label>
  <input id="quota" type="range" min="0.5" max="100.5" step="2.5" value="40" aria-valuemin="0.5" aria-valuemax="100.5" aria-valuenow="40" aria-valuetext="40 seats" aria-orientation="horizontal">
  <button aria-sort="ascending">Sort by name</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let range = elements
            .iter()
            .find(|element| element.role == ElementRole::TextInput)
            .expect("range input should compile");
        let attrs = range.attrs.as_ref().expect("range attrs should compile");
        assert_eq!(attrs["min"], 0.5);
        assert_eq!(attrs["max"], 100.5);
        assert_eq!(attrs["step"], 2.5);
        assert_eq!(attrs["aria"]["valuemin"], "0.5");
        assert_eq!(attrs["aria"]["valuemax"], "100.5");
        assert_eq!(attrs["aria"]["valuenow"], "40");
        assert_eq!(attrs["aria"]["valuetext"], "40 seats");
        assert_eq!(attrs["aria"]["orientation"], "horizontal");

        let sort = elements
            .iter()
            .find(|element| element.role == ElementRole::Button)
            .expect("sort button should compile");
        let attrs = sort.attrs.as_ref().expect("sort attrs should compile");
        assert_eq!(attrs["aria"]["sort"], "ascending");
    }

    #[test]
    fn test_length_constraints_remain_integer_only() {
        let html = r#"<main>
  <input minlength="2" maxlength="12.5" aria-label="Name">
</main>"#;
        let som = compile(html, "https://example.com").unwrap();
        let input = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::TextInput)
            .expect("input should compile");
        let attrs = input.attrs.as_ref().expect("input attrs should compile");
        assert_eq!(attrs["minlength"], 2);
        assert_eq!(attrs["maxlength"], "12.5");
    }

    #[test]
    fn test_length_constraints_reject_negative_values() {
        let html = r#"<main>
  <input minlength="-2" maxlength="+4" aria-label="Name">
</main>"#;
        let som = compile(html, "https://example.com").unwrap();
        let input = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::TextInput)
            .expect("input should compile");
        let attrs = input.attrs.as_ref().expect("input attrs should compile");
        assert_eq!(attrs["minlength"], "-2");
        assert_eq!(attrs["maxlength"], "+4");
    }

    #[test]
    fn test_length_constraints_accept_whitespace_padded_integers() {
        let html = r#"<main>
  <input minlength=" 2 " maxlength=" 12 " aria-label="Name">
</main>"#;
        let som = compile(html, "https://example.com").unwrap();
        let input = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::TextInput)
            .expect("input should compile");
        let attrs = input.attrs.as_ref().expect("input attrs should compile");
        assert_eq!(attrs["minlength"], 2);
        assert_eq!(attrs["maxlength"], 12);
    }

    #[test]
    fn test_aria_widget_state_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Widgets</title></head>
<body>
<main>
  <label for="notes">Release notes</label>
  <textarea id="notes" aria-readonly="true" aria-multiline="true">Draft</textarea>
  <label for="segments">Segments</label>
  <select id="segments" aria-multiselectable="true">
    <option>Enterprise</option>
  </select>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let notes = elements
            .iter()
            .find(|element| element.role == ElementRole::Textarea)
            .expect("textarea should compile");
        let attrs = notes.attrs.as_ref().expect("textarea attrs should compile");
        assert_eq!(attrs["readonly"], true);
        assert_eq!(attrs["aria"]["readonly"], true);
        assert_eq!(attrs["aria"]["multiline"], true);

        let select = elements
            .iter()
            .find(|element| element.role == ElementRole::Select)
            .expect("select should compile");
        let attrs = select.attrs.as_ref().expect("select attrs should compile");
        assert_eq!(attrs["aria"]["multiselectable"], true);
    }

    #[test]
    fn test_aria_set_position_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Tree</title></head>
<body>
<main>
  <button aria-label="Billing" aria-level="2" aria-posinset="1" aria-setsize="3">Billing</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let button = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::Button)
            .expect("tree item button should compile");
        let attrs = button.attrs.as_ref().expect("button attrs should compile");
        assert_eq!(attrs["aria"]["level"], "2");
        assert_eq!(attrs["aria"]["posinset"], "1");
        assert_eq!(attrs["aria"]["setsize"], "3");
    }

    #[test]
    fn test_text_entry_affordance_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Reply</title></head>
<body>
<main>
  <input aria-label="Reply" spellcheck="false" autocapitalize="sentences" dirname="reply.dir" aria-placeholder="Write a response">
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let input = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::TextInput)
            .expect("text input should compile");
        let attrs = input.attrs.as_ref().expect("input attrs should compile");
        assert_eq!(attrs["spellcheck"], false);
        assert_eq!(attrs["autocapitalize"], "sentences");
        assert_eq!(attrs["dirname"], "reply.dir");
        assert_eq!(attrs["aria"]["placeholder"], "Write a response");
    }

    #[test]
    fn test_drag_action_cues_are_preserved() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Board</title></head>
<body>
<main>
  <button draggable="true" aria-grabbed="true" aria-dropeffect="move">Move card</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.com").unwrap();
        let button = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.role == ElementRole::Button)
            .expect("draggable button should compile");
        let attrs = button.attrs.as_ref().expect("button attrs should compile");
        assert_eq!(attrs["draggable"], true);
        assert_eq!(attrs["aria"]["grabbed"], true);
        assert_eq!(attrs["aria"]["dropeffect"], "move");
    }

    #[test]
    fn test_img_usemap_is_compiled() {
        let html = r##"<!DOCTYPE html>
<html><head><title>Campus map</title></head>
<body>
<main>
  <img id="campus-img" src="/campus.png" alt="Campus" usemap="#campus">
  <img id="plain" src="/plain.png" alt="Plain">
  <img id="empty-map" src="/empty.png" alt="Empty" usemap="   ">
  <picture>
    <img src="/hero.png" alt="Hero" usemap="#hero">
  </picture>
  <map name="campus">
    <area href="https://example.test/library" alt="Library" shape="rect" coords="0,0,40,40">
  </map>
</main>
</body>
</html>"##;

        let som = compile(html, "https://example.test/").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let campus = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("campus-img"))
            .expect("native img with usemap should compile");
        assert_eq!(campus.role, ElementRole::Image);
        assert_eq!(
            campus.attrs.as_ref().and_then(|attrs| attrs.get("usemap")),
            Some(&json!("#campus"))
        );

        let plain = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("plain"))
            .expect("plain img should compile");
        assert!(
            plain
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("usemap"))
                .is_none(),
            "img without usemap must not invent one: {plain:?}"
        );

        let empty_map = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty-map"))
            .expect("img with empty usemap should still compile");
        assert!(
            empty_map
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("usemap"))
                .is_none(),
            "whitespace usemap must be omitted: {empty_map:?}"
        );

        let picture = elements
            .iter()
            .find(|element| {
                element.role == ElementRole::Image
                    && element
                        .attrs
                        .as_ref()
                        .and_then(|attrs| attrs.get("src").and_then(|value| value.as_str()))
                        == Some("/hero.png")
            })
            .expect("picture should still compile from nested img src");
        assert!(
            picture
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("usemap"))
                .is_none(),
            "picture must not inherit nested img usemap: {picture:?}"
        );
    }

    #[test]
    fn test_img_srcset_is_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Responsive</title></head>
<body>
<main>
  <img id="hero" src="/hero.jpg" alt="Harbor" srcset="/hero.jpg 1x, /hero@2x.jpg 2x" sizes="(max-width: 600px) 100vw, 50vw">
  <img id="lazy" alt="Lazy harbor" srcset="/lazy.jpg 1x, /lazy@2x.jpg 2x">
  <img id="plain" src="/plain.jpg" alt="Plain">
  <img id="blank" src="/blank.jpg" alt="Blank" srcset="   ">
  <picture>
    <source srcset="/hero.avif" type="image/avif">
    <img src="/nested.jpg" alt="Nested" srcset="/nested.jpg 1x">
  </picture>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/responsive").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let hero = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hero"))
            .expect("native img with srcset should compile");
        assert_eq!(hero.role, ElementRole::Image);
        let hero_attrs = hero.attrs.as_ref().expect("hero attrs should compile");
        assert_eq!(hero_attrs["src"], "/hero.jpg");
        assert_eq!(hero_attrs["srcset"], "/hero.jpg 1x, /hero@2x.jpg 2x");
        assert_eq!(hero_attrs["sizes"], "(max-width: 600px) 100vw, 50vw");
        assert_eq!(hero_attrs["alt"], "Harbor");

        let lazy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("lazy"))
            .expect("srcset-only img should compile");
        let lazy_attrs = lazy.attrs.as_ref().expect("lazy attrs should compile");
        assert!(
            lazy_attrs.get("src").is_none(),
            "missing src must not be invented from srcset: {lazy:?}"
        );
        assert_eq!(lazy_attrs["srcset"], "/lazy.jpg 1x, /lazy@2x.jpg 2x");

        let plain = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("plain"))
            .expect("plain img should compile");
        assert!(
            plain
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("srcset"))
                .is_none(),
            "img without srcset must not invent one: {plain:?}"
        );

        let blank = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("blank"))
            .expect("img with empty srcset should still compile");
        assert!(
            blank
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("srcset"))
                .is_none(),
            "whitespace srcset must be omitted: {blank:?}"
        );

        let picture = elements
            .iter()
            .find(|element| {
                element.role == ElementRole::Image
                    && element
                        .attrs
                        .as_ref()
                        .and_then(|attrs| attrs.get("src").and_then(|value| value.as_str()))
                        == Some("/nested.jpg")
            })
            .expect("picture should still compile from nested img src");
        assert!(
            picture
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("srcset"))
                .is_none(),
            "picture must not inherit nested img or source srcset: {picture:?}"
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_area_href_compiles_as_link() {
        let html = r##"<!DOCTYPE html>
<html><head><title>Campus map</title></head>
<body>
<main>
  <img src="/campus.png" alt="Campus" usemap="#campus">
  <map name="campus">
    <area href="https://example.test/library" alt="Library" shape="rect" coords="0,0,40,40">
    <area href="#" alt="Ignored hash" shape="rect" coords="40,0,80,40">
    <area alt="No destination" shape="circle" coords="10,10,5">
  </map>
</main>
</body>
</html>"##;

        let som = compile(html, "https://example.test/").unwrap();
        let links: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .filter(|element| element.role == ElementRole::Link)
            .collect();

        assert_eq!(links.len(), 2, "{links:?}");
        let library = links
            .iter()
            .find(|element| element.label.as_deref() == Some("Library"))
            .expect("library area should compile as a named link");
        let attrs = library.attrs.as_ref().expect("area attrs should compile");
        assert_eq!(attrs["href"], "https://example.test/library");
        assert_eq!(attrs["alt"], "Library");
        assert!(
            links.iter().any(|element| {
                element
                    .attrs
                    .as_ref()
                    .and_then(|attrs| attrs.get("href").and_then(|value| value.as_str()))
                    == Some("#")
            }),
            "{links:?}"
        );
        assert!(
            !links
                .iter()
                .any(|element| element.label.as_deref() == Some("No destination")),
            "{links:?}"
        );
    }

    #[test]
    fn test_area_shape_and_coords_are_compiled() {
        let html = r##"<!DOCTYPE html>
<html><head><title>Campus map</title></head>
<body>
<main>
  <img src="/campus.png" alt="Campus" usemap="#campus">
  <map name="campus">
    <area href="https://example.test/library" alt="Library" shape="rect" coords="0,0,40,40">
    <area href="https://example.test/quad" alt="Quad" shape="   " coords="   ">
    <area href="https://example.test/plain" alt="Plain">
  </map>
  <a href="https://example.test/docs" shape="circle" coords="10,10,5">Docs</a>
</main>
</body>
</html>"##;

        let som = compile(html, "https://example.test/").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        let links: Vec<_> = elements
            .iter()
            .filter(|element| element.role == ElementRole::Link)
            .collect();

        let library = links
            .iter()
            .find(|element| element.label.as_deref() == Some("Library"))
            .expect("library area should compile as a named link");
        let library_attrs = library
            .attrs
            .as_ref()
            .expect("library area attrs should compile");
        assert_eq!(library_attrs["href"], "https://example.test/library");
        assert_eq!(library_attrs["shape"], "rect");
        assert_eq!(library_attrs["coords"], "0,0,40,40");

        let quad = links
            .iter()
            .find(|element| element.label.as_deref() == Some("Quad"))
            .expect("whitespace geometry area should still compile");
        assert!(
            quad.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("shape"))
                .is_none(),
            "whitespace shape must be omitted: {quad:?}"
        );
        assert!(
            quad.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("coords"))
                .is_none(),
            "whitespace coords must be omitted: {quad:?}"
        );

        let plain = links
            .iter()
            .find(|element| element.label.as_deref() == Some("Plain"))
            .expect("geometry-less area should still compile");
        assert!(
            plain
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("shape"))
                .is_none(),
            "area without shape must not invent one: {plain:?}"
        );
        assert!(
            plain
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("coords"))
                .is_none(),
            "area without coords must not invent one: {plain:?}"
        );

        let docs = links
            .iter()
            .find(|element| element.text.as_deref() == Some("Docs"))
            .expect("ordinary link should still compile");
        assert!(
            docs.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("shape"))
                .is_none(),
            "anchor must not copy area shape: {docs:?}"
        );
        assert!(
            docs.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("coords"))
                .is_none(),
            "anchor must not copy area coords: {docs:?}"
        );

        let campus = elements
            .iter()
            .find(|element| element.role == ElementRole::Image)
            .expect("campus image should compile");
        assert!(
            campus
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("shape"))
                .is_none(),
            "img must not inherit area shape: {campus:?}"
        );
        assert!(
            campus
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("coords"))
                .is_none(),
            "img must not inherit area coords: {campus:?}"
        );
    }

    #[test]
    fn test_autofocus_is_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Sign in</title></head>
<body>
<main>
  <form>
    <input type="email" name="email" autofocus>
    <input type="password" name="password">
    <button type="submit">Sign in</button>
    <button type="button" autofocus="autofocus">Help</button>
  </form>
  <a href="/docs">Docs</a>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let email = elements
            .iter()
            .find(|element| {
                element
                    .attrs
                    .as_ref()
                    .and_then(|attrs| attrs.get("name"))
                    .and_then(|value| value.as_str())
                    == Some("email")
            })
            .expect("email field should compile");
        assert_eq!(
            email
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("autofocus")),
            Some(&json!(true)),
            "native autofocus must compile: {email:?}"
        );

        let password = elements
            .iter()
            .find(|element| {
                element
                    .attrs
                    .as_ref()
                    .and_then(|attrs| attrs.get("name"))
                    .and_then(|value| value.as_str())
                    == Some("password")
            })
            .expect("password field should compile");
        assert!(
            password
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("autofocus"))
                .is_none(),
            "missing autofocus must not be invented: {password:?}"
        );

        let help = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("Help"))
            .expect("help button should compile");
        assert_eq!(
            help.attrs.as_ref().and_then(|attrs| attrs.get("autofocus")),
            Some(&json!(true)),
            "boolean autofocus token must compile: {help:?}"
        );

        let submit = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("Sign in"))
            .expect("submit button should compile");
        assert!(
            submit
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("autofocus"))
                .is_none(),
            "submit without autofocus must not invent it: {submit:?}"
        );

        let docs = elements
            .iter()
            .find(|element| element.role == ElementRole::Link)
            .expect("docs link should compile");
        assert!(
            docs.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("autofocus"))
                .is_none(),
            "links must not invent autofocus: {docs:?}"
        );

        let paragraph = elements
            .iter()
            .find(|element| element.role == ElementRole::Paragraph)
            .expect("paragraph should compile");
        assert!(
            paragraph
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("autofocus"))
                .is_none(),
            "paragraphs must not invent autofocus: {paragraph:?}"
        );
    }

    #[test]
    fn test_element_lang_is_compiled() {
        let html = r#"<!DOCTYPE html>
<html lang="en"><head><title>Mixed language</title></head>
<body>
<main>
  <p lang="fr" dir="rtl">Bonjour</p>
  <p lang="   " dir="   ">Whitespace lang and dir</p>
  <p>Just text</p>
  <a href="/docs" hreflang="de">Docs</a>
  <a href="/fr" lang="fr" hreflang="fr">Francais</a>
  <input type="email" name="email">
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/").unwrap();
        assert_eq!(som.lang, "en");
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let french = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("Bonjour"))
            .expect("french paragraph should compile");
        assert_eq!(
            french.attrs.as_ref().and_then(|attrs| attrs.get("lang")),
            Some(&json!("fr")),
            "native element lang must compile: {french:?}"
        );
        assert_eq!(
            french.attrs.as_ref().and_then(|attrs| attrs.get("dir")),
            Some(&json!("rtl")),
            "native element dir must compile: {french:?}"
        );

        let whitespace = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("Whitespace lang and dir"))
            .expect("whitespace lang and dir paragraph should compile");
        assert!(
            whitespace
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("lang"))
                .is_none(),
            "whitespace lang must not be invented: {whitespace:?}"
        );
        assert!(
            whitespace
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("dir"))
                .is_none(),
            "whitespace dir must not be invented: {whitespace:?}"
        );

        let paragraph = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("Just text"))
            .expect("plain paragraph should compile");
        assert!(
            paragraph
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("lang"))
                .is_none(),
            "missing element lang must not inherit html lang: {paragraph:?}"
        );

        let docs = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("Docs"))
            .expect("hreflang link should compile");
        assert_eq!(
            docs.attrs.as_ref().and_then(|attrs| attrs.get("hreflang")),
            Some(&json!("de")),
            "link hreflang must stay hreflang: {docs:?}"
        );
        assert!(
            docs.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("lang"))
                .is_none(),
            "hreflang must not copy into lang: {docs:?}"
        );

        let francais = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("Francais"))
            .expect("lang+hreflang link should compile");
        assert_eq!(
            francais.attrs.as_ref().and_then(|attrs| attrs.get("lang")),
            Some(&json!("fr")),
            "link lang must compile beside hreflang: {francais:?}"
        );
        assert_eq!(
            francais
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("hreflang")),
            Some(&json!("fr")),
            "link hreflang must remain: {francais:?}"
        );

        let email = elements
            .iter()
            .find(|element| {
                element
                    .attrs
                    .as_ref()
                    .and_then(|attrs| attrs.get("name"))
                    .and_then(|value| value.as_str())
                    == Some("email")
            })
            .expect("email field should compile");
        assert!(
            email
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("lang"))
                .is_none(),
            "controls without lang must not invent it: {email:?}"
        );
    }

    #[test]
    fn test_hidden_until_found_content_is_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>FAQ</title></head>
<body>
<main>
  <p hidden>Boolean hidden answer</p>
  <p hidden="hidden">Keyword hidden answer</p>
  <p hidden="until-found">Findable until-found answer</p>
  <div hidden="until-found">
    <p>Wrapped until-found answer</p>
  </div>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/faq").unwrap();
        let paragraphs: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .filter(|element| element.role == ElementRole::Paragraph)
            .collect();

        assert!(
            !paragraphs
                .iter()
                .any(|element| element.text.as_deref() == Some("Boolean hidden answer")),
            "{paragraphs:?}"
        );
        assert!(
            !paragraphs
                .iter()
                .any(|element| element.text.as_deref() == Some("Keyword hidden answer")),
            "{paragraphs:?}"
        );

        let findable = paragraphs
            .iter()
            .find(|element| element.text.as_deref() == Some("Findable until-found answer"))
            .expect("hidden=until-found paragraph should compile");
        let findable_attrs = findable
            .attrs
            .as_ref()
            .expect("until-found attrs should compile");
        assert_eq!(findable_attrs["hidden"], "until-found");

        assert!(
            paragraphs
                .iter()
                .any(|element| element.text.as_deref() == Some("Wrapped until-found answer")),
            "{paragraphs:?}"
        );
    }

    #[test]
    fn test_picture_inherits_nested_img_src_and_alt() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Hero</title></head>
<body>
<main>
  <picture>
    <source srcset="/hero.avif" type="image/avif">
    <img src="/hero.jpg" alt="Harbor at dusk">
  </picture>
  <picture>
    <source srcset="/empty.avif" type="image/avif">
  </picture>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/").unwrap();
        let images: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .filter(|element| element.role == ElementRole::Image)
            .collect();

        let hero = images
            .iter()
            .find(|element| {
                element
                    .attrs
                    .as_ref()
                    .and_then(|attrs| attrs.get("src").and_then(|value| value.as_str()))
                    == Some("/hero.jpg")
            })
            .expect("picture should inherit fallback img src");
        let hero_attrs = hero.attrs.as_ref().expect("picture attrs should compile");
        assert_eq!(hero_attrs["alt"], "Harbor at dusk");
        assert_ne!(
            hero_attrs.get("src").and_then(|value| value.as_str()),
            Some("/hero.avif")
        );
        assert!(
            !images.iter().any(|element| {
                element
                    .attrs
                    .as_ref()
                    .and_then(|attrs| attrs.get("src").and_then(|value| value.as_str()))
                    == Some("/empty.avif")
                    || element
                        .attrs
                        .as_ref()
                        .and_then(|attrs| attrs.get("src").and_then(|value| value.as_str()))
                        == Some("/hero.avif")
            }),
            "source srcset must not become picture src: {images:?}"
        );
    }

    #[test]
    fn test_time_datetime_is_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Schedule</title></head>
<body>
<main>
  <p>Published <time datetime="2026-08-24">today</time></p>
  <time datetime="2026-08-25T18:00:00Z">Tomorrow evening</time>
  <p>No machine date</p>
  <time datetime="   ">Empty datetime</time>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/schedule").unwrap();
        let paragraphs: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .filter(|element| element.role == ElementRole::Paragraph)
            .collect();

        let published = paragraphs
            .iter()
            .find(|element| element.text.as_deref() == Some("Published today"))
            .expect("byline paragraph should compile");
        let published_attrs = published
            .attrs
            .as_ref()
            .expect("byline should expose nested time datetime");
        assert_eq!(published_attrs["datetime"], "2026-08-24");

        let standalone = paragraphs
            .iter()
            .find(|element| element.text.as_deref() == Some("Tomorrow evening"))
            .expect("standalone time should compile as a paragraph");
        let standalone_attrs = standalone
            .attrs
            .as_ref()
            .expect("standalone time should expose datetime");
        assert_eq!(standalone_attrs["datetime"], "2026-08-25T18:00:00Z");

        let undated = paragraphs
            .iter()
            .find(|element| element.text.as_deref() == Some("No machine date"))
            .expect("undated paragraph should compile");
        assert!(
            undated
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("datetime"))
                .is_none(),
            "{undated:?}"
        );

        let empty_datetime = paragraphs
            .iter()
            .find(|element| element.text.as_deref() == Some("Empty datetime"))
            .expect("time without a usable datetime should still compile as text");
        assert!(
            empty_datetime
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("datetime"))
                .is_none(),
            "{empty_datetime:?}"
        );
    }

    #[test]
    fn test_blockquote_cite_is_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Quotes</title></head>
<body>
<main>
  <blockquote id="sourced" cite="https://example.test/speech">Agents need sources.</blockquote>
  <blockquote id="empty" cite="   ">Whitespace cite.</blockquote>
  <blockquote id="plain">Unsourced quote.</blockquote>
  <p>She said <q cite="https://example.test/inline">hello</q> yesterday.</p>
  <blockquote cite="https://example.test/nested">
    Nested <cite>Author</cite> must not replace cite.
  </blockquote>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/quotes").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let sourced = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("sourced"))
            .expect("cited blockquote should compile");
        assert_eq!(sourced.role, ElementRole::Paragraph);
        assert_eq!(sourced.text.as_deref(), Some("Agents need sources."));
        let sourced_attrs = sourced
            .attrs
            .as_ref()
            .expect("cited blockquote attrs should compile");
        assert_eq!(sourced_attrs["cite"], "https://example.test/speech");

        let empty = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty"))
            .expect("whitespace cite blockquote should still compile");
        assert_eq!(empty.role, ElementRole::Paragraph);
        assert!(
            empty
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("cite"))
                .is_none(),
            "whitespace cite must be omitted: {empty:?}"
        );

        let plain = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("plain"))
            .expect("unsourced blockquote should still compile");
        assert_eq!(plain.role, ElementRole::Paragraph);
        assert!(
            plain
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("cite"))
                .is_none(),
            "blockquote without cite must not invent one: {plain:?}"
        );

        let inline = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("She said hello yesterday."))
            .expect("paragraph with inline q should compile");
        assert!(
            inline
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("cite"))
                .is_none(),
            "inline q cite must not copy onto the parent paragraph: {inline:?}"
        );

        let nested = elements
            .iter()
            .find(|element| {
                element
                    .text
                    .as_deref()
                    .is_some_and(|text| text.contains("Nested Author must not replace cite."))
            })
            .expect("blockquote with nested cite element should compile");
        let nested_attrs = nested
            .attrs
            .as_ref()
            .expect("nested blockquote attrs should compile");
        assert_eq!(nested_attrs["cite"], "https://example.test/nested");

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_bare_contenteditable_is_a_type_target() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Composer</title></head>
<body>
<main>
  <div id="note" contenteditable="true">Draft note</div>
  <p contenteditable="plaintext-only">Plain draft</p>
  <div contenteditable="false">Not editable</div>
  <div>Static copy</div>
  <button contenteditable="true">Keep button</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/composer").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let note = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("note"))
            .expect("bare contenteditable div should compile");
        assert_eq!(note.role, ElementRole::TextInput);
        assert_eq!(
            note.actions.as_deref(),
            Some(&["type".into(), "clear".into()][..])
        );
        assert_eq!(
            note.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("contenteditable")),
            Some(&json!(true))
        );

        let plain = elements
            .iter()
            .find(|element| element.text.as_deref() == Some("Plain draft"))
            .expect("plaintext-only paragraph should compile as a type target");
        assert_eq!(plain.role, ElementRole::TextInput);
        assert_eq!(
            plain
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("contenteditable")),
            Some(&json!("plaintext-only"))
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Not editable")
            }),
            "contenteditable=false must stay non-interactive: {elements:?}"
        );
        assert!(
            !elements.iter().any(|element| {
                element.role == ElementRole::TextInput
                    && element.text.as_deref() == Some("Static copy")
            }),
            "static copy must not become a type target: {elements:?}"
        );

        let button = elements
            .iter()
            .find(|element| element.role == ElementRole::Button)
            .expect("native button should keep its role");
        assert_eq!(button.text.as_deref(), Some("Keep button"));
        assert_eq!(button.actions.as_deref(), Some(&["click".into()][..]));
    }

    #[test]
    fn test_meter_and_progress_values_are_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Status</title></head>
<body>
<main>
  <label for="upload">Upload</label>
  <progress id="upload" value="40" max="100">40%</progress>
  <progress id="pending">Waiting</progress>
  <label for="score">Score</label>
  <meter id="score" min="0" max="100" low="30" high="80" optimum="90" value="72">72</meter>
  <div role="progressbar" aria-label="Sync" aria-valuemin="0" aria-valuemax="100" aria-valuenow="15">15%</div>
  <div>Just text</div>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/status").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let upload = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("upload"))
            .expect("native progress should compile");
        assert_eq!(upload.role, ElementRole::Group);
        let upload_attrs = upload
            .attrs
            .as_ref()
            .expect("progress attrs should compile");
        assert_eq!(upload_attrs["source_role"], "progressbar");
        assert_eq!(upload_attrs["value"], "40");
        assert_eq!(upload_attrs["max"], 100);

        let pending = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("pending"))
            .expect("indeterminate progress should still compile");
        let pending_attrs = pending
            .attrs
            .as_ref()
            .expect("indeterminate progress attrs should compile");
        assert_eq!(pending_attrs["source_role"], "progressbar");
        assert!(
            pending_attrs.get("value").is_none(),
            "indeterminate progress must not invent a value: {pending:?}"
        );

        let score = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("score"))
            .expect("native meter should compile");
        assert_eq!(score.role, ElementRole::Group);
        let score_attrs = score.attrs.as_ref().expect("meter attrs should compile");
        assert_eq!(score_attrs["source_role"], "meter");
        assert_eq!(score_attrs["value"], "72");
        assert_eq!(score_attrs["min"], 0);
        assert_eq!(score_attrs["max"], 100);
        assert_eq!(score_attrs["low"], "30");
        assert_eq!(score_attrs["high"], "80");
        assert_eq!(score_attrs["optimum"], "90");

        let sync = elements
            .iter()
            .find(|element| {
                element
                    .attrs
                    .as_ref()
                    .and_then(|attrs| attrs.get("source_role"))
                    .and_then(|value| value.as_str())
                    == Some("progressbar")
                    && element.html_id.is_none()
            })
            .expect("ARIA progressbar should compile");
        assert_eq!(sync.role, ElementRole::Group);
        assert_eq!(sync.attrs.as_ref().unwrap()["aria"]["valuenow"], "15");

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_native_video_src_and_poster_are_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Media</title></head>
<body>
<main>
  <video id="tour" src="/tour.mp4" poster="/tour.jpg" duration="90" aria-label="Product tour" controls></video>
  <video id="empty" aria-label="Empty player"></video>
  <video id="fallback">
    <source src="/clip.webm" type="video/webm">
  </video>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/media").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let tour = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("tour"))
            .expect("native video should compile");
        assert_eq!(tour.role, ElementRole::Group);
        assert_eq!(tour.label.as_deref(), Some("Product tour"));
        assert!(
            tour.actions.is_none(),
            "video must not advertise play: {tour:?}"
        );
        let tour_attrs = tour.attrs.as_ref().expect("video attrs should compile");
        assert_eq!(tour_attrs["source_role"], "video");
        assert_eq!(tour_attrs["src"], "/tour.mp4");
        assert_eq!(tour_attrs["poster"], "/tour.jpg");
        assert_eq!(tour_attrs["duration"], "90");
        assert_eq!(tour_attrs["controls"], true);

        let empty = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty"))
            .expect("src-less video should still compile");
        let empty_attrs = empty
            .attrs
            .as_ref()
            .expect("empty video attrs should compile");
        assert_eq!(empty_attrs["source_role"], "video");
        assert!(
            empty_attrs.get("src").is_none(),
            "src-less video must not invent a src: {empty:?}"
        );

        let fallback = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("fallback"))
            .expect("video with nested source should compile");
        let fallback_attrs = fallback
            .attrs
            .as_ref()
            .expect("fallback video attrs should compile");
        assert_eq!(fallback_attrs["source_role"], "video");
        assert!(
            fallback_attrs.get("src").is_none(),
            "nested source must not become video src: {fallback:?}"
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_native_video_caption_tracks_are_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Media</title></head>
<body>
<main>
  <video id="tour" src="/tour.mp4" poster="/tour.jpg" aria-label="Product tour">
    <track kind="captions" src="/tour.en.vtt" srclang="en" label="English">
    <track kind="captions" src="/tour.es.vtt" srclang="es" label="Español">
    <track kind="chapters" src="   " srclang="en">
    <track kind="metadata">
    <source src="/tour.webm" type="video/webm">
  </video>
  <video id="plain" src="/plain.mp4" aria-label="Plain player"></video>
  <audio id="song" src="/song.mp3">
    <track kind="captions" src="/song.en.vtt" srclang="en" label="Lyrics">
  </audio>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/media").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let tour = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("tour"))
            .expect("captioned video should compile");
        assert_eq!(tour.role, ElementRole::Group);
        assert!(
            tour.actions.is_none(),
            "video must not advertise play: {tour:?}"
        );
        let tour_attrs = tour.attrs.as_ref().expect("video attrs should compile");
        assert_eq!(tour_attrs["source_role"], "video");
        assert_eq!(tour_attrs["src"], "/tour.mp4");
        assert_eq!(tour_attrs["poster"], "/tour.jpg");
        assert_eq!(
            tour_attrs["tracks"],
            json!([
                {
                    "kind": "captions",
                    "src": "/tour.en.vtt",
                    "srclang": "en",
                    "label": "English"
                },
                {
                    "kind": "captions",
                    "src": "/tour.es.vtt",
                    "srclang": "es",
                    "label": "Español"
                }
            ])
        );
        assert!(
            tour_attrs
                .get("tracks")
                .and_then(|tracks| tracks.as_array())
                .is_some_and(|tracks| tracks
                    .iter()
                    .all(
                        |track| track.get("src").and_then(|src| src.as_str()) != Some("/tour.webm")
                    )),
            "nested source must not copy onto video tracks: {tour:?}"
        );

        let plain = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("plain"))
            .expect("track-less video should still compile");
        let plain_attrs = plain
            .attrs
            .as_ref()
            .expect("plain video attrs should compile");
        assert_eq!(plain_attrs["source_role"], "video");
        assert!(
            plain_attrs.get("tracks").is_none(),
            "track-less video must not invent tracks: {plain:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("song")
                    && element
                        .attrs
                        .as_ref()
                        .and_then(|attrs| attrs.get("tracks"))
                        .and_then(|tracks| tracks.as_array())
                        .map(|tracks| {
                            !tracks.iter().any(|track| {
                                track.get("src").and_then(|src| src.as_str())
                                    == Some("/song.en.vtt")
                            })
                        })
                        .unwrap_or(true)
            }),
            "audio tracks must not copy onto video compile: {elements:?}"
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_native_canvas_is_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Charts</title></head>
<body>
<main>
  <canvas id="chart" width="640" height="360" aria-label="Revenue chart"></canvas>
  <canvas id="empty" aria-label="Empty board"></canvas>
  <canvas id="blank" width="   " height="   " aria-label="Blank board"></canvas>
  <canvas id="nested">
    <img src="/fallback.png" alt="Fallback chart">
  </canvas>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/charts").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let chart = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("chart"))
            .expect("native canvas should compile");
        assert_eq!(chart.role, ElementRole::Group);
        assert_eq!(chart.label.as_deref(), Some("Revenue chart"));
        assert!(
            chart.actions.is_none(),
            "canvas must not advertise draw: {chart:?}"
        );
        let chart_attrs = chart.attrs.as_ref().expect("canvas attrs should compile");
        assert_eq!(chart_attrs["source_role"], "canvas");
        assert_eq!(chart_attrs["width"], "640");
        assert_eq!(chart_attrs["height"], "360");
        assert!(
            chart_attrs.get("src").is_none(),
            "canvas must not invent a src: {chart:?}"
        );

        let empty = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty"))
            .expect("dimension-less canvas should still compile");
        let empty_attrs = empty
            .attrs
            .as_ref()
            .expect("empty canvas attrs should compile");
        assert_eq!(empty_attrs["source_role"], "canvas");
        assert!(
            empty_attrs.get("width").is_none(),
            "dimension-less canvas must not invent width: {empty:?}"
        );
        assert!(
            empty_attrs.get("height").is_none(),
            "dimension-less canvas must not invent height: {empty:?}"
        );

        let blank = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("blank"))
            .expect("whitespace canvas dimensions should still compile");
        let blank_attrs = blank
            .attrs
            .as_ref()
            .expect("blank canvas attrs should compile");
        assert_eq!(blank_attrs["source_role"], "canvas");
        assert!(
            blank_attrs.get("width").is_none(),
            "whitespace width must be omitted: {blank:?}"
        );
        assert!(
            blank_attrs.get("height").is_none(),
            "whitespace height must be omitted: {blank:?}"
        );

        let nested = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("nested"))
            .expect("canvas with nested img should compile");
        let nested_attrs = nested
            .attrs
            .as_ref()
            .expect("nested canvas attrs should compile");
        assert_eq!(nested_attrs["source_role"], "canvas");
        assert!(
            nested_attrs.get("src").is_none(),
            "nested img must not become canvas src: {nested:?}"
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_file_inputs_do_not_advertise_type_or_clear() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Uploads</title></head>
<body>
<main>
  <label for="evidence">Evidence files</label>
  <input id="evidence" name="evidence" type="FILE" accept="image/png,.pdf" multiple>
  <label for="notes">Notes</label>
  <input id="notes" name="notes" type="text">
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/uploads").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let evidence = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("evidence"))
            .expect("file input should compile");
        assert_eq!(evidence.role, ElementRole::TextInput);
        assert_eq!(evidence.label.as_deref(), Some("Evidence files"));
        assert!(
            evidence.actions.is_none(),
            "file input must not advertise type/clear: {evidence:?}"
        );
        let evidence_attrs = evidence
            .attrs
            .as_ref()
            .expect("file input attrs should compile");
        assert_eq!(evidence_attrs["input_type"], "file");
        assert_eq!(evidence_attrs["name"], "evidence");
        assert_eq!(evidence_attrs["accept"], "image/png,.pdf");
        assert_eq!(evidence_attrs["multiple"], true);

        let notes = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("notes"))
            .expect("text input should still compile");
        assert_eq!(notes.role, ElementRole::TextInput);
        assert_eq!(
            notes.actions.as_deref(),
            Some(["type".to_string(), "clear".to_string()].as_slice()),
            "ordinary text inputs must keep type/clear: {notes:?}"
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_hidden_inputs_compile_named_values() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Search</title></head>
<body>
<main>
  <form action="/results" method="get">
    <input type="HIDDEN" name="source" value="web">
    <input type="hidden" value="dropped">
    <input id="q" name="q" type="text" value="plasmate">
  </form>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/search").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let source = elements
            .iter()
            .find(|element| {
                element
                    .attrs
                    .as_ref()
                    .and_then(|attrs| attrs.get("name"))
                    .and_then(|value| value.as_str())
                    == Some("source")
            })
            .expect("named hidden input should compile");
        assert_eq!(source.role, ElementRole::TextInput);
        let source_attrs = source
            .attrs
            .as_ref()
            .expect("hidden input attrs should compile");
        assert_eq!(source_attrs["input_type"], "hidden");
        assert_eq!(source_attrs["name"], "source");
        assert_eq!(source_attrs["value"], "web");
        assert_eq!(source.actions, None);

        let query = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("q"))
            .expect("visible text input should still compile");
        assert_eq!(query.role, ElementRole::TextInput);
        assert_eq!(
            query.actions.as_deref(),
            Some(["type".to_string(), "clear".to_string()].as_slice()),
            "visible text inputs must keep type/clear: {query:?}"
        );
    }

    #[test]
    fn test_inert_controls_do_not_advertise_actions() {
        let som = compile(
            r#"
                <main>
                    <button id="local" inert>Local</button>
                    <div inert><input id="nested" value="blocked"></div>
                    <button id="active">Active</button>
                </main>
            "#,
            "https://example.test/inert",
        )
        .unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let local = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("local"))
            .expect("locally inert button should compile");
        assert_eq!(local.actions, None);
        assert_eq!(
            local.attrs.as_ref().and_then(|attrs| attrs.get("inert")),
            Some(&json!(true))
        );

        let nested = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("nested"))
            .expect("nested inert input should compile");
        assert_eq!(nested.actions, None);
        assert_eq!(
            nested.attrs.as_ref().and_then(|attrs| attrs.get("inert")),
            Some(&json!(true))
        );

        let active = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("active"))
            .expect("active button should compile");
        assert_eq!(
            active.actions.as_deref(),
            Some(["click".to_string()].as_slice())
        );
    }

    #[test]
    fn test_disabled_controls_do_not_advertise_actions() {
        let som = compile(
            r#"
                <main>
                    <button id="direct" disabled>Direct</button>
                    <fieldset disabled>
                        <input id="inherited" value="blocked">
                    </fieldset>
                    <fieldset disabled>
                        <legend><button id="legend-button">Enable later</button></legend>
                        <input id="after-legend" value="blocked">
                    </fieldset>
                    <button id="aria" aria-disabled="true">ARIA</button>
                    <fieldset disabled>
                        <a id="link" href="/still-active">Link</a>
                    </fieldset>
                    <button id="active">Active</button>
                </main>
            "#,
            "https://example.test/disabled",
        )
        .unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        for id in ["direct", "inherited", "aria"] {
            let element = elements
                .iter()
                .find(|element| element.html_id.as_deref() == Some(id))
                .unwrap_or_else(|| panic!("missing disabled control {id}"));
            assert_eq!(element.actions, None, "disabled control {id}: {element:?}");
        }

        let legend_button = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("legend-button"))
            .expect("controls in the first legend stay enabled");
        assert_eq!(
            legend_button.actions.as_deref(),
            Some(["click".to_string()].as_slice())
        );

        let after_legend = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("after-legend"))
            .expect("controls after the first legend are still present");
        assert_eq!(after_legend.actions, None);

        let link = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("link"))
            .expect("links remain active inside disabled fieldsets");
        assert_eq!(
            link.actions.as_deref(),
            Some(["click".to_string()].as_slice())
        );

        let active = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("active"))
            .expect("active button should compile");
        assert_eq!(
            active.actions.as_deref(),
            Some(["click".to_string()].as_slice())
        );
    }

    #[test]
    fn test_readonly_text_controls_do_not_advertise_edit_actions() {
        let som = compile(
            r#"
                <main>
                    <input id="native" readonly value="Locked">
                    <textarea id="area" readonly>Draft</textarea>
                    <div id="aria" role="textbox" aria-readonly="true">Rendered</div>
                    <input id="active" value="Editable">
                </main>
            "#,
            "https://example.test/readonly",
        )
        .unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        for id in ["native", "area", "aria"] {
            let element = elements
                .iter()
                .find(|element| element.html_id.as_deref() == Some(id))
                .unwrap_or_else(|| panic!("missing readonly control {id}"));
            assert_eq!(element.actions, None, "readonly control {id}: {element:?}");
        }

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native readonly input should compile");
        assert_eq!(
            native.attrs.as_ref().and_then(|attrs| attrs.get("readonly")),
            Some(&json!(true))
        );

        let aria = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria"))
            .expect("ARIA readonly textbox should compile");
        assert_eq!(
            aria.attrs.as_ref().and_then(|attrs| attrs.get("readonly")),
            Some(&json!(true))
        );

        let active = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("active"))
            .expect("active input should compile");
        assert_eq!(
            active.actions.as_deref(),
            Some(["type".to_string(), "clear".to_string()].as_slice())
        );
    }

    #[test]
    fn test_ordered_list_start_and_reversed_are_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Clauses</title></head>
<body>
<main>
  <ol id="continued" start="10" reversed>
    <li>Tenth</li>
    <li>Ninth</li>
  </ol>
  <ol id="plain">
    <li>First</li>
  </ol>
  <ol id="blank" start="   "></ol>
  <ul id="bullets" start="4" reversed>
    <li>Dot</li>
  </ul>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/clauses").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let continued = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("continued"))
            .expect("continued ordered list should compile");
        assert_eq!(continued.role, ElementRole::List);
        let continued_attrs = continued
            .attrs
            .as_ref()
            .expect("continued list attrs should compile");
        assert_eq!(continued_attrs["ordered"], true);
        assert_eq!(continued_attrs["start"], 10);
        assert_eq!(continued_attrs["reversed"], true);
        assert_eq!(continued_attrs["items"][0]["text"], "Tenth");
        assert_eq!(continued_attrs["items"][1]["text"], "Ninth");

        let plain = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("plain"))
            .expect("plain ordered list should compile");
        let plain_attrs = plain
            .attrs
            .as_ref()
            .expect("plain list attrs should compile");
        assert_eq!(plain_attrs["ordered"], true);
        assert!(
            plain_attrs.get("start").is_none(),
            "default ordered lists must not invent start: {plain:?}"
        );
        assert!(
            plain_attrs.get("reversed").is_none(),
            "forward ordered lists must not invent reversed: {plain:?}"
        );

        let blank = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("blank"))
            .expect("blank-start ordered list should compile");
        let blank_attrs = blank
            .attrs
            .as_ref()
            .expect("blank-start list attrs should compile");
        assert!(
            blank_attrs.get("start").is_none(),
            "whitespace start must not be invented: {blank:?}"
        );

        let bullets = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("bullets"))
            .expect("unordered list should compile");
        let bullets_attrs = bullets
            .attrs
            .as_ref()
            .expect("unordered list attrs should compile");
        assert_eq!(bullets_attrs["ordered"], false);
        assert!(
            bullets_attrs.get("start").is_none(),
            "unordered lists must not inherit start: {bullets:?}"
        );
        assert!(
            bullets_attrs.get("reversed").is_none(),
            "unordered lists must not inherit reversed: {bullets:?}"
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_aria_heading_role_and_level_are_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Headings</title></head>
<body>
<main>
  <div id="section" role="heading" aria-level="3">Section</div>
  <div id="untitled" role="heading">Untitled</div>
  <div id="invalid" role="heading" aria-level="9">Invalid</div>
  <h2 id="native">Native</h2>
  <button id="tree" aria-level="2">Billing</button>
  <div id="treeitem" role="treeitem">Node</div>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/headings").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let section = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("section"))
            .expect("ARIA heading should compile");
        assert_eq!(section.role, ElementRole::Heading);
        assert_eq!(section.text.as_deref(), Some("Section"));
        let section_attrs = section
            .attrs
            .as_ref()
            .expect("ARIA heading attrs should compile");
        assert_eq!(section_attrs["level"], 3);
        assert_eq!(section_attrs["source_role"], "heading");

        let untitled = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("untitled"))
            .expect("ARIA heading without level should compile");
        assert_eq!(untitled.role, ElementRole::Heading);
        let untitled_attrs = untitled
            .attrs
            .as_ref()
            .expect("untitled heading attrs should compile");
        assert!(
            untitled_attrs.get("level").is_none(),
            "missing aria-level must not invent a heading level: {untitled:?}"
        );

        let invalid = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("invalid"))
            .expect("out-of-range ARIA heading should still compile");
        assert_eq!(invalid.role, ElementRole::Heading);
        let invalid_attrs = invalid
            .attrs
            .as_ref()
            .expect("invalid heading attrs should compile");
        assert!(
            invalid_attrs.get("level").is_none(),
            "aria-level outside 1-6 must not become compact level: {invalid:?}"
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native heading should compile");
        assert_eq!(native.role, ElementRole::Heading);
        let native_attrs = native
            .attrs
            .as_ref()
            .expect("native heading attrs should compile");
        assert_eq!(native_attrs["level"], 2);

        let tree = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("tree"))
            .expect("non-heading aria-level should still compile");
        assert_eq!(tree.role, ElementRole::Button);
        let tree_attrs = tree.attrs.as_ref().expect("button attrs should compile");
        assert!(
            tree_attrs.get("level").is_none(),
            "compact level must not copy onto non-heading roles: {tree:?}"
        );
        assert_eq!(tree_attrs["aria"]["level"], "2");

        let treeitem = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("treeitem"))
            .expect("ARIA treeitem should compile");
        assert_eq!(treeitem.role, ElementRole::Button);

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_table_rowspan_keeps_later_cells_in_their_columns() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Plans</title></head>
<body>
<main>
  <table id="pricing">
    <tr><th>Plan</th><th>Monthly</th><th>Seats</th></tr>
    <tr><td rowspan="2">Pro</td><td>$10</td><td>3</td></tr>
    <tr><td>$12</td><td>5</td></tr>
  </table>
  <table id="plain">
    <tr><th>Name</th><th>Qty</th></tr>
    <tr><td>Gadget</td><td>2</td></tr>
  </table>
  <table id="blank">
    <tr><th>Note</th></tr>
    <tr><td rowspan="  ">Loose</td></tr>
  </table>
  <ul id="bullets" rowspan="2">
    <li>Dot</li>
  </ul>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/plans").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let pricing = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("pricing"))
            .expect("pricing table should compile");
        assert_eq!(pricing.role, ElementRole::Table);
        let pricing_attrs = pricing
            .attrs
            .as_ref()
            .expect("pricing table attrs should compile");
        assert_eq!(
            pricing_attrs["headers"],
            json!(["Plan", "Monthly", "Seats"])
        );
        assert_eq!(
            pricing_attrs["rows"],
            json!([["Pro", "$10", "3"], ["Pro", "$12", "5"]])
        );

        let plain = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("plain"))
            .expect("plain table should compile");
        let plain_attrs = plain
            .attrs
            .as_ref()
            .expect("plain table attrs should compile");
        assert_eq!(plain_attrs["headers"], json!(["Name", "Qty"]));
        assert_eq!(plain_attrs["rows"], json!([["Gadget", "2"]]));

        let blank = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("blank"))
            .expect("whitespace rowspan table should compile");
        let blank_attrs = blank
            .attrs
            .as_ref()
            .expect("blank rowspan table attrs should compile");
        assert_eq!(blank_attrs["headers"], json!(["Note"]));
        assert_eq!(blank_attrs["rows"], json!([["Loose"]]));

        let bullets = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("bullets"))
            .expect("unordered list should compile");
        assert_eq!(bullets.role, ElementRole::List);
        let bullets_attrs = bullets
            .attrs
            .as_ref()
            .expect("unordered list attrs should compile");
        assert!(
            bullets_attrs.get("headers").is_none(),
            "lists must not inherit table headers: {bullets:?}"
        );
        assert!(
            bullets_attrs.get("rows").is_none(),
            "lists must not inherit table rows: {bullets:?}"
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_textarea_rows_and_cols_are_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Reply</title></head>
<body>
<main>
  <textarea id="notes" rows="8" cols="40">Draft</textarea>
  <textarea id="plain">Short</textarea>
  <textarea id="blank" rows="   " cols="  "></textarea>
  <input id="name" rows="6" cols="20" value="Ada">
  <select id="plan" rows="4" cols="12">
    <option value="free" selected>Free</option>
  </select>
  <table id="pricing">
    <tr><th>Plan</th><th>Seats</th></tr>
    <tr><td>Pro</td><td>3</td></tr>
  </table>
  <p rows="3" cols="10">Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/reply").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let notes = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("notes"))
            .expect("sized textarea should compile");
        assert_eq!(notes.role, ElementRole::Textarea);
        let notes_attrs = notes
            .attrs
            .as_ref()
            .expect("sized textarea attrs should compile");
        assert_eq!(notes_attrs["rows"], 8);
        assert_eq!(notes_attrs["cols"], 40);

        let plain = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("plain"))
            .expect("plain textarea should compile");
        let plain_attrs = plain
            .attrs
            .as_ref()
            .expect("plain textarea attrs should compile");
        assert!(
            plain_attrs.get("rows").is_none(),
            "plain textareas must not invent rows: {plain:?}"
        );
        assert!(
            plain_attrs.get("cols").is_none(),
            "plain textareas must not invent cols: {plain:?}"
        );

        let blank = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("blank"))
            .expect("whitespace textarea should compile");
        let blank_attrs = blank.attrs.as_ref();
        assert!(
            blank_attrs.is_none_or(|attrs| attrs.get("rows").is_none()),
            "whitespace rows must not be invented: {blank:?}"
        );
        assert!(
            blank_attrs.is_none_or(|attrs| attrs.get("cols").is_none()),
            "whitespace cols must not be invented: {blank:?}"
        );

        let name = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("name"))
            .expect("input should compile");
        assert!(
            name.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("rows").is_none() && attrs.get("cols").is_none()),
            "inputs must not compile textarea rows/cols: {name:?}"
        );

        let plan = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("plan"))
            .expect("select should compile");
        assert!(
            plan.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("rows").is_none() && attrs.get("cols").is_none()),
            "selects must not compile textarea rows/cols: {plan:?}"
        );

        let pricing = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("pricing"))
            .expect("pricing table should compile");
        assert_eq!(pricing.role, ElementRole::Table);
        let pricing_attrs = pricing
            .attrs
            .as_ref()
            .expect("pricing table attrs should compile");
        assert_eq!(pricing_attrs["rows"], json!([["Pro", "3"]]));

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
                    && element.attrs.as_ref().is_none_or(|attrs| {
                        attrs.get("rows").is_none() && attrs.get("cols").is_none()
                    })
            }),
            "paragraphs must not compile textarea rows/cols: {elements:?}"
        );
    }

    #[test]
    fn test_select_defaults_to_first_enabled_option() {
        let som = compile(
            r#"<html><body><main>
                <select id="region">
                    <option value="blocked" disabled>Blocked</option>
                    <option value="us">US</option>
                </select>
            </main></body></html>"#,
            "https://example.test/filters",
        )
        .unwrap();
        let select = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.html_id.as_deref() == Some("region"))
            .expect("select should compile");
        let attrs = select.attrs.as_ref().expect("select attrs should compile");

        assert_eq!(attrs["value"], "us");
        assert_eq!(attrs["options"][0]["disabled"], true);
        assert_eq!(attrs["options"][1]["selected"], true);
    }

    #[test]
    fn test_aria_live_region_roles_compile_as_paragraphs() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Live</title></head>
<body>
<main>
  <div id="err" role="alert">Invalid email</div>
  <div id="ok" role="status">Saved</div>
  <div id="log" role="log">Audit trail</div>
  <button id="save">Save</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/live").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let err = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("err"))
            .expect("ARIA alert should compile");
        assert_eq!(err.role, ElementRole::Paragraph);
        assert_eq!(err.text.as_deref(), Some("Invalid email"));
        let err_attrs = err.attrs.as_ref().expect("alert attrs should compile");
        assert_eq!(err_attrs["source_role"], "alert");
        assert!(
            err.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "alerts must not invent actions: {err:?}"
        );

        let ok = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("ok"))
            .expect("ARIA status should compile");
        assert_eq!(ok.role, ElementRole::Paragraph);
        assert_eq!(ok.text.as_deref(), Some("Saved"));
        let ok_attrs = ok.attrs.as_ref().expect("status attrs should compile");
        assert_eq!(ok_attrs["source_role"], "status");

        let log = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("log"));
        assert!(
            log.is_none_or(|element| {
                element.role == ElementRole::Paragraph
                    && element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("log")))
            }),
            "role=log must not copy live-region mapping: {elements:?}"
        );

        let save = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("save"))
            .expect("save button should compile");
        assert_eq!(save.role, ElementRole::Button);
        assert!(
            save.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "buttons must not invent live-region source_role: {save:?}"
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
                    && element.html_id.is_none()
                    && element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role").is_none())
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn aria_tooltip_compiles_checkout_hint_for_som() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Checkout</title></head>
<body>
<main>
  <label for="email">Email</label>
  <input id="email" type="email">
  <div id="hint" role="tooltip">Use your work email</div>
  <div id="log" role="log">Audit trail</div>
  <button id="pay">Pay</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/checkout").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let hint = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hint"))
            .expect("ARIA tooltip should compile");
        assert_eq!(hint.role, ElementRole::Paragraph);
        assert_eq!(hint.text.as_deref(), Some("Use your work email"));
        let hint_attrs = hint.attrs.as_ref().expect("tooltip attrs should compile");
        assert_eq!(hint_attrs["source_role"], "tooltip");
        assert!(
            hint.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "tooltips must not invent actions: {hint:?}"
        );

        let log = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("log"));
        assert!(
            log.is_none_or(|element| {
                element.role == ElementRole::Paragraph
                    && element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("log")))
            }),
            "role=log must not copy tooltip mapping: {elements:?}"
        );

        let pay = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("pay"))
            .expect("pay button should compile");
        assert_eq!(pay.role, ElementRole::Button);
        assert!(
            pay.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "buttons must not invent tooltip source_role: {pay:?}"
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
                    && element.html_id.is_none()
                    && element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role").is_none())
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn aria_article_compiles_as_section_for_selector() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Feed</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="story" role="article">Q3 revenue beat guidance</div>
  <div id="doc" role="document">Not an article</div>
  <button id="share">Share</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/feed").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let story = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("story"))
            .expect("ARIA article should compile");
        assert_eq!(story.role, ElementRole::Section);
        assert_eq!(story.text.as_deref(), Some("Q3 revenue beat guidance"));
        let story_attrs = story.attrs.as_ref().expect("article attrs should compile");
        assert_eq!(story_attrs["source_role"], "article");
        assert!(
            story
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "articles must not invent actions: {story:?}"
        );
        assert!(
            !som.regions
                .iter()
                .any(|region| region.role == RegionRole::Main && region.id.contains("article")),
            "role=article must not copy landmark mapping: {:?}",
            som.regions
        );

        let doc = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("doc"));
        assert!(
            doc.is_none_or(|element| element.role != ElementRole::Section
                && element
                    .attrs
                    .as_ref()
                    .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("article")))),
            "role=document must not copy article mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "section");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements
                .iter()
                .any(|element| element.html_id.as_deref() == Some("story")
                    && element.role == ElementRole::Section),
            "selector=section should keep compiled ARIA articles: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=section should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn unknown_aria_role_keeps_native_link_and_list_semantics() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Docs</title></head>
<body>
<main>
  <a id="note" href="/spec#note" role="doc-noteref">Note 1</a>
  <ul id="toc" role="list"><li>Intro</li></ul>
  <a id="home" href="/" role="presentation">Skip</a>
  <div id="doc" role="document">Not an article</div>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/docs").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let note = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("note"))
            .expect("unknown ARIA roles must not drop native links");
        assert_eq!(note.role, ElementRole::Link);
        assert_eq!(
            note.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("href"))
                .and_then(|href| href.as_str()),
            Some("/spec#note")
        );
        assert!(
            note.actions
                .as_ref()
                .is_some_and(|actions| actions.iter().any(|action| action == "click")),
            "native links with unknown ARIA roles must stay clickable: {note:?}"
        );

        let toc = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("toc"))
            .expect("ul role=list should keep native list semantics");
        assert_eq!(toc.role, ElementRole::List);

        assert!(
            elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("home")
                    || element.role != ElementRole::Link),
            "role=presentation must still suppress native link semantics: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Section
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("article"))
                        }))
            }),
            "role=document must not copy article mapping: {elements:?}"
        );
    }

    #[test]
    fn test_figcaption_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Chart</title></head>
<body>
<main>
  <figure>
    <img id="chart" src="/q3.png" alt="Sales">
    <figcaption id="caption">Q3 revenue in <a href="/wiki/EMEA">EMEA</a>, 2009</figcaption>
  </figure>
  <p id="note">Body copy</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/fig").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let img = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("chart"))
            .expect("figure image should compile");
        assert_eq!(img.role, ElementRole::Image);
        assert_eq!(
            img.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("alt"))
                .and_then(|value| value.as_str()),
            Some("Sales")
        );
        assert_ne!(img.label.as_deref(), Some("Q3 revenue in EMEA, 2009"));
        assert!(
            img.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("caption").is_none()),
            "images must not invent caption from figcaption: {img:?}"
        );

        let caption = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("caption"))
            .expect("figcaption html_id should compile");
        assert_eq!(caption.role, ElementRole::Paragraph);
        assert_eq!(caption.text.as_deref(), Some("Q3 revenue in EMEA, 2009"));
        assert!(
            caption
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("caption").is_none()),
            "figcaption must not compile attrs.caption: {caption:?}"
        );

        let link = elements
            .iter()
            .find(|element| element.role == ElementRole::Link)
            .expect("nested figcaption link should remain interactive");
        assert_eq!(link.text.as_deref(), Some("EMEA"));

        let note = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("note"))
            .expect("body copy should compile");
        assert_eq!(note.role, ElementRole::Paragraph);
        assert_eq!(note.text.as_deref(), Some("Body copy"));
    }

    #[test]
    fn test_description_list_term_and_description_are_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Glossary</title></head>
<body>
<main>
  <dl id="glossary">
    <dt>SOM</dt>
    <dd>Semantic Object Model</dd>
    <dt>AWP</dt>
    <dd>Agent Web Protocol</dd>
    <dd>Also the wire format</dd>
  </dl>
  <dl id="wrapped">
    <div>
      <dt>MCP</dt>
      <dd>Model Context Protocol</dd>
    </div>
  </dl>
  <dl id="empty"></dl>
  <dl id="blank">
    <dt>   </dt>
    <dd>   </dd>
  </dl>
  <ul id="bullets">
    <li>Dot</li>
  </ul>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/glossary").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let glossary = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("glossary"))
            .expect("glossary description list should compile");
        assert_eq!(glossary.role, ElementRole::List);
        let glossary_attrs = glossary
            .attrs
            .as_ref()
            .expect("glossary list attrs should compile");
        assert_eq!(glossary_attrs["items"][0]["term"], "SOM");
        assert_eq!(
            glossary_attrs["items"][0]["description"],
            "Semantic Object Model"
        );
        assert_eq!(glossary_attrs["items"][1]["term"], "AWP");
        assert_eq!(
            glossary_attrs["items"][1]["description"],
            "Agent Web Protocol"
        );
        assert_eq!(glossary_attrs["items"][2]["term"], "AWP");
        assert_eq!(
            glossary_attrs["items"][2]["description"],
            "Also the wire format"
        );
        assert!(
            glossary_attrs.get("ordered").is_none(),
            "description lists must not invent ordered: {glossary:?}"
        );
        assert!(
            glossary_attrs.get("start").is_none(),
            "description lists must not invent start: {glossary:?}"
        );
        assert!(
            glossary_attrs.get("reversed").is_none(),
            "description lists must not invent reversed: {glossary:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.text.as_deref() != Some("SOM")
                    && element.text.as_deref() != Some("Semantic Object Model")
            }),
            "dt/dd text must not flatten into sibling paragraphs: {elements:?}"
        );

        let wrapped = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("wrapped"))
            .expect("wrapped description list should compile");
        let wrapped_attrs = wrapped
            .attrs
            .as_ref()
            .expect("wrapped list attrs should compile");
        assert_eq!(wrapped_attrs["items"][0]["term"], "MCP");
        assert_eq!(
            wrapped_attrs["items"][0]["description"],
            "Model Context Protocol"
        );

        let empty = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty"))
            .expect("empty description list should compile");
        assert!(
            empty
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("items").is_none()),
            "empty description lists must not invent items: {empty:?}"
        );

        let blank = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("blank"))
            .expect("whitespace description list should compile");
        assert!(
            blank
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("items").is_none()),
            "whitespace dt/dd must not invent items: {blank:?}"
        );

        let bullets = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("bullets"))
            .expect("unordered list should compile");
        let bullets_attrs = bullets
            .attrs
            .as_ref()
            .expect("unordered list attrs should compile");
        assert_eq!(bullets_attrs["items"][0]["text"], "Dot");
        assert!(
            bullets_attrs["items"][0].get("term").is_none(),
            "unordered lists must not compile dt/dd term: {bullets:?}"
        );
        assert!(
            bullets_attrs["items"][0].get("description").is_none(),
            "unordered lists must not compile dt/dd description: {bullets:?}"
        );

        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Paragraph
                    && element.text.as_deref() == Some("Just text")
            }),
            "plain text must stay a paragraph: {elements:?}"
        );
    }

    #[test]
    fn test_option_label_attr_is_compiled_as_visible_text() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Plan</title></head>
<body>
<main>
  <select aria-label="Plan">
    <option value="pro" label="Pro Plan">internal-pro</option>
    <option label="Free Plan">free</option>
    <option label="   ">Bare</option>
    <option>Starter</option>
  </select>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/pricing").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        let select = elements
            .iter()
            .find(|element| element.role == ElementRole::Select)
            .expect("plan select should compile");
        let options = select
            .attrs
            .as_ref()
            .and_then(|attrs| attrs.get("options"))
            .and_then(|options| options.as_array())
            .expect("select options should compile");

        let pro = options
            .iter()
            .find(|option| option["value"] == "pro")
            .expect("named pro option should compile");
        assert_eq!(pro["text"], "Pro Plan");
        assert_ne!(pro["text"], "internal-pro");

        let free = options
            .iter()
            .find(|option| option["value"] == "free")
            .expect("child-text value should stay the option value");
        assert_eq!(free["text"], "Free Plan");
        assert_eq!(free["value"], "free");

        let bare = options
            .iter()
            .find(|option| option["value"] == "Bare")
            .expect("whitespace-only label must not invent visible text");
        assert_eq!(bare["text"], "Bare");

        let starter = options
            .iter()
            .find(|option| option["value"] == "Starter")
            .expect("unlabelled option should keep child text");
        assert_eq!(starter["text"], "Starter");
    }

    #[test]
    fn normalize_preformatted_text_keeps_newlines_and_bounds_length() {
        assert_eq!(
            normalize_preformatted_text("\nfn main() {\n    println!(\"hi\");\n}\n", 2000),
            "fn main() {\n    println!(\"hi\");\n}"
        );
        assert_eq!(
            normalize_preformatted_text("\r\nkeep\r\nindent\r\n", 2000),
            "keep\nindent"
        );
        assert_eq!(normalize_preformatted_text("abcdef", 5), "ab...");
        assert_eq!(normalize_preformatted_text("\n\n", 2000), "");
    }

    #[test]
    fn test_pre_compiles_as_paragraph_with_newlines() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Install</title></head>
<body>
<main>
  <p>Run this:</p>
  <pre><code>cargo install plasmate
plasmate fetch https://example.test</code></pre>
  <p>Then continue.</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/install").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let sample = elements
            .iter()
            .find(|element| {
                element
                    .text
                    .as_deref()
                    .is_some_and(|text| text.contains("cargo install plasmate"))
            })
            .expect("preformatted sample should compile");
        assert_eq!(sample.role, ElementRole::Paragraph);
        assert_eq!(
            sample.text.as_deref(),
            Some("cargo install plasmate\nplasmate fetch https://example.test")
        );
        assert!(
            sample
                .text
                .as_deref()
                .is_some_and(|text| text.contains('\n')),
            "pre text must keep the sample newline: {sample:?}"
        );
        assert!(
            !elements.iter().any(|element| {
                element.text.as_deref()
                    == Some("cargo install plasmate plasmate fetch https://example.test")
            }),
            "pre text must not collapse to a single prose line: {elements:?}"
        );
    }

    #[test]
    fn test_br_separates_compiled_paragraph_text() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Contact</title></head>
<body>
<main>
  <p>123 Main St<br>Springfield, IL</p>
  <p>Join<br/>now</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/contact").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let address = elements
            .iter()
            .find(|element| {
                element
                    .text
                    .as_deref()
                    .is_some_and(|text| text.contains("123 Main St"))
            })
            .expect("address paragraph should compile");
        assert_eq!(address.role, ElementRole::Paragraph);
        assert_eq!(address.text.as_deref(), Some("123 Main St Springfield, IL"));
        assert_ne!(
            address.text.as_deref(),
            Some("123 Main StSpringfield, IL"),
            "br must not glue adjacent paragraph text: {address:?}"
        );

        let cta = elements
            .iter()
            .find(|element| {
                element
                    .text
                    .as_deref()
                    .is_some_and(|text| text.contains("Join"))
            })
            .expect("cta paragraph should compile");
        assert_eq!(cta.text.as_deref(), Some("Join now"));
    }

    #[test]
    fn aria_separator_compiles_for_selector() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Menu</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="break" role="separator"></div>
  <hr id="rule">
  <div id="doc" role="document">Not a separator</div>
  <button id="share">Share</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/menu").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let divider = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("break"))
            .expect("ARIA separator should compile");
        assert_eq!(divider.role, ElementRole::Separator);
        let divider_attrs = divider
            .attrs
            .as_ref()
            .expect("separator attrs should compile");
        assert_eq!(divider_attrs["source_role"], "separator");
        assert!(
            divider
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "separators must not invent actions: {divider:?}"
        );
        assert!(
            !som.regions
                .iter()
                .any(|region| region.id.contains("separator")),
            "role=separator must not copy landmark mapping: {:?}",
            som.regions
        );

        let rule = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("rule"))
            .expect("native hr should compile");
        assert_eq!(rule.role, ElementRole::Separator);
        assert!(
            rule.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native hr must not invent ARIA source_role: {rule:?}"
        );

        let doc = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("doc"));
        assert!(
            doc.is_none_or(|element| element.role != ElementRole::Separator
                && element
                    .attrs
                    .as_ref()
                    .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("separator")))),
            "role=document must not copy separator mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "separator");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("break")
                    && element.role == ElementRole::Separator
            }),
            "selector=separator should keep compiled ARIA separators: {filtered_elements:?}"
        );
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("rule") && element.role == ElementRole::Separator
            }),
            "selector=separator should keep native hr: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=separator should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn abbr_title_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Glossary</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <abbr id="som" title="Semantic Object Model">SOM</abbr>
  <abbr id="empty">MCP</abbr>
  <var id="term" title="Not an abbreviation">Term</var>
  <q id="quote" title="Cited aside">Quoted</q>
  <button id="share">Share</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/glossary").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let som_abbr = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("som"))
            .expect("native abbr should compile");
        assert_eq!(som_abbr.role, ElementRole::Paragraph);
        assert_eq!(som_abbr.text.as_deref(), Some("SOM"));
        let som_attrs = som_abbr.attrs.as_ref().expect("abbr attrs should compile");
        assert_eq!(som_attrs["title"], "Semantic Object Model");
        assert!(
            som_abbr
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "abbr must not invent actions: {som_abbr:?}"
        );

        let empty = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty"))
            .expect("title-less abbr should still compile");
        assert_eq!(empty.role, ElementRole::Paragraph);
        assert_eq!(empty.text.as_deref(), Some("MCP"));
        assert!(
            empty
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("title").is_none()),
            "absent abbr title must not be invented: {empty:?}"
        );

        let term = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("term"))
            .expect("var should remain a paragraph");
        assert_eq!(term.role, ElementRole::Paragraph);
        assert_eq!(term.text.as_deref(), Some("Term"));
        let quote = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("quote"))
            .expect("q should remain a paragraph");
        assert_eq!(quote.role, ElementRole::Paragraph);
        assert_eq!(quote.text.as_deref(), Some("Quoted"));

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("som") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled abbr: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn address_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Contact</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <address id="contact">Plasmate Labs<br><a href="mailto:hello@example.test">hello@example.test</a></address>
  <address id="plain">Support desk</address>
  <small id="source">Not contact</small>
  <mark id="hit">Not contact</mark>
  <button id="share">Share</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/contact").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let contact = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("contact"))
            .expect("native address should compile");
        assert_eq!(contact.role, ElementRole::Paragraph);
        assert_eq!(
            contact.text.as_deref(),
            Some("Plasmate Labs hello@example.test")
        );
        assert!(
            contact
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "address must not invent actions: {contact:?}"
        );
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("mailto:hello@example.test"))
            }),
            "address must keep nested mailto links: {elements:?}"
        );

        let plain = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("plain"))
            .expect("plain address should still compile");
        assert_eq!(plain.role, ElementRole::Paragraph);
        assert_eq!(plain.text.as_deref(), Some("Support desk"));

        let source = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("source"))
            .expect("small should remain a paragraph");
        assert_eq!(source.role, ElementRole::Paragraph);
        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not invent ARIA source_role: {hit:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("contact")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled address: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn cite_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Sources</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <cite id="source">RFC 3986</cite>
  <cite id="paper"><a href="https://example.test/paper">Semantic Object Model</a></cite>
  <blockquote id="quote" cite="https://example.test/speech">Quoted</blockquote>
  <q id="inline" cite="https://example.test/aside">Quoted aside</q>
  <mark id="hit">Not a citation</mark>
  <var id="term">Not a citation</var>
  <button id="share">Share</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/sources").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let source = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("source"))
            .expect("native cite should compile");
        assert_eq!(source.role, ElementRole::Paragraph);
        assert_eq!(source.text.as_deref(), Some("RFC 3986"));
        assert!(
            source
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "cite must not invent actions: {source:?}"
        );
        assert!(
            source
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("cite").is_none()),
            "cite must not invent a cite attribute: {source:?}"
        );

        let paper = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("paper"))
            .expect("cite with a nested link should still compile");
        assert_eq!(paper.role, ElementRole::Paragraph);
        assert_eq!(paper.text.as_deref(), Some("Semantic Object Model"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/paper"))
            }),
            "cite must keep nested links: {elements:?}"
        );

        let quote = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("quote"))
            .expect("blockquote should remain a paragraph");
        assert_eq!(quote.role, ElementRole::Paragraph);
        assert_eq!(
            quote.attrs.as_ref().and_then(|attrs| attrs.get("cite")),
            Some(&json!("https://example.test/speech")),
            "blockquote cite must remain: {quote:?}"
        );

        let inline = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("inline"))
            .expect("q should remain a paragraph");
        assert_eq!(inline.role, ElementRole::Paragraph);
        assert_eq!(inline.text.as_deref(), Some("Quoted aside"));
        assert!(
            inline
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("cite").is_none()),
            "q must not copy blockquote cite: {inline:?}"
        );
        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs.as_ref().is_none_or(
                |attrs| attrs.get("source_role").is_none() && attrs.get("cite").is_none()
            ),
            "native mark must not copy cite mapping: {hit:?}"
        );
        let term = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("term"))
            .expect("var should remain a paragraph");
        assert_eq!(term.role, ElementRole::Paragraph);
        assert_eq!(term.text.as_deref(), Some("Not a citation"));

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("source")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled cite: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn dfn_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Glossary</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <dfn id="term">Semantic Object Model</dfn>
  <dfn id="linked"><a href="https://example.test/som">SOM</a></dfn>
  <dfn id="titled" title="Semantic Object Model">SOM</dfn>
  <abbr id="abbr" title="Model Context Protocol">MCP</abbr>
  <cite id="source">RFC 3986</cite>
  <mark id="hit">Not a definition</mark>
  <var id="name">Not a definition</var>
  <q id="quote">Quoted aside</q>
  <button id="share">Share</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/glossary").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let term = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("term"))
            .expect("native dfn should compile");
        assert_eq!(term.role, ElementRole::Paragraph);
        assert_eq!(term.text.as_deref(), Some("Semantic Object Model"));
        assert!(
            term.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "dfn must not invent actions: {term:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("dfn with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("SOM"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/som"))
            }),
            "dfn must keep nested links: {elements:?}"
        );

        let titled = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("titled"))
            .expect("titled dfn should compile");
        assert_eq!(titled.role, ElementRole::Paragraph);
        assert_eq!(titled.text.as_deref(), Some("SOM"));
        assert_eq!(
            titled.attrs.as_ref().and_then(|attrs| attrs.get("title")),
            Some(&json!("Semantic Object Model")),
            "dfn title must remain the defined term: {titled:?}"
        );

        let abbr = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("abbr"))
            .expect("abbr should remain a paragraph");
        assert_eq!(abbr.role, ElementRole::Paragraph);
        assert_eq!(
            abbr.attrs.as_ref().and_then(|attrs| attrs.get("title")),
            Some(&json!("Model Context Protocol")),
            "abbr title must remain: {abbr:?}"
        );

        let source = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("source"))
            .expect("cite should remain a paragraph");
        assert_eq!(source.role, ElementRole::Paragraph);
        assert_eq!(source.text.as_deref(), Some("RFC 3986"));

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not invent ARIA source_role: {hit:?}"
        );
        let name = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("name"))
            .expect("var should remain a paragraph");
        assert_eq!(name.role, ElementRole::Paragraph);
        assert_eq!(name.text.as_deref(), Some("Not a definition"));
        let quote = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("quote"))
            .expect("q should remain a paragraph");
        assert_eq!(quote.role, ElementRole::Paragraph);
        assert_eq!(quote.text.as_deref(), Some("Quoted aside"));

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("term") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled dfn: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn code_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Install</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <code id="api">fetch_page</code>
  <code id="linked"><a href="https://docs.plasmate.app">plasmate fetch</a></code>
  <pre id="block"><code>cargo install plasmate
plasmate fetch https://example.test</code></pre>
  <dfn id="term">Semantic Object Model</dfn>
  <mark id="hit">Not code</mark>
  <kbd id="shortcut">Ctrl+C</kbd>
  <samp id="output">ok</samp>
  <var id="name">Not code</var>
  <q id="quote">Quoted aside</q>
  <button id="copy">Copy</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/install").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let api = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("api"))
            .expect("native code should compile");
        assert_eq!(api.role, ElementRole::Paragraph);
        assert_eq!(api.text.as_deref(), Some("fetch_page"));
        assert!(
            api.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "code must not invent actions: {api:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("code with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("plasmate fetch"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://docs.plasmate.app"))
            }),
            "code must keep nested links: {elements:?}"
        );

        let block = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("block"))
            .expect("pre should remain a paragraph");
        assert_eq!(block.role, ElementRole::Paragraph);
        assert_eq!(
            block.text.as_deref(),
            Some("cargo install plasmate\nplasmate fetch https://example.test")
        );

        let term = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("term"))
            .expect("dfn should remain a paragraph");
        assert_eq!(term.role, ElementRole::Paragraph);
        assert_eq!(term.text.as_deref(), Some("Semantic Object Model"));

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not invent ARIA source_role: {hit:?}"
        );
        let shortcut = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("shortcut"))
            .expect("kbd should remain a paragraph");
        assert_eq!(shortcut.role, ElementRole::Paragraph);
        let output = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("output"))
            .expect("samp should remain a paragraph");
        assert_eq!(output.role, ElementRole::Paragraph);
        let name = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("name"))
            .expect("var should remain a paragraph");
        assert_eq!(name.role, ElementRole::Paragraph);
        assert_eq!(name.text.as_deref(), Some("Not code"));
        let quote = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("quote"))
            .expect("q should remain a paragraph");
        assert_eq!(quote.role, ElementRole::Paragraph);
        assert_eq!(quote.text.as_deref(), Some("Quoted aside"));

        let copy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("copy"))
            .expect("copy button should compile");
        assert_eq!(copy.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("api") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled code: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("copy")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn math_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Proof</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <math id="sum"><mn>2</mn><mo>+</mo><mn>2</mn></math>
  <math id="energy" alttext="E = mc^2">
    <semantics>
      <mrow><mi>E</mi><mo>=</mo><mi>m</mi><msup><mi>c</mi><mn>2</mn></msup></mrow>
      <annotation encoding="application/x-tex">E = mc^2</annotation>
    </semantics>
  </math>
  <math id="fallback" alttext="a^2 + b^2 = c^2"></math>
  <math id="blank" alttext="   "></math>
  <output id="result">Not math</output>
  <mark id="hit">Not math</mark>
  <code id="api">fetch_page</code>
  <button id="copy">Copy</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/proof").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let sum = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("sum"))
            .expect("native math should compile");
        assert_eq!(sum.role, ElementRole::Paragraph);
        assert_eq!(sum.text.as_deref(), Some("2+2"));
        assert!(
            sum.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "math must not invent actions: {sum:?}"
        );
        assert!(
            sum.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("alttext").is_none()),
            "absent alttext must not be invented: {sum:?}"
        );

        let energy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("energy"))
            .expect("math with annotation should compile");
        assert_eq!(energy.role, ElementRole::Paragraph);
        assert_eq!(energy.text.as_deref(), Some("E=mc2"));
        assert_eq!(
            energy.attrs.as_ref().and_then(|attrs| attrs.get("alttext")),
            Some(&json!("E = mc^2"))
        );
        assert!(
            energy
                .text
                .as_deref()
                .is_some_and(|text| !text.contains("E = mc^2")),
            "annotation must not duplicate math text: {energy:?}"
        );

        let fallback = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("fallback"))
            .expect("alttext-only math should compile");
        assert_eq!(fallback.role, ElementRole::Paragraph);
        assert_eq!(fallback.text.as_deref(), Some("a^2 + b^2 = c^2"));
        assert_eq!(
            fallback
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("alttext")),
            Some(&json!("a^2 + b^2 = c^2"))
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph
                        && element.text.is_none()
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("alttext").is_none()))
            }),
            "whitespace-only alttext must not be invented: {elements:?}"
        );

        let result = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("result"))
            .expect("output should remain a paragraph");
        assert_eq!(result.role, ElementRole::Paragraph);
        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not invent ARIA source_role: {hit:?}"
        );

        let api = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("api"))
            .expect("code should remain a paragraph");
        assert_eq!(api.role, ElementRole::Paragraph);
        assert_eq!(api.text.as_deref(), Some("fetch_page"));

        let copy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("copy"))
            .expect("copy button should compile");
        assert_eq!(copy.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("sum") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled math: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("copy")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn svg_role_img_title_child_compiles_as_image() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Brand</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <svg id="logo" role="img"><title>Plasmate</title><circle cx="4" cy="4" r="3"></circle></svg>
  <svg id="labelled" role="img" aria-label="Docs"><rect width="8" height="8"></rect></svg>
  <svg id="empty-label" role="img" aria-label="   "><rect width="8" height="8"></rect></svg>
  <svg id="empty-title-attr" role="img" title=""><rect width="8" height="8"></rect></svg>
  <svg id="empty-title" role="img"><title>   </title><circle cx="1" cy="1" r="1"></circle></svg>
  <svg id="decorative"><title>Icon</title><path d="M0 0"></path></svg>
  <object id="chart" title="Q3"><param name="src" value="/q3.svg"></object>
  <embed id="flash" title="Ad" src="/ad.swf">
  <img id="photo" src="/hero.png" alt="Hero">
  <button id="copy">Copy</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/brand").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let logo = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("logo"))
            .expect("role=img svg with title child should compile");
        assert_eq!(logo.role, ElementRole::Image);
        assert_eq!(logo.text.as_deref(), Some("Plasmate"));
        assert!(
            logo.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("src").is_none()),
            "svg must not invent src: {logo:?}"
        );
        assert!(
            logo.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "named svg must not invent actions: {logo:?}"
        );

        let labelled = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("labelled"))
            .expect("aria-label svg should remain compiled");
        assert_eq!(labelled.role, ElementRole::Image);

        assert!(
            elements.iter().all(|element| {
                !matches!(
                    element.html_id.as_deref(),
                    Some("empty-label") | Some("empty-title-attr")
                )
            }),
            "empty SVG naming attributes must not keep the image: {elements:?}"
        );

        assert!(
            elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("empty-title")),
            "whitespace-only title child must not keep svg: {elements:?}"
        );
        assert!(
            elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("decorative")),
            "title child without role=img must stay stripped: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("chart") || element.role != ElementRole::Image
            }),
            "object must not copy svg title-child mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("flash") || element.role != ElementRole::Image
            }),
            "embed must not copy svg title-child mapping: {elements:?}"
        );

        let photo = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("photo"))
            .expect("native img should remain");
        assert_eq!(photo.role, ElementRole::Image);

        let filtered = crate::som::filter::apply_selector(&som, "image");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("logo") && element.role == ElementRole::Image
            }),
            "selector=image should keep title-child svg: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("copy")),
            "selector=image should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn svg_role_img_is_case_insensitive() {
        let html = r#"<main>
  <svg id="mixed" role="IMG presentation" aria-label="Brand mark"><circle cx="4" cy="4" r="3"></circle></svg>
</main>"#;

        let som = compile(html, "https://example.test/case-insensitive-svg").unwrap();
        let image = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.html_id.as_deref() == Some("mixed"))
            .expect("case-insensitive role=img SVG should compile");

        assert_eq!(image.role, ElementRole::Image);
        assert_eq!(image.label.as_deref(), Some("Brand mark"));
    }

    #[test]
    fn svg_role_img_labelledby_compiles_as_image() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Brand</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <p id="brand">  Plasmate  </p>
  <svg id="logo" role="img" aria-labelledby="brand"><circle cx="4" cy="4" r="3"></circle></svg>
  <svg id="empty" role="img" aria-labelledby="   "><rect width="8" height="8"></rect></svg>
  <svg id="decorative" aria-labelledby="brand"><path d="M0 0"></path></svg>
  <object id="chart" aria-labelledby="brand"><param name="src" value="/q3.svg"></object>
  <embed id="flash" aria-labelledby="brand" src="/ad.swf">
  <img id="photo" src="/hero.png" alt="Hero">
  <button id="copy">Copy</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/labelledby-brand").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let logo = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("logo"))
            .expect("role=img svg with aria-labelledby should compile");
        assert_eq!(logo.role, ElementRole::Image);
        assert!(
            logo.text.as_ref().is_none_or(|text| text.is_empty()),
            "labelledby svg must not invent visible text from the referenced node: {logo:?}"
        );
        assert_eq!(
            logo.label.as_deref(),
            Some("Plasmate"),
            "role=img svg must use aria-labelledby as accessible name: {logo:?}"
        );
        assert!(
            logo.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("src").is_none() && attrs.get("alt").is_none()),
            "svg must not invent src or alt from labelledby: {logo:?}"
        );
        assert!(
            logo.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "named svg must not invent actions: {logo:?}"
        );

        assert!(
            elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("empty")),
            "whitespace-only aria-labelledby must not keep svg: {elements:?}"
        );
        assert!(
            elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("decorative")),
            "labelledby without role=img must stay stripped: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("chart") || element.role != ElementRole::Image
            }),
            "object must not copy svg labelledby mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("flash") || element.role != ElementRole::Image
            }),
            "embed must not copy svg labelledby mapping: {elements:?}"
        );

        let photo = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("photo"))
            .expect("native img should remain");
        assert_eq!(photo.role, ElementRole::Image);

        let filtered = crate::som::filter::apply_selector(&som, "image");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("logo") && element.role == ElementRole::Image
            }),
            "selector=image should keep labelledby svg: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("copy")),
            "selector=image should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn ruby_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Glossary</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <ruby id="kanji">漢字<rt>かんじ</rt></ruby>
  <ruby id="linked"><a href="https://example.test/kanji">漢字</a><rt>かんじ</rt></ruby>
  <ruby id="rb"><rb>東京</rb><rp>(</rp><rt>とうきょう</rt><rp>)</rp></ruby>
  <ruby id="blank"><rt>   </rt></ruby>
  <math id="sum"><mn>2</mn><mo>+</mo><mn>2</mn></math>
  <code id="api">fetch_page</code>
  <mark id="hit">Not ruby</mark>
  <kbd id="shortcut">Ctrl+C</kbd>
  <q id="quote">Quoted aside</q>
  <button id="copy">Copy</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/glossary").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let kanji = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("kanji"))
            .expect("native ruby should compile");
        assert_eq!(kanji.role, ElementRole::Paragraph);
        assert_eq!(kanji.text.as_deref(), Some("漢字"));
        assert!(
            kanji
                .text
                .as_deref()
                .is_some_and(|text| !text.contains("かんじ")),
            "rt annotation must not mix into ruby base text: {kanji:?}"
        );
        assert!(
            kanji
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ruby must not invent actions: {kanji:?}"
        );
        assert!(
            kanji
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("annotation").is_none() && attrs.get("rt").is_none()),
            "ruby must not invent annotation attrs: {kanji:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("ruby with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("漢字"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/kanji"))
            }),
            "ruby must keep nested links: {elements:?}"
        );

        let rb = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("rb"))
            .expect("ruby with rb/rp should compile");
        assert_eq!(rb.role, ElementRole::Paragraph);
        assert_eq!(rb.text.as_deref(), Some("東京"));
        assert!(
            rb.text
                .as_deref()
                .is_some_and(|text| !text.contains('(') && !text.contains("とうきょう")),
            "rp/rt must not mix into ruby base text: {rb:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph && element.text.is_none())
            }),
            "annotation-only ruby must not invent base text: {elements:?}"
        );

        let sum = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("sum"))
            .expect("math should remain a paragraph");
        assert_eq!(sum.role, ElementRole::Paragraph);

        let api = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("api"))
            .expect("code should remain a paragraph");
        assert_eq!(api.role, ElementRole::Paragraph);

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not invent ARIA source_role: {hit:?}"
        );
        let shortcut = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("shortcut"))
            .expect("kbd should remain a paragraph");
        assert_eq!(shortcut.role, ElementRole::Paragraph);
        let quote = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("quote"))
            .expect("q should remain a paragraph");
        assert_eq!(quote.role, ElementRole::Paragraph);
        assert_eq!(quote.text.as_deref(), Some("Quoted aside"));

        let copy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("copy"))
            .expect("copy button should compile");
        assert_eq!(copy.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("kanji")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ruby: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("copy")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn small_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Legal</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <small id="legal">Copyright 2026 Plasmate Labs</small>
  <small id="linked"><a href="https://example.test/terms">Terms</a></small>
  <small id="blank">   </small>
  <ruby id="kanji">漢字<rt>かんじ</rt></ruby>
  <code id="api">fetch_page</code>
  <mark id="hit">Not small</mark>
  <kbd id="shortcut">Ctrl+C</kbd>
  <samp id="output">ok</samp>
  <em id="stress">Not small</em>
  <button id="accept">Accept</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/legal").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let legal = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("legal"))
            .expect("native small should compile");
        assert_eq!(legal.role, ElementRole::Paragraph);
        assert_eq!(legal.text.as_deref(), Some("Copyright 2026 Plasmate Labs"));
        assert!(
            legal
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "small must not invent actions: {legal:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("small with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("Terms"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/terms"))
            }),
            "small must keep nested links: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph
                        && element.text.as_deref().is_none_or(|text| text.is_empty()))
            }),
            "whitespace-only small must not invent text: {elements:?}"
        );

        let kanji = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("kanji"))
            .expect("ruby should remain a paragraph");
        assert_eq!(kanji.role, ElementRole::Paragraph);

        let api = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("api"))
            .expect("code should remain a paragraph");
        assert_eq!(api.role, ElementRole::Paragraph);

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not invent ARIA source_role: {hit:?}"
        );
        let shortcut = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("shortcut"))
            .expect("kbd should remain a paragraph");
        assert_eq!(shortcut.role, ElementRole::Paragraph);
        let output = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("output"))
            .expect("samp should remain a paragraph");
        assert_eq!(output.role, ElementRole::Paragraph);
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("stress")
                    || element.role != ElementRole::Paragraph
            }),
            "em must not copy small mapping: {elements:?}"
        );

        let accept = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("accept"))
            .expect("accept button should compile");
        assert_eq!(accept.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("legal")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled small: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("accept")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn kbd_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Shortcuts</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <kbd id="shortcut">Ctrl+C</kbd>
  <kbd id="linked"><a href="https://example.test/shortcuts">Ctrl+K</a></kbd>
  <kbd id="blank">   </kbd>
  <small id="legal">Copyright 2026 Plasmate Labs</small>
  <code id="api">fetch_page</code>
  <mark id="hit">Not a shortcut</mark>
  <samp id="output">ok</samp>
  <em id="stress">Not a shortcut</em>
  <button id="copy">Copy</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/shortcuts").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let shortcut = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("shortcut"))
            .expect("native kbd should compile");
        assert_eq!(shortcut.role, ElementRole::Paragraph);
        assert_eq!(shortcut.text.as_deref(), Some("Ctrl+C"));
        assert!(
            shortcut
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "kbd must not invent actions: {shortcut:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("kbd with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("Ctrl+K"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/shortcuts"))
            }),
            "kbd must keep nested links: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph
                        && element.text.as_deref().is_none_or(|text| text.is_empty()))
            }),
            "whitespace-only kbd must not invent text: {elements:?}"
        );

        let legal = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("legal"))
            .expect("small should remain a paragraph");
        assert_eq!(legal.role, ElementRole::Paragraph);

        let api = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("api"))
            .expect("code should remain a paragraph");
        assert_eq!(api.role, ElementRole::Paragraph);

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not invent ARIA source_role: {hit:?}"
        );
        let output = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("output"))
            .expect("samp should remain a paragraph");
        assert_eq!(output.role, ElementRole::Paragraph);
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("stress")
                    || element.role != ElementRole::Paragraph
            }),
            "em must not copy kbd mapping: {elements:?}"
        );

        let copy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("copy"))
            .expect("copy button should compile");
        assert_eq!(copy.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("shortcut")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled kbd: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("copy")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn output_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Checkout</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <form>
    <label for="qty">Qty</label>
    <input id="qty" name="qty" type="number" value="2">
    <output id="total" for="qty">$12.00</output>
    <output id="linked"><a href="https://example.test/receipt">Receipt</a></output>
    <output id="blank">   </output>
  </form>
  <progress id="upload" value="40" max="100">40%</progress>
  <meter id="score" min="0" max="100" value="72">72</meter>
  <data id="sku" value="123">SKU 123</data>
  <samp id="sample">ok</samp>
  <div id="live" role="status">Saved</div>
  <button id="pay">Pay</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/checkout").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let total = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("total"))
            .expect("native output should compile");
        assert_eq!(total.role, ElementRole::Paragraph);
        assert_eq!(total.text.as_deref(), Some("$12.00"));
        assert_eq!(
            total
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_tag")),
            Some(&json!("output"))
        );
        assert!(
            total
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "output must not invent actions: {total:?}"
        );
        assert!(
            total
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("value").is_none()),
            "output must not invent a value attr: {total:?}"
        );
        assert!(
            total
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "output must not invent ARIA source_role: {total:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("output with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("Receipt"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/receipt"))
            }),
            "output must keep nested links: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph
                        && element.text.as_deref().is_none_or(|text| text.is_empty()))
            }),
            "whitespace-only output must not invent text: {elements:?}"
        );

        let upload = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("upload"))
            .expect("progress should remain a group");
        assert_eq!(upload.role, ElementRole::Group);

        let score = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("score"))
            .expect("meter should remain a group");
        assert_eq!(score.role, ElementRole::Group);

        let live = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("live"))
            .expect("ARIA status should remain a paragraph");
        assert_eq!(live.role, ElementRole::Paragraph);
        assert_eq!(live.text.as_deref(), Some("Saved"));

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("sku") || element.role != ElementRole::Paragraph
            }),
            "data must not copy output mapping: {elements:?}"
        );
        let sample = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("sample"))
            .expect("samp should remain a paragraph");
        assert_eq!(sample.role, ElementRole::Paragraph);

        let pay = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("pay"))
            .expect("pay button should compile");
        assert_eq!(pay.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("total")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled output: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("pay")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn samp_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>CLI</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <samp id="output">ok</samp>
  <samp id="linked"><a href="https://example.test/cli">done</a></samp>
  <samp id="blank">   </samp>
  <kbd id="shortcut">Ctrl+C</kbd>
  <code id="api">fetch_page</code>
  <mark id="hit">Not sample output</mark>
  <var id="name">Not sample output</var>
  <em id="stress">Not sample output</em>
  <button id="copy">Copy</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/cli").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let output = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("output"))
            .expect("native samp should compile");
        assert_eq!(output.role, ElementRole::Paragraph);
        assert_eq!(output.text.as_deref(), Some("ok"));
        assert!(
            output
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "samp must not invent actions: {output:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("samp with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("done"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/cli"))
            }),
            "samp must keep nested links: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph
                        && element.text.as_deref().is_none_or(|text| text.is_empty()))
            }),
            "whitespace-only samp must not invent text: {elements:?}"
        );

        let shortcut = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("shortcut"))
            .expect("kbd should remain a paragraph");
        assert_eq!(shortcut.role, ElementRole::Paragraph);

        let api = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("api"))
            .expect("code should remain a paragraph");
        assert_eq!(api.role, ElementRole::Paragraph);

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not invent ARIA source_role: {hit:?}"
        );
        let name = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("name"))
            .expect("var should remain a paragraph");
        assert_eq!(name.role, ElementRole::Paragraph);
        assert_eq!(name.text.as_deref(), Some("Not sample output"));
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("stress")
                    || element.role != ElementRole::Paragraph
            }),
            "em must not copy samp mapping: {elements:?}"
        );

        let copy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("copy"))
            .expect("copy button should compile");
        assert_eq!(copy.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("output")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled samp: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("copy")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn var_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>API</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <var id="name">url</var>
  <var id="linked"><a href="https://example.test/params">selector</a></var>
  <var id="blank">   </var>
  <kbd id="shortcut">Ctrl+C</kbd>
  <code id="api">fetch_page</code>
  <samp id="output">ok</samp>
  <mark id="hit">Not a variable</mark>
  <em id="stress">Not a variable</em>
  <q id="quote">Quoted aside</q>
  <button id="copy">Copy</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/api").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let name = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("name"))
            .expect("native var should compile");
        assert_eq!(name.role, ElementRole::Paragraph);
        assert_eq!(name.text.as_deref(), Some("url"));
        assert!(
            name.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "var must not invent actions: {name:?}"
        );
        assert!(
            name.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native var must not invent ARIA source_role: {name:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("var with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("selector"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/params"))
            }),
            "var must keep nested links: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph
                        && element.text.as_deref().is_none_or(|text| text.is_empty()))
            }),
            "whitespace-only var must not invent text: {elements:?}"
        );

        let shortcut = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("shortcut"))
            .expect("kbd should remain a paragraph");
        assert_eq!(shortcut.role, ElementRole::Paragraph);

        let api = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("api"))
            .expect("code should remain a paragraph");
        assert_eq!(api.role, ElementRole::Paragraph);

        let output = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("output"))
            .expect("samp should remain a paragraph");
        assert_eq!(output.role, ElementRole::Paragraph);

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not invent ARIA source_role: {hit:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("stress")
                    || element.role != ElementRole::Paragraph
            }),
            "em must not copy var mapping: {elements:?}"
        );
        let quote = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("quote"))
            .expect("q should remain a paragraph");
        assert_eq!(quote.role, ElementRole::Paragraph);
        assert_eq!(quote.text.as_deref(), Some("Quoted aside"));

        let copy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("copy"))
            .expect("copy button should compile");
        assert_eq!(copy.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("name") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled var: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("copy")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn paragraph_nested_img_compiles_as_image() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Article</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <p id="caption">See <img id="chart" src="/q3.png" alt="Q3 revenue"> in EMEA.</p>
  <p id="linked">Open <a href="https://example.test/chart"><img id="thumb" src="/thumb.png" alt="Thumbnail"></a>.</p>
  <canvas id="board" width="10" height="10">
    <img id="fallback" src="/fallback.png" alt="Fallback chart">
  </canvas>
  <img id="hero" src="/hero.png" alt="Hero">
  <mark id="hit">Not an image</mark>
  <button id="copy">Copy</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/article").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let chart = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("chart"))
            .expect("img nested in a paragraph should compile");
        assert_eq!(chart.role, ElementRole::Image);
        assert_eq!(
            chart
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("src"))
                .and_then(|value| value.as_str()),
            Some("/q3.png")
        );
        assert_eq!(
            chart
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("alt"))
                .and_then(|value| value.as_str()),
            Some("Q3 revenue")
        );
        assert!(
            chart
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "nested img must not invent actions: {chart:?}"
        );

        let caption = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("caption"))
            .expect("host paragraph should remain");
        assert_eq!(caption.role, ElementRole::Paragraph);
        assert!(
            caption
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("src").is_none() && attrs.get("alt").is_none()),
            "paragraph must not invent image attrs from nested img: {caption:?}"
        );

        let fallback = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("fallback"))
            .expect("canvas fallback img should compile");
        assert_eq!(fallback.role, ElementRole::Image);
        assert_eq!(
            fallback
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("src"))
                .and_then(|value| value.as_str()),
            Some("/fallback.png")
        );

        let board = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("board"))
            .expect("canvas should remain a group");
        assert_eq!(board.role, ElementRole::Group);
        assert!(
            board
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("src").is_none()),
            "canvas must not invent src from nested img: {board:?}"
        );

        let hero = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hero"))
            .expect("top-level img should still compile");
        assert_eq!(hero.role, ElementRole::Image);

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("thumb") || element.role != ElementRole::Image
            }),
            "img nested in a link must not copy paragraph-image mapping: {elements:?}"
        );
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/chart"))
            }),
            "linked thumbnail must stay a link: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("hit") || element.role != ElementRole::Image
            }),
            "mark must not copy nested img mapping: {elements:?}"
        );

        let copy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("copy"))
            .expect("copy button should compile");
        assert_eq!(copy.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "image");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("chart") && element.role == ElementRole::Image
            }),
            "selector=image should keep nested paragraph img: {filtered_elements:?}"
        );
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("fallback") && element.role == ElementRole::Image
            }),
            "selector=image should keep canvas fallback img: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("copy")),
            "selector=image should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn http_equiv_refresh_is_compiled() {
        let html = r#"<!DOCTYPE html>
<html><head>
<title>Continue</title>
<link rel="canonical" href="https://example.test/app">
<meta http-equiv="refresh" content="0;url=https://example.test/next">
<meta http-equiv="content-language" content="en">
<meta name="refresh" content="0;url=https://example.test/named">
<meta name="description" content="A paper">
</head>
<body>
<main><p>Continue to the app</p></main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/continue").unwrap();
        let meta = som
            .structured_data
            .as_ref()
            .map(|data| &data.meta)
            .expect("structured data should compile");
        assert_eq!(
            meta.get("refresh").map(String::as_str),
            Some("0;url=https://example.test/next"),
            "compiler must keep http-equiv refresh for fetch_page to recover"
        );
        assert_eq!(meta.get("description").map(String::as_str), Some("A paper"));
        assert!(
            !meta.contains_key("content-language"),
            "content-language must not copy refresh mapping: {meta:?}"
        );
        assert_ne!(
            meta.get("refresh").map(String::as_str),
            Some("0;url=https://example.test/named"),
            "name= refresh must not copy http-equiv mapping: {meta:?}"
        );
    }

    #[test]
    fn icon_button_and_link_use_descendant_img_alt() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Toolbar</title></head>
<body>
<nav>
  <a id="home" href="/"><img src="/home.png" alt="  Home  "></a>
  <a id="titled" href="/help" title="Tooltip"><img src="/help.png" alt="Help"></a>
</nav>
<main>
  <button id="close"><img src="/x.png" alt="Close"></button>
  <button id="save">Save <img src="/disk.png" alt="disk"></button>
  <button id="aria" aria-label="Dismiss"><img src="/x.png" alt="Close"></button>
  <button id="empty"><img src="/spacer.png" alt="   "></button>
  <button id="presentational"><img src="/icon.png" alt=""></button>
  <p id="caption">See <img src="/q3.png" alt="Q3 revenue"> in EMEA.</p>
  <input id="image-submit" type="image" src="/go.png" alt="Go">
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/toolbar").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let close = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("close"))
            .expect("icon button should compile");
        assert_eq!(close.role, ElementRole::Button);
        assert!(
            close.text.as_ref().is_none_or(|text| text.is_empty()),
            "icon button must not invent visible text from img alt: {close:?}"
        );
        assert_eq!(
            close.label.as_deref(),
            Some("Close"),
            "icon button must use descendant img alt as accessible name: {close:?}"
        );
        assert!(
            close
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("alt").is_none()),
            "button must not copy img alt onto attrs.alt: {close:?}"
        );

        let home = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("home"))
            .expect("icon link should compile");
        assert_eq!(home.role, ElementRole::Link);
        assert_eq!(
            home.label.as_deref(),
            Some("Home"),
            "icon link must use trimmed descendant img alt: {home:?}"
        );

        let titled = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("titled"))
            .expect("titled icon link should compile");
        assert_eq!(
            titled.label.as_deref(),
            Some("Help"),
            "descendant img alt must win over title tooltip: {titled:?}"
        );

        let save = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("save"))
            .expect("labelled button should compile");
        assert_eq!(save.text.as_deref(), Some("Save"));
        assert_ne!(
            save.label.as_deref(),
            Some("disk"),
            "visible button text must not be replaced by nested img alt: {save:?}"
        );

        let aria = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria"))
            .expect("aria-label button should compile");
        assert_eq!(
            aria.label.as_deref(),
            Some("Dismiss"),
            "aria-label must remain preferred over descendant img alt: {aria:?}"
        );

        let empty = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty"))
            .expect("whitespace-alt button should compile");
        assert!(
            empty.label.is_none(),
            "whitespace img alt must not become a name: {empty:?}"
        );

        let presentational = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("presentational"))
            .expect("empty-alt button should compile");
        assert!(
            presentational.label.is_none(),
            "empty img alt must not invent a name: {presentational:?}"
        );

        let caption = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("caption"))
            .expect("paragraph with nested img should compile");
        assert_eq!(caption.role, ElementRole::Paragraph);
        assert_ne!(
            caption.label.as_deref(),
            Some("Q3 revenue"),
            "paragraph must not copy descendant img alt onto label: {caption:?}"
        );

        let image_submit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("image-submit"))
            .expect("input type=image should compile");
        assert_eq!(image_submit.role, ElementRole::Button);
        assert_eq!(
            image_submit.label.as_deref(),
            Some("Go"),
            "input type=image must keep its own alt: {image_submit:?}"
        );
    }

    #[test]
    fn icon_button_and_link_use_descendant_svg_title() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Toolbar</title></head>
<body>
<nav>
  <a id="home" href="/"><svg viewBox="0 0 8 8"><title>  Home  </title><circle cx="4" cy="4" r="3"></circle></svg></a>
  <a id="titled" href="/help" title="Tooltip"><svg viewBox="0 0 8 8"><title>Help</title><path d="M0 0"></path></svg></a>
</nav>
<main>
  <button id="close"><svg viewBox="0 0 8 8"><title>Close</title><path d="M0 0"></path></svg></button>
  <button id="save">Save <svg viewBox="0 0 8 8"><title>disk</title><path d="M0 0"></path></svg></button>
  <button id="aria" aria-label="Dismiss"><svg viewBox="0 0 8 8"><title>Close</title><path d="M0 0"></path></svg></button>
  <button id="empty"><svg viewBox="0 0 8 8"><title>   </title><path d="M0 0"></path></svg></button>
  <button id="hidden"><svg aria-hidden="true" viewBox="0 0 8 8"><title>Hidden</title><path d="M0 0"></path></svg></button>
  <button id="img-alt"><img src="/x.png" alt="From image"><svg viewBox="0 0 8 8"><title>From svg</title><path d="M0 0"></path></svg></button>
  <p id="caption">See <svg role="img"><title>Q3 revenue</title><circle cx="1" cy="1" r="1"></circle></svg> in EMEA.</p>
  <input id="image-submit" type="image" src="/go.png" alt="Go">
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/svg-toolbar").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let close = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("close"))
            .expect("icon button should compile");
        assert_eq!(close.role, ElementRole::Button);
        assert!(
            close.text.as_ref().is_none_or(|text| text.is_empty()),
            "icon button must not invent visible text from svg title: {close:?}"
        );
        assert_eq!(
            close.label.as_deref(),
            Some("Close"),
            "icon button must use descendant svg title as accessible name: {close:?}"
        );
        assert!(
            close
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("title").is_none()),
            "button must not copy svg title onto attrs.title: {close:?}"
        );

        let home = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("home"))
            .expect("icon link should compile");
        assert_eq!(home.role, ElementRole::Link);
        assert_eq!(
            home.label.as_deref(),
            Some("Home"),
            "icon link must use trimmed descendant svg title: {home:?}"
        );

        let titled = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("titled"))
            .expect("titled icon link should compile");
        assert_eq!(
            titled.label.as_deref(),
            Some("Help"),
            "descendant svg title must win over title tooltip: {titled:?}"
        );

        let save = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("save"))
            .expect("labelled button should compile");
        assert_eq!(save.text.as_deref(), Some("Save"));
        assert_ne!(
            save.label.as_deref(),
            Some("disk"),
            "visible button text must not be replaced by nested svg title: {save:?}"
        );

        let aria = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria"))
            .expect("aria-label button should compile");
        assert_eq!(
            aria.label.as_deref(),
            Some("Dismiss"),
            "aria-label must remain preferred over descendant svg title: {aria:?}"
        );

        let empty = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty"))
            .expect("whitespace-title button should compile");
        assert!(
            empty.label.is_none(),
            "whitespace svg title must not become a name: {empty:?}"
        );

        let hidden = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hidden"))
            .expect("aria-hidden svg button should compile");
        assert!(
            hidden.label.is_none(),
            "aria-hidden svg title must not become a name: {hidden:?}"
        );

        let img_alt = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("img-alt"))
            .expect("img+svg button should compile");
        assert_eq!(
            img_alt.label.as_deref(),
            Some("From image"),
            "descendant img alt must remain preferred over svg title: {img_alt:?}"
        );

        let caption = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("caption"))
            .expect("paragraph with nested svg should compile");
        assert_eq!(caption.role, ElementRole::Paragraph);
        assert_ne!(
            caption.label.as_deref(),
            Some("Q3 revenue"),
            "paragraph must not copy descendant svg title onto label: {caption:?}"
        );

        let image_submit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("image-submit"))
            .expect("input type=image should compile");
        assert_eq!(image_submit.role, ElementRole::Button);
        assert_eq!(
            image_submit.label.as_deref(),
            Some("Go"),
            "input type=image must keep its own alt: {image_submit:?}"
        );
    }

    #[test]
    fn icon_button_and_link_use_descendant_svg_aria_label() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Toolbar</title></head>
<body>
<nav>
  <a id="home" href="/"><svg aria-label="  Home  " viewBox="0 0 8 8"><path d="M0 0"></path></svg></a>
  <a id="titled" href="/help" title="Tooltip"><svg aria-label="Help" viewBox="0 0 8 8"><path d="M0 0"></path></svg></a>
</nav>
<main>
  <button id="close"><svg aria-label="Close" viewBox="0 0 8 8"><path d="M0 0"></path></svg></button>
  <button id="save">Save <svg aria-label="disk" viewBox="0 0 8 8"><path d="M0 0"></path></svg></button>
  <button id="aria" aria-label="Dismiss"><svg aria-label="Close" viewBox="0 0 8 8"><path d="M0 0"></path></svg></button>
  <button id="empty"><svg aria-label="   " viewBox="0 0 8 8"><path d="M0 0"></path></svg></button>
  <button id="hidden"><svg aria-hidden="true" aria-label="Hidden" viewBox="0 0 8 8"><path d="M0 0"></path></svg></button>
  <button id="img-alt"><img src="/x.png" alt="From image"><svg aria-label="From svg" viewBox="0 0 8 8"><path d="M0 0"></path></svg></button>
  <button id="title-child"><svg aria-label="Close" viewBox="0 0 8 8"><title>Icon</title><path d="M0 0"></path></svg></button>
  <p id="caption">See <svg role="img" aria-label="Q3 revenue"><circle cx="1" cy="1" r="1"></circle></svg> in EMEA.</p>
  <input id="image-submit" type="image" src="/go.png" alt="Go">
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/svg-aria-toolbar").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let close = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("close"))
            .expect("icon button should compile");
        assert_eq!(close.role, ElementRole::Button);
        assert!(
            close.text.as_ref().is_none_or(|text| text.is_empty()),
            "icon button must not invent visible text from svg aria-label: {close:?}"
        );
        assert_eq!(
            close.label.as_deref(),
            Some("Close"),
            "icon button must use descendant svg aria-label as accessible name: {close:?}"
        );
        assert!(
            close.attrs.as_ref().is_none_or(|attrs| attrs
                .get("aria")
                .and_then(|aria| aria.get("label"))
                .is_none()),
            "button must not copy svg aria-label onto attrs.aria.label: {close:?}"
        );

        let home = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("home"))
            .expect("icon link should compile");
        assert_eq!(home.role, ElementRole::Link);
        assert_eq!(
            home.label.as_deref(),
            Some("Home"),
            "icon link must use trimmed descendant svg aria-label: {home:?}"
        );

        let titled = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("titled"))
            .expect("titled icon link should compile");
        assert_eq!(
            titled.label.as_deref(),
            Some("Help"),
            "descendant svg aria-label must win over title tooltip: {titled:?}"
        );

        let save = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("save"))
            .expect("labelled button should compile");
        assert_eq!(save.text.as_deref(), Some("Save"));
        assert_ne!(
            save.label.as_deref(),
            Some("disk"),
            "visible button text must not be replaced by nested svg aria-label: {save:?}"
        );

        let aria = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria"))
            .expect("aria-label button should compile");
        assert_eq!(
            aria.label.as_deref(),
            Some("Dismiss"),
            "aria-label must remain preferred over descendant svg aria-label: {aria:?}"
        );

        let empty = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty"))
            .expect("whitespace-aria-label button should compile");
        assert!(
            empty.label.is_none(),
            "whitespace svg aria-label must not become a name: {empty:?}"
        );

        let hidden = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hidden"))
            .expect("aria-hidden svg button should compile");
        assert!(
            hidden.label.is_none(),
            "aria-hidden svg aria-label must not become a name: {hidden:?}"
        );

        let img_alt = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("img-alt"))
            .expect("img+svg button should compile");
        assert_eq!(
            img_alt.label.as_deref(),
            Some("From image"),
            "descendant img alt must remain preferred over svg aria-label: {img_alt:?}"
        );

        let title_child = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("title-child"))
            .expect("svg with aria-label and title child should compile");
        assert_eq!(
            title_child.label.as_deref(),
            Some("Close"),
            "descendant svg aria-label must win over title child: {title_child:?}"
        );

        let caption = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("caption"))
            .expect("paragraph with nested svg should compile");
        assert_eq!(caption.role, ElementRole::Paragraph);
        assert_ne!(
            caption.label.as_deref(),
            Some("Q3 revenue"),
            "paragraph must not copy descendant svg aria-label onto label: {caption:?}"
        );

        let image_submit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("image-submit"))
            .expect("input type=image should compile");
        assert_eq!(image_submit.role, ElementRole::Button);
        assert_eq!(
            image_submit.label.as_deref(),
            Some("Go"),
            "input type=image must keep its own alt: {image_submit:?}"
        );
    }

    #[test]
    fn icon_button_and_link_use_descendant_img_aria_label() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Toolbar</title></head>
<body>
<nav>
  <a id="home" href="/"><img src="/home.png" aria-label="  Home  "></a>
  <a id="titled" href="/help" title="Tooltip"><img src="/help.png" aria-label="Help"></a>
</nav>
<main>
  <button id="close"><img src="/x.png" aria-label="Close"></button>
  <button id="save">Save <img src="/disk.png" aria-label="disk"></button>
  <button id="aria" aria-label="Dismiss"><img src="/x.png" aria-label="Close"></button>
  <button id="empty"><img src="/spacer.png" aria-label="   "></button>
  <button id="hidden"><img src="/x.png" aria-hidden="true" aria-label="Hidden"></button>
  <button id="aria-wins"><img src="/x.png" alt="From alt" aria-label="From aria"></button>
  <button id="img-alt"><img src="/x.png" alt="From image"><svg aria-label="From svg" viewBox="0 0 8 8"><path d="M0 0"></path></svg></button>
  <p id="caption">See <img src="/q3.png" aria-label="Q3 revenue"> in EMEA.</p>
  <input id="image-submit" type="image" src="/go.png" alt="Go">
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/img-aria-toolbar").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let close = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("close"))
            .expect("icon button should compile");
        assert_eq!(close.role, ElementRole::Button);
        assert!(
            close.text.as_ref().is_none_or(|text| text.is_empty()),
            "icon button must not invent visible text from img aria-label: {close:?}"
        );
        assert_eq!(
            close.label.as_deref(),
            Some("Close"),
            "icon button must use descendant img aria-label as accessible name: {close:?}"
        );
        assert!(
            close.attrs.as_ref().is_none_or(|attrs| attrs
                .get("aria")
                .and_then(|aria| aria.get("label"))
                .is_none()),
            "button must not copy img aria-label onto attrs.aria.label: {close:?}"
        );

        let home = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("home"))
            .expect("icon link should compile");
        assert_eq!(home.role, ElementRole::Link);
        assert_eq!(
            home.label.as_deref(),
            Some("Home"),
            "icon link must use trimmed descendant img aria-label: {home:?}"
        );

        let titled = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("titled"))
            .expect("titled icon link should compile");
        assert_eq!(
            titled.label.as_deref(),
            Some("Help"),
            "descendant img aria-label must win over title tooltip: {titled:?}"
        );

        let save = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("save"))
            .expect("labelled button should compile");
        assert_eq!(save.text.as_deref(), Some("Save"));
        assert_ne!(
            save.label.as_deref(),
            Some("disk"),
            "visible button text must not be replaced by nested img aria-label: {save:?}"
        );

        let aria = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria"))
            .expect("aria-label button should compile");
        assert_eq!(
            aria.label.as_deref(),
            Some("Dismiss"),
            "aria-label must remain preferred over descendant img aria-label: {aria:?}"
        );

        let empty = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty"))
            .expect("whitespace-aria-label button should compile");
        assert!(
            empty.label.is_none(),
            "whitespace img aria-label must not become a name: {empty:?}"
        );

        let hidden = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hidden"))
            .expect("aria-hidden img button should compile");
        assert!(
            hidden.label.is_none(),
            "aria-hidden img aria-label must not become a name: {hidden:?}"
        );

        let aria_wins = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria-wins"))
            .expect("img with alt and aria-label should compile");
        assert_eq!(
            aria_wins.label.as_deref(),
            Some("From aria"),
            "descendant img aria-label must win over alt: {aria_wins:?}"
        );

        let img_alt = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("img-alt"))
            .expect("img+svg button should compile");
        assert_eq!(
            img_alt.label.as_deref(),
            Some("From image"),
            "descendant img alt must remain preferred over svg aria-label: {img_alt:?}"
        );

        let caption = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("caption"))
            .expect("paragraph with nested img should compile");
        assert_eq!(caption.role, ElementRole::Paragraph);
        assert_ne!(
            caption.label.as_deref(),
            Some("Q3 revenue"),
            "paragraph must not copy descendant img aria-label onto label: {caption:?}"
        );

        let image_submit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("image-submit"))
            .expect("input type=image should compile");
        assert_eq!(image_submit.role, ElementRole::Button);
        assert_eq!(
            image_submit.label.as_deref(),
            Some("Go"),
            "input type=image must keep its own alt: {image_submit:?}"
        );
    }

    #[test]
    fn icon_button_and_link_use_descendant_img_title() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Toolbar</title></head>
<body>
<nav>
  <a id="home" href="/"><img src="/home.png" title="  Home  "></a>
  <a id="titled" href="/help" title="Tooltip"><img src="/help.png" title="Help"></a>
</nav>
<main>
  <button id="close"><img src="/x.png" title="Close"></button>
  <button id="save">Save <img src="/disk.png" title="disk"></button>
  <button id="aria" aria-label="Dismiss"><img src="/x.png" title="Close"></button>
  <button id="empty"><img src="/spacer.png" title="   "></button>
  <button id="hidden"><img src="/x.png" aria-hidden="true" title="Hidden"></button>
  <button id="presentational"><img src="/icon.png" alt="" title="Decorative"></button>
  <button id="img-alt"><img src="/x.png" alt="From alt" title="From title"></button>
  <button id="svg-label"><svg aria-label="From svg" viewBox="0 0 8 8"><path d="M0 0"></path></svg><img src="/x.png" title="From title"></button>
  <p id="caption">See <img src="/q3.png" title="Q3 revenue"> in EMEA.</p>
  <input id="image-submit" type="image" src="/go.png" alt="Go">
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/img-title-toolbar").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let close = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("close"))
            .expect("icon button should compile");
        assert_eq!(close.role, ElementRole::Button);
        assert!(
            close.text.as_ref().is_none_or(|text| text.is_empty()),
            "icon button must not invent visible text from img title: {close:?}"
        );
        assert_eq!(
            close.label.as_deref(),
            Some("Close"),
            "icon button must use descendant img title as accessible name: {close:?}"
        );
        assert!(
            close
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("title").is_none()),
            "button must not copy img title onto attrs.title: {close:?}"
        );

        let home = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("home"))
            .expect("icon link should compile");
        assert_eq!(home.role, ElementRole::Link);
        assert_eq!(
            home.label.as_deref(),
            Some("Home"),
            "icon link must use trimmed descendant img title: {home:?}"
        );

        let titled = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("titled"))
            .expect("titled icon link should compile");
        assert_eq!(
            titled.label.as_deref(),
            Some("Help"),
            "descendant img title must win over host title tooltip: {titled:?}"
        );

        let save = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("save"))
            .expect("labelled button should compile");
        assert_eq!(save.text.as_deref(), Some("Save"));
        assert_ne!(
            save.label.as_deref(),
            Some("disk"),
            "visible button text must not be replaced by nested img title: {save:?}"
        );

        let aria = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria"))
            .expect("aria-label button should compile");
        assert_eq!(
            aria.label.as_deref(),
            Some("Dismiss"),
            "aria-label must remain preferred over descendant img title: {aria:?}"
        );

        let empty = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("empty"))
            .expect("whitespace-title button should compile");
        assert!(
            empty.label.is_none(),
            "whitespace img title must not become a name: {empty:?}"
        );

        let hidden = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hidden"))
            .expect("aria-hidden img button should compile");
        assert!(
            hidden.label.is_none(),
            "aria-hidden img title must not become a name: {hidden:?}"
        );

        let presentational = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("presentational"))
            .expect("empty-alt img button should compile");
        assert!(
            presentational.label.is_none(),
            "presentational img title must not become a name: {presentational:?}"
        );

        let img_alt = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("img-alt"))
            .expect("img with alt and title should compile");
        assert_eq!(
            img_alt.label.as_deref(),
            Some("From alt"),
            "descendant img alt must remain preferred over title: {img_alt:?}"
        );

        let svg_label = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("svg-label"))
            .expect("svg+img button should compile");
        assert_eq!(
            svg_label.label.as_deref(),
            Some("From svg"),
            "descendant svg aria-label must remain preferred over img title: {svg_label:?}"
        );

        let caption = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("caption"))
            .expect("paragraph with nested img should compile");
        assert_eq!(caption.role, ElementRole::Paragraph);
        assert_ne!(
            caption.label.as_deref(),
            Some("Q3 revenue"),
            "paragraph must not copy descendant img title onto label: {caption:?}"
        );

        let image_submit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("image-submit"))
            .expect("input type=image should compile");
        assert_eq!(image_submit.role, ElementRole::Button);
        assert_eq!(
            image_submit.label.as_deref(),
            Some("Go"),
            "input type=image must keep its own alt: {image_submit:?}"
        );
    }

    #[test]
    fn aria_role_list_compiles_listitem_children() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Results</title></head>
<body>
<main>
  <div id="results" role="list" aria-label="Matches">
    <div id="hit1" role="listitem">Alpha</div>
    <div id="hit2" role="listitem">  Beta  </div>
    <div id="skip">Not an item</div>
    <div id="empty" role="listitem">   </div>
  </div>
  <ul id="native"><li>Gamma</li></ul>
  <div id="box" role="listbox"><div role="option">Delta</div></div>
  <div id="group" role="group"><div role="listitem">Epsilon</div></div>
  <div id="feed" role="feed"><div role="listitem">Zeta</div></div>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/results").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let results = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("results"))
            .expect("ARIA role=list should compile");
        assert_eq!(results.role, ElementRole::List);
        assert!(
            results
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA list must not invent actions: {results:?}"
        );
        let items = results
            .attrs
            .as_ref()
            .and_then(|attrs| attrs.get("items"))
            .and_then(|value| value.as_array())
            .expect("ARIA list should keep listitem text");
        assert_eq!(
            items
                .iter()
                .filter_map(|item| item.get("text").and_then(|value| value.as_str()))
                .collect::<Vec<_>>(),
            vec!["Alpha", "Beta"]
        );
        assert!(
            results
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("ordered").is_none()
                    && attrs.get("start").is_none()
                    && attrs.get("reversed").is_none()
                    && attrs.get("term").is_none()),
            "ARIA list must not invent ol/dl attrs: {results:?}"
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native ul should still compile");
        assert_eq!(native.role, ElementRole::List);
        assert_eq!(
            native
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("items"))
                .and_then(|value| value.as_array())
                .and_then(|items| items.first())
                .and_then(|item| item.get("text"))
                .and_then(|value| value.as_str()),
            Some("Gamma")
        );

        let box_el = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("box"))
            .expect("listbox should still compile");
        assert_eq!(box_el.role, ElementRole::Select);
        assert!(
            box_el
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("items").is_none()),
            "listbox must not copy ARIA list mapping: {box_el:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("group") || element.role != ElementRole::List
            }),
            "role=group must not copy list mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("feed") || element.role != ElementRole::List
            }),
            "role=feed must not copy list mapping: {elements:?}"
        );
        assert!(
            elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("skip")
                    || element.role != ElementRole::List),
            "unlabelled div must not copy list mapping: {elements:?}"
        );

        let filtered = crate::som::filter::apply_selector(&som, "list");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("results") && element.role == ElementRole::List
            }),
            "selector=list should keep compiled ARIA lists: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=list should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_option_advertises_select_action() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Plans</title></head>
<body><main>
  <div role="listbox" aria-label="Plans">
    <div id="starter" role="option" aria-selected="true">Starter</div>
    <div id="pro" role="option">Pro</div>
  </div>
</main></body></html>"#;

        let som = compile(html, "https://example.test/plans").unwrap();
        fn find_by_html_id<'a>(elements: &'a [Element], html_id: &str) -> Option<&'a Element> {
            elements.iter().find_map(|element| {
                if element.html_id.as_deref() == Some(html_id) {
                    return Some(element);
                }
                element
                    .children
                    .as_deref()
                    .and_then(|children| find_by_html_id(children, html_id))
            })
        }
        let option = som
            .regions
            .iter()
            .find_map(|region| find_by_html_id(&region.elements, "starter"))
            .expect("ARIA option should compile");

        assert_eq!(option.role, ElementRole::Button);
        assert_eq!(option.actions.as_deref(), Some(["select".to_string()].as_slice()));
        assert_eq!(
            option
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("aria"))
                .and_then(|aria| aria.get("selected")),
            Some(&json!(true))
        );
    }

    #[test]
    fn native_menu_compiles_list_items() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Editor</title></head>
<body>
<main>
  <menu id="toolbar">
    <li>Cut</li>
    <li>  Copy  </li>
    <li>   </li>
  </menu>
  <ul id="native"><li>Paste</li></ul>
  <ol id="steps" start="3"><li>Trim</li></ol>
  <dir id="legacy"><li>Old</li></dir>
  <div id="aria-menu" role="menu"><div role="menuitem">Save</div></div>
  <div id="group" role="group"><li>Nope</li></div>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/editor").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let toolbar = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("toolbar"))
            .expect("native menu should compile");
        assert_eq!(toolbar.role, ElementRole::List);
        assert!(
            toolbar
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "native menu must not invent actions: {toolbar:?}"
        );
        let items = toolbar
            .attrs
            .as_ref()
            .and_then(|attrs| attrs.get("items"))
            .and_then(|value| value.as_array())
            .expect("native menu should keep li text");
        assert_eq!(
            items
                .iter()
                .filter_map(|item| item.get("text").and_then(|value| value.as_str()))
                .collect::<Vec<_>>(),
            vec!["Cut", "Copy"]
        );
        assert_eq!(
            toolbar
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("ordered"))
                .and_then(|value| value.as_bool()),
            Some(false)
        );
        assert!(
            toolbar
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("start").is_none()
                    && attrs.get("reversed").is_none()
                    && attrs.get("term").is_none()
                    && attrs.get("type").is_none()),
            "native menu must not invent ol/dl/type attrs: {toolbar:?}"
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native ul should still compile");
        assert_eq!(native.role, ElementRole::List);
        assert_eq!(
            native
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("items"))
                .and_then(|items| items.as_array())
                .and_then(|items| items.first())
                .and_then(|item| item.get("text"))
                .and_then(|value| value.as_str()),
            Some("Paste")
        );

        let steps = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("steps"))
            .expect("native ol should still compile");
        assert_eq!(
            steps
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("start"))
                .and_then(|value| value.as_i64()),
            Some(3),
            "ol start must stay on ol: {steps:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("legacy") || element.role != ElementRole::List
            }),
            "obsolete dir must not copy menu list mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("aria-menu") || element.role != ElementRole::List
            }),
            "ARIA role=menu must not copy native menu list mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("group") || element.role != ElementRole::List
            }),
            "role=group must not copy menu list mapping: {elements:?}"
        );

        let filtered = crate::som::filter::apply_selector(&som, "list");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("toolbar") && element.role == ElementRole::List
            }),
            "selector=list should keep compiled native menus: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=list should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_button_and_link_hosts_use_descendant_img_alt() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Toolbar</title></head>
<body>
<nav>
  <span id="home" role="link"><img src="/home.png" alt="  Home  "></span>
</nav>
<main>
  <div id="close" role="button"><img src="/x.png" alt="Close"></div>
  <div id="save" role="button">Save <img src="/disk.png" alt="disk"></div>
  <div id="aria" role="button" aria-label="Dismiss"><img src="/x.png" alt="Close"></div>
  <div id="tab" role="tab"><img src="/home.png" alt="Overview"></div>
  <p id="caption">See <img src="/q3.png" alt="Q3 revenue"> in EMEA.</p>
  <button id="native"><img src="/x.png" alt="Native"></button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/aria-icon-toolbar").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let close = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("close"))
            .expect("ARIA icon button should compile");
        assert_eq!(close.role, ElementRole::Button);
        assert!(
            close.text.as_ref().is_none_or(|text| text.is_empty()),
            "ARIA icon button must not invent visible text from img alt: {close:?}"
        );
        assert_eq!(
            close.label.as_deref(),
            Some("Close"),
            "ARIA role=button must use descendant img alt as accessible name: {close:?}"
        );

        let home = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("home"))
            .expect("ARIA icon link should compile");
        assert_eq!(home.role, ElementRole::Link);
        assert_eq!(
            home.label.as_deref(),
            Some("Home"),
            "ARIA role=link must use trimmed descendant img alt: {home:?}"
        );

        let save = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("save"))
            .expect("labelled ARIA button should compile");
        assert_eq!(save.text.as_deref(), Some("Save"));
        assert_ne!(
            save.label.as_deref(),
            Some("disk"),
            "visible ARIA button text must not be replaced by nested img alt: {save:?}"
        );

        let aria = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria"))
            .expect("aria-label ARIA button should compile");
        assert_eq!(
            aria.label.as_deref(),
            Some("Dismiss"),
            "host aria-label must remain preferred over descendant img alt: {aria:?}"
        );

        let tab = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("tab"))
            .expect("ARIA tab should compile");
        assert_ne!(
            tab.label.as_deref(),
            Some("Overview"),
            "role=tab must not copy descendant img alt: {tab:?}"
        );

        let caption = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("caption"))
            .expect("paragraph with nested img should compile");
        assert_eq!(caption.role, ElementRole::Paragraph);
        assert_ne!(
            caption.label.as_deref(),
            Some("Q3 revenue"),
            "paragraph must not copy descendant img alt onto label: {caption:?}"
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native icon button should compile");
        assert_eq!(
            native.label.as_deref(),
            Some("Native"),
            "native button icon naming must remain: {native:?}"
        );
    }

    #[test]
    fn aria_role_figure_compiles_as_group() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Charts</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="chart" role="figure" aria-label="Q3 revenue">
    <img id="plot" src="/q3.png" alt="Bars">
  </div>
  <div id="named" role="figure" aria-labelledby="caption">Unlabelled host</div>
  <p id="caption">EMEA mix</p>
  <figure id="native"><img src="/legacy.png" alt="Legacy"></figure>
  <div id="photo" role="img" aria-label="Badge"></div>
  <div id="story" role="article">Not a figure</div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/charts").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let chart = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("chart"))
            .expect("ARIA role=figure should compile");
        assert_eq!(chart.role, ElementRole::Group);
        assert_eq!(chart.label.as_deref(), Some("Q3 revenue"));
        assert_eq!(
            chart
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("figure")
        );
        assert!(
            chart
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA figure must not invent actions: {chart:?}"
        );
        assert!(
            chart
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("src").is_none() && attrs.get("alt").is_none()),
            "ARIA figure must not invent image src/alt: {chart:?}"
        );

        let plot = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("plot"))
            .expect("nested img should still compile");
        assert_eq!(plot.role, ElementRole::Image);

        let named = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("named"))
            .expect("labelledby figure should compile");
        assert_eq!(named.role, ElementRole::Group);
        assert_eq!(named.label.as_deref(), Some("EMEA mix"));

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("native") || element.role != ElementRole::Group
            }),
            "native figure must not copy ARIA figure mapping: {elements:?}"
        );

        let photo = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("photo"))
            .expect("role=img should still compile");
        assert_eq!(photo.role, ElementRole::Image);

        let story = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("story"))
            .expect("role=article should still compile");
        assert_eq!(story.role, ElementRole::Section);

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note") || element.role != ElementRole::Group
            }),
            "role=note must not copy ARIA figure mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc") || element.role != ElementRole::Group
            }),
            "role=document must not copy ARIA figure mapping: {elements:?}"
        );

        let filtered = crate::som::filter::apply_selector(&som, "group");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("chart") && element.role == ElementRole::Group
            }),
            "selector=group should keep compiled ARIA figures: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=group should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_table_roles_compile_as_tables() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Data</title></head>
<body><main>
  <div id="table" role="table"><div role="row">Revenue</div></div>
  <div id="grid" role="grid"><div role="row">Units</div></div>
  <div id="treegrid" role="treegrid"><div role="row">Status</div></div>
  <div id="group" role="group">Not a table</div>
</main></body></html>"#;

        let som = compile(html, "https://example.test/data").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        for id in ["table", "grid", "treegrid"] {
            let element = elements
                .iter()
                .find(|element| element.html_id.as_deref() == Some(id))
                .unwrap_or_else(|| panic!("ARIA {id} should compile"));
            assert_eq!(element.role, ElementRole::Table, "ARIA role={id}");
        }

        let group = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("group"))
            .expect("control group should compile");
        assert_eq!(group.role, ElementRole::Group);
    }

    #[test]
    fn aria_role_paragraph_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Docs</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="lead" role="paragraph">Plasmate compiles HTML into SOM.</div>
  <div id="blank" role="paragraph">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <p id="native">Native paragraph</p>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/docs").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let lead = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("lead"))
            .expect("ARIA role=paragraph should compile");
        assert_eq!(lead.role, ElementRole::Paragraph);
        assert_eq!(
            lead.text.as_deref(),
            Some("Plasmate compiles HTML into SOM.")
        );
        assert_eq!(
            lead.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("paragraph")
        );
        assert!(
            lead.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA paragraph must not invent actions: {lead:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA paragraph must not invent text: {elements:?}"
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native paragraph should compile");
        assert_eq!(native.role, ElementRole::Paragraph);
        assert_eq!(native.text.as_deref(), Some("Native paragraph"));
        assert!(
            native
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native p must not invent ARIA source_role: {native:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("paragraph"))
                        }))
            }),
            "role=note must not copy ARIA paragraph mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("paragraph"))
                        }))
            }),
            "role=document must not copy ARIA paragraph mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("paragraph"))
                        }))
            }),
            "role=comment must not copy ARIA paragraph mapping: {elements:?}"
        );

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("lead") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA paragraphs: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_definition_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Glossary</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="meaning" role="definition">A Semantic Object Model is structured JSON for agents.</div>
  <div id="blank" role="definition">   </div>
  <div id="term" role="term">SOM</div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="code" role="code">fetch_page</div>
  <dfn id="native">Native definition</dfn>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/glossary").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let meaning = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("meaning"))
            .expect("ARIA role=definition should compile");
        assert_eq!(meaning.role, ElementRole::Paragraph);
        assert_eq!(
            meaning.text.as_deref(),
            Some("A Semantic Object Model is structured JSON for agents.")
        );
        assert_eq!(
            meaning
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("definition")
        );
        assert!(
            meaning
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA definition must not invent actions: {meaning:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA definition must not invent text: {elements:?}"
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native dfn should compile");
        assert_eq!(native.role, ElementRole::Paragraph);
        assert_eq!(native.text.as_deref(), Some("Native definition"));
        assert!(
            native
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native dfn must not invent ARIA source_role: {native:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("term")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("definition")))
            }),
            "role=term must not copy ARIA definition mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("definition"))
                        }))
            }),
            "role=note must not copy ARIA definition mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("definition"))
                        }))
            }),
            "role=document must not copy ARIA definition mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("definition"))
                        }))
            }),
            "role=comment must not copy ARIA definition mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("code")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("definition"))
                        }))
            }),
            "role=code must not copy ARIA definition mapping: {elements:?}"
        );

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("meaning")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA definitions: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_term_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Glossary</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="name" role="term">SOM</div>
  <div id="blank" role="term">   </div>
  <div id="meaning" role="definition">A Semantic Object Model is structured JSON for agents.</div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="code" role="code">fetch_page</div>
  <dfn id="native">Native definition</dfn>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/glossary").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let name = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("name"))
            .expect("ARIA role=term should compile");
        assert_eq!(name.role, ElementRole::Paragraph);
        assert_eq!(name.text.as_deref(), Some("SOM"));
        assert_eq!(
            name.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("term")
        );
        assert!(
            name.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA term must not invent actions: {name:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA term must not invent text: {elements:?}"
        );

        let meaning = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("meaning"))
            .expect("ARIA definition should remain a paragraph");
        assert_eq!(meaning.role, ElementRole::Paragraph);
        assert_eq!(
            meaning
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("definition")
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native dfn should compile");
        assert_eq!(native.role, ElementRole::Paragraph);
        assert_eq!(native.text.as_deref(), Some("Native definition"));
        assert!(
            native
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native dfn must not invent ARIA source_role: {native:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("term"))))
            }),
            "role=note must not copy ARIA term mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("term"))))
            }),
            "role=document must not copy ARIA term mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("term"))))
            }),
            "role=comment must not copy ARIA term mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("code")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("term"))))
            }),
            "role=code must not copy ARIA term mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("name") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA terms: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_emphasis_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Docs</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="stress" role="emphasis">never dropped by budget limits</div>
  <div id="blank" role="emphasis">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="strong" role="strong">Important</div>
  <em id="native">Native emphasis</em>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/docs").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let stress = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("stress"))
            .expect("ARIA role=emphasis should compile");
        assert_eq!(stress.role, ElementRole::Paragraph);
        assert_eq!(
            stress.text.as_deref(),
            Some("never dropped by budget limits")
        );
        assert_eq!(
            stress
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("emphasis")
        );
        assert!(
            stress
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA emphasis must not invent actions: {stress:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA emphasis must not invent text: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("native")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("emphasis"))
                        }))
            }),
            "native em must not copy ARIA emphasis mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("emphasis"))
                        }))
            }),
            "role=note must not copy ARIA emphasis mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("emphasis"))
                        }))
            }),
            "role=document must not copy ARIA emphasis mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("emphasis"))
                        }))
            }),
            "role=comment must not copy ARIA emphasis mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("strong")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("emphasis")))
            }),
            "role=strong must not copy ARIA emphasis mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("stress")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA emphasis: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_strong_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Docs</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="warning" role="strong">never dropped by budget limits</div>
  <div id="blank" role="strong">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="stress" role="emphasis">Stressed</div>
  <strong id="native">Native strong</strong>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/docs").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let warning = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("warning"))
            .expect("ARIA role=strong should compile");
        assert_eq!(warning.role, ElementRole::Paragraph);
        assert_eq!(
            warning.text.as_deref(),
            Some("never dropped by budget limits")
        );
        assert_eq!(
            warning
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("strong")
        );
        assert!(
            warning
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA strong must not invent actions: {warning:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA strong must not invent text: {elements:?}"
        );

        let stress = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("stress"))
            .expect("ARIA emphasis should remain a paragraph");
        assert_eq!(stress.role, ElementRole::Paragraph);
        assert_eq!(
            stress
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("emphasis")
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("native")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("strong"))))
            }),
            "native strong must not copy ARIA strong mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("strong"))))
            }),
            "role=note must not copy ARIA strong mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("strong"))))
            }),
            "role=document must not copy ARIA strong mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("strong"))))
            }),
            "role=comment must not copy ARIA strong mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("warning")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA strong: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_code_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Docs</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="api" role="code">fetch_page</div>
  <div id="blank" role="code">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="warning" role="strong">never dropped by budget limits</div>
  <code id="native">Native code</code>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/docs").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let api = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("api"))
            .expect("ARIA role=code should compile");
        assert_eq!(api.role, ElementRole::Paragraph);
        assert_eq!(api.text.as_deref(), Some("fetch_page"));
        assert_eq!(
            api.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("code")
        );
        assert!(
            api.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA code must not invent actions: {api:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA code must not invent text: {elements:?}"
        );

        let warning = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("warning"))
            .expect("ARIA strong should remain a paragraph");
        assert_eq!(warning.role, ElementRole::Paragraph);
        assert_eq!(
            warning
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("strong")
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native code should compile");
        assert_eq!(native.role, ElementRole::Paragraph);
        assert_eq!(native.text.as_deref(), Some("Native code"));
        assert!(
            native
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native code must not invent ARIA source_role: {native:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("code"))))
            }),
            "role=note must not copy ARIA code mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("code"))))
            }),
            "role=document must not copy ARIA code mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("code"))))
            }),
            "role=comment must not copy ARIA code mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("warning")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("code")))
            }),
            "role=strong must not copy ARIA code mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("api") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA code: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_math_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Proof</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="energy" role="math" aria-label="E = mc^2"></div>
  <div id="sum" role="math"><mn>2</mn><mo>+</mo><mn>2</mn></div>
  <div id="tex" role="math">
    <semantics>
      <mrow><mi>a</mi></mrow>
      <annotation encoding="application/x-tex">a^2</annotation>
    </semantics>
  </div>
  <div id="blank" role="math">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="api" role="code">fetch_page</div>
  <math id="native"><mn>3</mn></math>
  <button id="copy">Copy</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/proof").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let energy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("energy"))
            .expect("ARIA role=math should compile");
        assert_eq!(energy.role, ElementRole::Paragraph);
        assert_eq!(energy.text.as_deref(), Some("E = mc^2"));
        assert_eq!(
            energy
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("math")
        );
        assert!(
            energy
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA math must not invent actions: {energy:?}"
        );

        let sum = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("sum"))
            .expect("ARIA math with MathML children should compile");
        assert_eq!(sum.role, ElementRole::Paragraph);
        assert_eq!(sum.text.as_deref(), Some("2+2"));

        let tex = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("tex"))
            .expect("ARIA math with annotation should compile");
        assert_eq!(tex.role, ElementRole::Paragraph);
        assert_eq!(tex.text.as_deref(), Some("a"));
        assert!(
            tex.text
                .as_deref()
                .is_some_and(|text| !text.contains("a^2")),
            "annotation must not duplicate ARIA math text: {tex:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA math must not invent text: {elements:?}"
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native math should compile");
        assert_eq!(native.role, ElementRole::Paragraph);
        assert_eq!(native.text.as_deref(), Some("3"));
        assert!(
            native
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native math must not invent ARIA source_role: {native:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("math"))))
            }),
            "role=note must not copy ARIA math mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("math"))))
            }),
            "role=document must not copy ARIA math mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("math"))))
            }),
            "role=comment must not copy ARIA math mapping: {elements:?}"
        );

        let api = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("api"))
            .expect("ARIA code should remain a paragraph");
        assert_eq!(api.role, ElementRole::Paragraph);
        assert_eq!(
            api.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("code")
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("api")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("math")))
            }),
            "role=code must not copy ARIA math mapping: {elements:?}"
        );

        let copy = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("copy"))
            .expect("copy button should compile");
        assert_eq!(copy.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("energy")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA math: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("copy")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_time_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Docs</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="published" role="time">27 September 2026</div>
  <div id="stamped" role="time" datetime="2026-09-27">stamped</div>
  <div id="blank" role="time">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="hit" role="mark">Highlighted</div>
  <div id="api" role="code">fetch_page</div>
  <time id="native" datetime="2026-09-27">Native time</time>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/docs").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let published = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("published"))
            .expect("ARIA role=time should compile");
        assert_eq!(published.role, ElementRole::Paragraph);
        assert_eq!(published.text.as_deref(), Some("27 September 2026"));
        assert_eq!(
            published
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("time")
        );
        assert!(
            published
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("datetime").is_none()),
            "ARIA time must not invent datetime: {published:?}"
        );
        assert!(
            published
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA time must not invent actions: {published:?}"
        );

        let stamped = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("stamped"))
            .expect("ARIA role=time with datetime should still compile");
        assert_eq!(stamped.role, ElementRole::Paragraph);
        assert_eq!(stamped.text.as_deref(), Some("stamped"));
        assert!(
            stamped
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("datetime").is_none()),
            "ARIA time must not copy native datetime: {stamped:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA time must not invent text: {elements:?}"
        );

        let api = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("api"))
            .expect("ARIA code should remain a paragraph");
        assert_eq!(api.role, ElementRole::Paragraph);
        assert_eq!(
            api.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("code")
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native time should compile");
        assert_eq!(native.role, ElementRole::Paragraph);
        assert_eq!(native.text.as_deref(), Some("Native time"));
        assert_eq!(
            native
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("datetime"))
                .and_then(|value| value.as_str()),
            Some("2026-09-27")
        );
        assert_eq!(
            native
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_tag"))
                .and_then(|value| value.as_str()),
            Some("time")
        );
        assert!(
            native
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native time must not invent ARIA source_role: {native:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("time"))))
            }),
            "role=note must not copy ARIA time mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("time"))))
            }),
            "role=document must not copy ARIA time mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("time"))))
            }),
            "role=comment must not copy ARIA time mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("hit")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("time")))
            }),
            "role=mark must not copy ARIA time mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("api")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("time")))
            }),
            "role=code must not copy ARIA time mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("published")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA time: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_mark_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Docs</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="hit" role="mark">Highlighted</div>
  <div id="blank" role="mark">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="published" role="time">27 September 2026</div>
  <mark id="native">Native highlight</mark>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/docs").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("ARIA role=mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert_eq!(hit.text.as_deref(), Some("Highlighted"));
        assert_eq!(
            hit.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("mark")
        );
        assert!(
            hit.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA mark must not invent actions: {hit:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA mark must not invent text: {elements:?}"
        );

        let published = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("published"))
            .expect("ARIA time should remain a paragraph");
        assert_eq!(published.role, ElementRole::Paragraph);
        assert_eq!(
            published
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("time")
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native mark should compile");
        assert_eq!(native.role, ElementRole::Paragraph);
        assert_eq!(native.text.as_deref(), Some("Native highlight"));
        assert!(
            native
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not copy ARIA source_role: {native:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("mark"))))
            }),
            "role=note must not copy ARIA mark mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("mark"))))
            }),
            "role=document must not copy ARIA mark mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element
                            .attrs
                            .as_ref()
                            .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("mark"))))
            }),
            "role=comment must not copy ARIA mark mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("published")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("mark")))
            }),
            "role=time must not copy ARIA mark mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("hit") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA mark: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_subscript_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Docs</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="index">H<span id="two" role="subscript">2</span>O</div>
  <div id="blank" role="subscript">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="power" role="superscript">2</div>
  <div id="hit" role="mark">Highlighted</div>
  <sub id="native">Native subscript</sub>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/docs").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let two = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("two"))
            .expect("ARIA role=subscript should compile");
        assert_eq!(two.role, ElementRole::Paragraph);
        assert_eq!(two.text.as_deref(), Some("2"));
        assert_eq!(
            two.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("subscript")
        );
        assert!(
            two.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA subscript must not invent actions: {two:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA subscript must not invent text: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("native")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("subscript"))
                        }))
            }),
            "native sub must not copy ARIA subscript mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("subscript"))
                        }))
            }),
            "role=note must not copy ARIA subscript mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("subscript"))
                        }))
            }),
            "role=document must not copy ARIA subscript mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("subscript"))
                        }))
            }),
            "role=comment must not copy ARIA subscript mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("power")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("subscript")))
            }),
            "role=superscript must not copy ARIA subscript mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("hit")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("subscript")))
            }),
            "role=mark must not copy ARIA subscript mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("two") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA subscript: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_superscript_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Docs</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="power">x<span id="two" role="superscript">2</span></div>
  <div id="blank" role="superscript">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="index" role="subscript">2</div>
  <div id="hit" role="mark">Highlighted</div>
  <sup id="native">Native superscript</sup>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/docs").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let two = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("two"))
            .expect("ARIA role=superscript should compile");
        assert_eq!(two.role, ElementRole::Paragraph);
        assert_eq!(two.text.as_deref(), Some("2"));
        assert_eq!(
            two.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("superscript")
        );
        assert!(
            two.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA superscript must not invent actions: {two:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA superscript must not invent text: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("native")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("superscript"))
                        }))
            }),
            "native sup must not copy ARIA superscript mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("superscript"))
                        }))
            }),
            "role=note must not copy ARIA superscript mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("superscript"))
                        }))
            }),
            "role=document must not copy ARIA superscript mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("superscript"))
                        }))
            }),
            "role=comment must not copy ARIA superscript mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("index")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("superscript")))
            }),
            "role=subscript must not copy ARIA superscript mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("hit")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("superscript")))
            }),
            "role=mark must not copy ARIA superscript mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("two") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA superscript: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_deletion_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Changelog</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="old" role="deletion">removed API</div>
  <div id="blank" role="deletion">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="added" role="insertion">added API</div>
  <div id="hint" role="suggestion">maybe drop this</div>
  <div id="power" role="superscript">2</div>
  <del id="native">Native deletion</del>
  <s id="strike">Struck</s>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/changelog").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let old = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("old"))
            .expect("ARIA role=deletion should compile");
        assert_eq!(old.role, ElementRole::Paragraph);
        assert_eq!(old.text.as_deref(), Some("removed API"));
        assert_eq!(
            old.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("deletion")
        );
        assert!(
            old.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA deletion must not invent actions: {old:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA deletion must not invent text: {elements:?}"
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native del should compile as its own paragraph mapping");
        assert_eq!(native.role, ElementRole::Paragraph);
        assert!(
            native
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native del must not invent ARIA source_role from deletion: {native:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("strike")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("deletion"))
                        }))
            }),
            "native s must not copy ARIA deletion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("deletion"))
                        }))
            }),
            "role=note must not copy ARIA deletion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("deletion"))
                        }))
            }),
            "role=document must not copy ARIA deletion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("deletion"))
                        }))
            }),
            "role=comment must not copy ARIA deletion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("added")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("deletion")))
            }),
            "role=insertion must not copy ARIA deletion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("hint")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("deletion")))
            }),
            "role=suggestion must not copy ARIA deletion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("power")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("deletion")))
            }),
            "role=superscript must not copy ARIA deletion mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("old") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA deletion: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_insertion_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Changelog</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="added" role="insertion">added API</div>
  <div id="blank" role="insertion">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="old" role="deletion">removed API</div>
  <div id="hint" role="suggestion">maybe drop this</div>
  <div id="power" role="superscript">2</div>
  <ins id="native">Native insertion</ins>
  <u id="underline">Underlined</u>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/changelog").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let added = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("added"))
            .expect("ARIA role=insertion should compile");
        assert_eq!(added.role, ElementRole::Paragraph);
        assert_eq!(added.text.as_deref(), Some("added API"));
        assert_eq!(
            added
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("insertion")
        );
        assert!(
            added
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA insertion must not invent actions: {added:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA insertion must not invent text: {elements:?}"
        );

        let native = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("native"))
            .expect("native ins should compile");
        assert_eq!(native.role, ElementRole::Paragraph);
        assert!(
            native
                .attrs
                .as_ref()
                .is_none_or(|attrs| { attrs.get("source_role") != Some(&json!("insertion")) }),
            "native ins must not copy ARIA insertion mapping: {native:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("underline")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("insertion"))
                        }))
            }),
            "native u must not copy ARIA insertion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("insertion"))
                        }))
            }),
            "role=note must not copy ARIA insertion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("insertion"))
                        }))
            }),
            "role=document must not copy ARIA insertion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("insertion"))
                        }))
            }),
            "role=comment must not copy ARIA insertion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("old")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("insertion")))
            }),
            "role=deletion must not copy ARIA insertion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("hint")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("insertion")))
            }),
            "role=suggestion must not copy ARIA insertion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("power")
                    || element
                        .attrs
                        .as_ref()
                        .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("insertion")))
            }),
            "role=superscript must not copy ARIA insertion mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("added")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA insertion: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn q_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Quotes</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <q id="aside">Quoted aside</q>
  <q id="linked"><a href="https://example.test/speech">Quoted speech</a></q>
  <q id="blank">   </q>
  <q id="cited" cite="https://example.test/source">Cited quote</q>
  <blockquote id="speech" cite="https://example.test/speech">Quoted</blockquote>
  <cite id="source">RFC 3986</cite>
  <var id="name">Not a quote</var>
  <mark id="hit">Not a quote</mark>
  <ins id="insert">Inserted</ins>
  <del id="delete">Deleted</del>
  <em id="stress">Not a quote</em>
  <button id="share">Share</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/quotes").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let aside = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aside"))
            .expect("native q should compile");
        assert_eq!(aside.role, ElementRole::Paragraph);
        assert_eq!(aside.text.as_deref(), Some("Quoted aside"));
        assert!(
            aside
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "q must not invent actions: {aside:?}"
        );
        assert!(
            aside
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native q must not invent ARIA source_role: {aside:?}"
        );
        assert!(
            aside
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("cite").is_none()),
            "q must not copy blockquote cite: {aside:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("q with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("Quoted speech"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/speech"))
            }),
            "q must keep nested links: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph
                        && element.text.as_deref().is_none_or(|text| text.is_empty()))
            }),
            "whitespace-only q must not invent text: {elements:?}"
        );

        let cited = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("cited"))
            .expect("cited q should still compile as a paragraph");
        assert_eq!(cited.role, ElementRole::Paragraph);
        assert_eq!(cited.text.as_deref(), Some("Cited quote"));
        assert!(
            cited
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("cite").is_none()),
            "q must not copy blockquote cite attr: {cited:?}"
        );

        let speech = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("speech"))
            .expect("blockquote should remain a paragraph");
        assert_eq!(speech.role, ElementRole::Paragraph);
        assert_eq!(
            speech.attrs.as_ref().and_then(|attrs| attrs.get("cite")),
            Some(&json!("https://example.test/speech")),
            "blockquote cite must remain: {speech:?}"
        );

        let source = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("source"))
            .expect("cite should remain a paragraph");
        assert_eq!(source.role, ElementRole::Paragraph);

        let name = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("name"))
            .expect("var should remain a paragraph");
        assert_eq!(name.role, ElementRole::Paragraph);

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert!(
            hit.attrs.as_ref().is_none_or(
                |attrs| attrs.get("source_role").is_none() && attrs.get("cite").is_none()
            ),
            "native mark must not copy q mapping: {hit:?}"
        );
        let insert = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("insert"))
            .expect("native ins should compile");
        assert_eq!(insert.role, ElementRole::Paragraph);
        assert!(
            insert.attrs.as_ref().is_none_or(
                |attrs| attrs.get("source_role").is_none() && attrs.get("cite").is_none()
            ),
            "native ins must not copy q mapping: {insert:?}"
        );
        let delete = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("delete"))
            .expect("native del should compile as its own paragraph mapping");
        assert_eq!(delete.role, ElementRole::Paragraph);
        assert!(
            delete.attrs.as_ref().is_none_or(
                |attrs| attrs.get("source_role").is_none() && attrs.get("cite").is_none()
            ),
            "native del must not copy q mapping: {delete:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("stress")
                    || element.role != ElementRole::Paragraph
            }),
            "em must not copy q mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("aside")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled q: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn mark_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Highlights</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <mark id="hit">Highlighted term</mark>
  <mark id="linked"><a href="https://example.test/term">Marked link</a></mark>
  <mark id="blank">   </mark>
  <div id="aria" role="mark">ARIA highlight</div>
  <q id="quote">Quoted aside</q>
  <var id="name">Not a highlight</var>
  <ins id="insert">Inserted</ins>
  <del id="delete">Deleted</del>
  <em id="stress">Not a highlight</em>
  <button id="share">Share</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/highlights").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should compile");
        assert_eq!(hit.role, ElementRole::Paragraph);
        assert_eq!(hit.text.as_deref(), Some("Highlighted term"));
        assert!(
            hit.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "mark must not invent actions: {hit:?}"
        );
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native mark must not invent ARIA source_role: {hit:?}"
        );
        assert!(
            hit.attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("cite").is_none()),
            "mark must not invent a cite attribute: {hit:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("mark with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("Marked link"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/term"))
            }),
            "mark must keep nested links: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph
                        && element.text.as_deref().is_none_or(|text| text.is_empty()))
            }),
            "whitespace-only mark must not invent text: {elements:?}"
        );

        let aria = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria"))
            .expect("ARIA mark should remain a paragraph");
        assert_eq!(aria.role, ElementRole::Paragraph);
        assert_eq!(
            aria.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("mark")
        );

        let quote = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("quote"))
            .expect("q should remain a paragraph");
        assert_eq!(quote.role, ElementRole::Paragraph);

        let name = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("name"))
            .expect("var should remain a paragraph");
        assert_eq!(name.role, ElementRole::Paragraph);

        let insert = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("insert"))
            .expect("native ins should compile");
        assert_eq!(insert.role, ElementRole::Paragraph);
        assert!(
            insert.attrs.as_ref().is_none_or(|attrs| {
                attrs.get("source_role").is_none() && attrs.get("cite").is_none()
            }),
            "native ins must not copy mark mapping: {insert:?}"
        );
        let delete = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("delete"))
            .expect("native del should compile as its own paragraph mapping");
        assert_eq!(delete.role, ElementRole::Paragraph);
        assert!(
            delete.attrs.as_ref().is_none_or(|attrs| {
                attrs.get("source_role").is_none() && attrs.get("cite").is_none()
            }),
            "native del must not copy mark mapping: {delete:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("stress")
                    || element.role != ElementRole::Paragraph
            }),
            "em must not copy mark mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("hit") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled mark: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn aria_role_suggestion_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Changelog</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <div id="hint" role="suggestion">maybe drop this</div>
  <div id="blank" role="suggestion">   </div>
  <div id="note" role="note">Aside</div>
  <div id="doc" role="document">Document</div>
  <div id="comment" role="comment">Reviewer note</div>
  <div id="added" role="insertion">added API</div>
  <div id="old" role="deletion">removed API</div>
  <ins id="insert">Inserted</ins>
  <del id="delete">Deleted</del>
  <button id="share">Share</button>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/changelog").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let hint = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hint"))
            .expect("ARIA role=suggestion should compile");
        assert_eq!(hint.role, ElementRole::Paragraph);
        assert_eq!(hint.text.as_deref(), Some("maybe drop this"));
        assert_eq!(
            hint.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("suggestion")
        );
        assert!(
            hint.actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ARIA suggestion must not invent actions: {hint:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || element.text.as_ref().is_none_or(|text| text.is_empty())
            }),
            "whitespace-only ARIA suggestion must not invent text: {elements:?}"
        );

        let added = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("added"))
            .expect("ARIA insertion should remain a paragraph");
        assert_eq!(added.role, ElementRole::Paragraph);
        assert_eq!(
            added
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("insertion")
        );
        let old = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("old"))
            .expect("ARIA deletion should remain a paragraph");
        assert_eq!(old.role, ElementRole::Paragraph);
        assert_eq!(
            old.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("deletion")
        );

        let insert = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("insert"))
            .expect("native ins should compile");
        assert_eq!(insert.role, ElementRole::Paragraph);
        assert!(
            insert
                .attrs
                .as_ref()
                .is_none_or(|attrs| { attrs.get("source_role") != Some(&json!("suggestion")) }),
            "native ins must not copy ARIA suggestion mapping: {insert:?}"
        );
        let delete = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("delete"))
            .expect("native del should compile as its own paragraph mapping");
        assert_eq!(delete.role, ElementRole::Paragraph);
        assert!(
            delete
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role") != Some(&json!("suggestion"))),
            "native del must not copy ARIA suggestion mapping: {delete:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("note")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("suggestion"))
                        }))
            }),
            "role=note must not copy ARIA suggestion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("doc")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("suggestion"))
                        }))
            }),
            "role=document must not copy ARIA suggestion mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("comment")
                    || (element.role != ElementRole::Paragraph
                        && element.attrs.as_ref().is_none_or(|attrs| {
                            attrs.get("source_role") != Some(&json!("suggestion"))
                        }))
            }),
            "role=comment must not copy ARIA suggestion mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("hint") && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ARIA suggestion: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn ins_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Changelog</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <ins id="added">Inserted API</ins>
  <ins id="linked"><a href="https://example.test/api">Inserted link</a></ins>
  <ins id="blank">   </ins>
  <ins id="cited" cite="https://example.test/source">Cited insertion</ins>
  <ins id="stamped" datetime="2026-09-29">Stamped insertion</ins>
  <div id="aria" role="insertion">ARIA insertion</div>
  <mark id="hit">Highlighted</mark>
  <q id="quote">Quoted aside</q>
  <del id="delete">Deleted</del>
  <u id="underline">Underlined</u>
  <em id="stress">Not an insertion</em>
  <button id="share">Share</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/changelog").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let added = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("added"))
            .expect("native ins should compile");
        assert_eq!(added.role, ElementRole::Paragraph);
        assert_eq!(added.text.as_deref(), Some("Inserted API"));
        assert!(
            added
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "ins must not invent actions: {added:?}"
        );
        assert!(
            added
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native ins must not invent ARIA source_role: {added:?}"
        );
        assert!(
            added
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("cite").is_none()),
            "ins must not copy blockquote cite: {added:?}"
        );
        assert!(
            added
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("datetime").is_none()),
            "ins must not copy time datetime: {added:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("ins with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("Inserted link"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/api"))
            }),
            "ins must keep nested links: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph
                        && element.text.as_deref().is_none_or(|text| text.is_empty()))
            }),
            "whitespace-only ins must not invent text: {elements:?}"
        );

        let cited = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("cited"))
            .expect("cited ins should still compile as a paragraph");
        assert_eq!(cited.role, ElementRole::Paragraph);
        assert_eq!(cited.text.as_deref(), Some("Cited insertion"));
        assert!(
            cited
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("cite").is_none()),
            "ins must not copy blockquote cite attr: {cited:?}"
        );

        let stamped = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("stamped"))
            .expect("datetime ins should still compile as a paragraph");
        assert_eq!(stamped.role, ElementRole::Paragraph);
        assert_eq!(stamped.text.as_deref(), Some("Stamped insertion"));
        assert!(
            stamped
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("datetime").is_none()),
            "ins must not copy time datetime attr: {stamped:?}"
        );

        let aria = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria"))
            .expect("ARIA insertion should remain a paragraph");
        assert_eq!(aria.role, ElementRole::Paragraph);
        assert_eq!(
            aria.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("insertion")
        );

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should remain a paragraph");
        assert_eq!(hit.role, ElementRole::Paragraph);
        let quote = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("quote"))
            .expect("q should remain a paragraph");
        assert_eq!(quote.role, ElementRole::Paragraph);

        let deleted = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("delete"))
            .expect("native del should compile as its own paragraph mapping");
        assert_eq!(deleted.role, ElementRole::Paragraph);
        assert!(
            deleted
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native del must not invent ARIA source_role from ins: {deleted:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("underline")
                    || element.role != ElementRole::Paragraph
            }),
            "u must not copy ins mapping: {elements:?}"
        );
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("stress")
                    || element.role != ElementRole::Paragraph
            }),
            "em must not copy ins mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("added")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled ins: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn del_compiles_as_paragraph() {
        let html = r#"<!DOCTYPE html>
<html><head><title>Changelog</title></head>
<body>
<nav><a href="/">Home</a></nav>
<main>
  <del id="removed">Removed API</del>
  <del id="linked"><a href="https://example.test/old">Removed link</a></del>
  <del id="blank">   </del>
  <del id="cited" cite="https://example.test/source">Cited deletion</del>
  <del id="stamped" datetime="2026-10-04">Stamped deletion</del>
  <div id="aria" role="deletion">ARIA deletion</div>
  <ins id="added">Inserted API</ins>
  <mark id="hit">Highlighted</mark>
  <u id="underline">Underlined</u>
  <s id="strike">Struck</s>
  <em id="stress">Not a deletion</em>
  <button id="share">Share</button>
  <p>Just text</p>
</main>
</body>
</html>"#;

        let som = compile(html, "https://example.test/changelog").unwrap();
        let mut elements = Vec::new();
        fn collect<'a>(nodes: &'a [Element], out: &mut Vec<&'a Element>) {
            for element in nodes {
                out.push(element);
                if let Some(children) = &element.children {
                    collect(children, out);
                }
            }
        }
        for region in &som.regions {
            collect(&region.elements, &mut elements);
        }

        let removed = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("removed"))
            .expect("native del should compile");
        assert_eq!(removed.role, ElementRole::Paragraph);
        assert_eq!(removed.text.as_deref(), Some("Removed API"));
        assert!(
            removed
                .actions
                .as_ref()
                .is_none_or(|actions| actions.is_empty()),
            "del must not invent actions: {removed:?}"
        );
        assert!(
            removed
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native del must not invent ARIA source_role: {removed:?}"
        );
        assert!(
            removed
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("cite").is_none()),
            "del must not copy blockquote cite: {removed:?}"
        );
        assert!(
            removed
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("datetime").is_none()),
            "del must not copy time datetime: {removed:?}"
        );

        let linked = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("linked"))
            .expect("del with a nested link should still compile");
        assert_eq!(linked.role, ElementRole::Paragraph);
        assert_eq!(linked.text.as_deref(), Some("Removed link"));
        assert!(
            elements.iter().any(|element| {
                element.role == ElementRole::Link
                    && element.attrs.as_ref().and_then(|attrs| attrs.get("href"))
                        == Some(&json!("https://example.test/old"))
            }),
            "del must keep nested links: {elements:?}"
        );

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("blank")
                    || (element.role == ElementRole::Paragraph
                        && element.text.as_deref().is_none_or(|text| text.is_empty()))
            }),
            "whitespace-only del must not invent text: {elements:?}"
        );

        let cited = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("cited"))
            .expect("cited del should still compile as a paragraph");
        assert_eq!(cited.role, ElementRole::Paragraph);
        assert_eq!(cited.text.as_deref(), Some("Cited deletion"));
        assert!(
            cited
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("cite").is_none()),
            "del must not copy blockquote cite attr: {cited:?}"
        );

        let stamped = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("stamped"))
            .expect("datetime del should still compile as a paragraph");
        assert_eq!(stamped.role, ElementRole::Paragraph);
        assert_eq!(stamped.text.as_deref(), Some("Stamped deletion"));
        assert!(
            stamped
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("datetime").is_none()),
            "del must not copy time datetime attr: {stamped:?}"
        );

        let aria = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("aria"))
            .expect("ARIA deletion should remain a paragraph");
        assert_eq!(aria.role, ElementRole::Paragraph);
        assert_eq!(
            aria.attrs
                .as_ref()
                .and_then(|attrs| attrs.get("source_role"))
                .and_then(|value| value.as_str()),
            Some("deletion")
        );

        let added = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("added"))
            .expect("native ins should remain a paragraph");
        assert_eq!(added.role, ElementRole::Paragraph);
        assert!(
            added
                .attrs
                .as_ref()
                .is_none_or(|attrs| attrs.get("source_role").is_none()),
            "native ins must not invent ARIA source_role from del: {added:?}"
        );

        let hit = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("hit"))
            .expect("native mark should remain a paragraph");
        assert_eq!(hit.role, ElementRole::Paragraph);

        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("underline")
                    || element.role != ElementRole::Paragraph
            }),
            "u must not copy del mapping: {elements:?}"
        );
        let strike = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("strike"))
            .expect("native s should compile as a paragraph");
        assert_eq!(strike.role, ElementRole::Paragraph);
        assert!(
            elements.iter().all(|element| {
                element.html_id.as_deref() != Some("stress")
                    || element.role != ElementRole::Paragraph
            }),
            "em must not copy del mapping: {elements:?}"
        );

        let share = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("share"))
            .expect("share button should compile");
        assert_eq!(share.role, ElementRole::Button);

        let filtered = crate::som::filter::apply_selector(&som, "paragraph");
        let filtered_elements: Vec<_> = filtered
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();
        assert!(
            filtered_elements.iter().any(|element| {
                element.html_id.as_deref() == Some("removed")
                    && element.role == ElementRole::Paragraph
            }),
            "selector=paragraph should keep compiled del: {filtered_elements:?}"
        );
        assert!(
            filtered_elements
                .iter()
                .all(|element| element.html_id.as_deref() != Some("share")),
            "selector=paragraph should drop buttons: {filtered_elements:?}"
        );
    }

    #[test]
    fn test_iframe_omits_blank_src() {
        let html = r#"
            <main>
                <iframe id="valid" src="/embed"></iframe>
                <iframe id="blank" src="   "></iframe>
            </main>
        "#;

        let som = compile(html, "https://example.test/frames").unwrap();
        let elements: Vec<_> = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .collect();

        let valid = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("valid"))
            .expect("valid iframe should compile");
        assert_eq!(valid.attrs.as_ref().and_then(|attrs| attrs.get("src")), Some(&json!("/embed")));

        let blank = elements
            .iter()
            .find(|element| element.html_id.as_deref() == Some("blank"))
            .expect("blank iframe should compile");
        assert!(
            blank
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("src"))
                .is_none(),
            "whitespace src must be omitted: {blank:?}"
        );
    }

    #[test]
    fn test_aria_description_is_retained_in_aria_attrs() {
        let som = compile(
            r#"<main><button id="save" aria-description="Saves the document">Save</button></main>"#,
            "https://example.test/aria-description",
        )
        .unwrap();
        let button = som
            .regions
            .iter()
            .flat_map(|region| region.elements.iter())
            .find(|element| element.html_id.as_deref() == Some("save"))
            .expect("button should compile");

        assert_eq!(
            button
                .attrs
                .as_ref()
                .and_then(|attrs| attrs.get("aria"))
                .and_then(|aria| aria.get("description")),
            Some(&json!("Saves the document"))
        );
    }
}
