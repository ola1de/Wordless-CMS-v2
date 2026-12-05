//! Parse a Blogger template XML file into [`BloggerTheme`].
//!
//! The XML comes from `wordless-importer`'s hand-rolled reader
//! (`parse_xml`) — no XML crate is available offline, and the reader
//! already handles everything a Blogger template needs: elements,
//! attributes, CDATA (where `b:skin` CSS lives), comments,
//! processing instructions, entities, and the `b:` / `data:` /
//! `expr:` prefixed names.
//!
//! What this parser deliberately does NOT do: run Blogger's template
//! language. `b:if`, `b:loop`, `data:…` and `expr:…` are counted and
//! sampled for the import report, never evaluated.

use thiserror::Error;
use wordless_importer::{parse_xml, XmlNode};

use crate::model::{BloggerSection, BloggerTheme, BloggerVariable, BloggerWidget};

#[derive(Debug, Error)]
pub enum BloggerError {
    #[error("Not valid XML: {0}")]
    InvalidXml(String),
    #[error("Not a Blogger template: {0}")]
    NotBlogger(String),
}

fn find_child<'a>(node: &'a XmlNode, name: &str) -> Option<&'a XmlNode> {
    node.children.iter().find(|c| c.name == name)
}

fn find_all<'a>(node: &'a XmlNode, name: &str, out: &mut Vec<&'a XmlNode>) {
    for child in &node.children {
        if child.name == name {
            out.push(child);
        }
        find_all(child, name, out);
    }
}

/// Serialise a parsed node back to XML text. Used to keep a
/// passthrough widget's original `<b:widget>` verbatim for export.
pub fn serialize_node(node: &XmlNode) -> String {
    let mut out = String::new();
    out.push('<');
    out.push_str(&node.name);
    for (name, value) in &node.attrs {
        out.push(' ');
        out.push_str(name);
        out.push_str("=\"");
        out.push_str(&escape_attr(value));
        out.push('"');
    }
    if node.children.is_empty() && node.text.is_empty() {
        out.push_str("/>");
        return out;
    }
    out.push('>');
    if !node.text.is_empty() {
        out.push_str(&escape_text(&node.text));
    }
    for child in &node.children {
        out.push_str(&serialize_node(child));
    }
    out.push_str("</");
    out.push_str(&node.name);
    out.push('>');
    out
}

fn escape_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_text(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Read one attribute from a raw tag string such as
/// `<Variable name="x" type="color" …/>`. Handles single- and
/// double-quoted values. Returns `""` when absent.
fn tag_attr(tag: &str, name: &str) -> String {
    let needle = format!("{name}=");
    let Some(start) = tag.find(&needle) else {
        return String::new();
    };
    let rest = &tag[start + needle.len()..];
    let mut chars = rest.chars();
    let Some(quote) = chars.next() else {
        return String::new();
    };
    if quote != '"' && quote != '\'' {
        return String::new();
    }
    let mut value = String::new();
    for c in chars {
        if c == quote {
            break;
        }
        value.push(c);
    }
    value
}

/// Parse the `<Variable …/>` definitions out of `b:skin` CSS text.
/// Blogger puts them inside the skin's CDATA as real tags; the XML
/// reader hands us the CDATA as plain text, so they are scanned here
/// (a small tag scanner, not a regex — the shape is fixed).
pub fn parse_skin_variables(skin_css: &str) -> Vec<BloggerVariable> {
    let mut variables = Vec::new();
    let mut rest = skin_css;
    while let Some(start) = rest.find("<Variable") {
        let after = &rest[start..];
        let Some(end) = after.find("/>") else {
            break;
        };
        let tag = &after[..end + 2];
        let name = tag_attr(tag, "name");
        if !name.is_empty() {
            let default = tag_attr(tag, "default");
            let value_attr = tag_attr(tag, "value");
            variables.push(BloggerVariable {
                name,
                variable_type: tag_attr(tag, "type"),
                description: tag_attr(tag, "description"),
                value: if value_attr.is_empty() {
                    default.clone()
                } else {
                    value_attr
                },
                default,
            });
        }
        rest = &after[end + 2..];
    }
    variables
}

/// Substitute `$(variableName)` references in CSS with the variable's
/// value. Unknown names are left as-is and reported by the caller.
pub fn substitute_skin_variables(css: &str, variables: &[BloggerVariable]) -> (String, Vec<String>) {
    let mut out = String::with_capacity(css.len());
    let mut unknown: Vec<String> = Vec::new();
    let mut rest = css;
    while let Some(start) = rest.find("$(") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find(')') {
            Some(end) => {
                let name = &after[..end];
                match variables.iter().find(|v| v.name == name) {
                    Some(var) => out.push_str(&var.value),
                    None => {
                        out.push_str("$(");
                        out.push_str(name);
                        out.push(')');
                        if !unknown.contains(&name.to_string()) {
                            unknown.push(name.to_string());
                        }
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    (out, unknown)
}

/// Find the first node with this name anywhere under `node`,
/// depth-first, in file order. Real templates do not always put
/// `b:skin` under `<head>`: the Azuranook template (Dec 2026) has
/// its `<head>` tags escaped as text while `<b:skin>` and
/// `<b:template-skin>` sit as direct children of `<html>`, so a
/// head-only lookup loses the whole skin.
fn find_anywhere<'a>(node: &'a XmlNode, name: &str) -> Option<&'a XmlNode> {
    if node.name == name {
        return Some(node);
    }
    node.children.iter().find_map(|c| find_anywhere(c, name))
}

/// Every node with this name anywhere under `node`, in file order.
fn find_all_named<'a>(node: &'a XmlNode, name: &str, out: &mut Vec<&'a XmlNode>) {
    if node.name == name {
        out.push(node);
    }
    for child in &node.children {
        find_all_named(child, name, out);
    }
}

/// The blog's own title: the `og:title` meta content when the
/// template carries one, else the first literal `<title>` whose
/// text is non-empty and holds no `data:` reference. `og:title`
/// wins because a Blogger template's `<title>` is usually dynamic
/// (`<data:blog.pageTitle/>`) or conditional (an error-page branch
/// titled "Page not found"), while `og:title` is the title the blog
/// owner set for the site. Returns the title and whether it came
/// from `og:title`.
fn blog_title(root: &XmlNode) -> (Option<String>, bool) {
    let mut metas: Vec<&XmlNode> = Vec::new();
    find_all_named(root, "meta", &mut metas);
    for meta in metas {
        if meta.attr("property") == Some("og:title") {
            if let Some(content) = meta.attr("content") {
                let title = content.trim();
                if !title.is_empty() {
                    return (Some(title.to_string()), true);
                }
            }
        }
    }
    let mut titles: Vec<&XmlNode> = Vec::new();
    find_all_named(root, "title", &mut titles);
    for title in titles {
        let text = title.text.trim();
        if !text.is_empty() && !text.contains("data:") {
            return (Some(text.to_string()), false);
        }
    }
    (None, false)
}

fn parse_widget(node: &XmlNode) -> BloggerWidget {
    let mut settings = Vec::new();
    if let Some(settings_node) = find_child(node, "b:widget-settings") {
        for setting in settings_node.children_named("b:widget-setting") {
            if let Some(name) = setting.attr("name") {
                settings.push((name.to_string(), setting.text.trim().to_string()));
            }
        }
    }
    let includables: Vec<String> = node
        .children_named("b:includable")
        .iter()
        .filter_map(|c| c.attr("id").map(|s| s.to_string()))
        .collect();
    let locked = matches!(node.attr("locked"), Some("true") | Some("yes"));
    BloggerWidget {
        id: node.attr("id").unwrap_or("").to_string(),
        widget_type: node.attr("type").unwrap_or("").to_string(),
        title: node.attr("title").unwrap_or("").to_string(),
        locked,
        mobile: node.attr("mobile").map(|s| s.to_string()),
        page_type: node.attr("pageType").map(|s| s.to_string()),
        visible: node.attr("visible") != Some("false"),
        settings,
        includables,
        raw_xml: serialize_node(node),
    }
}

fn parse_section(node: &XmlNode) -> BloggerSection {
    let max_widgets = node
        .attr("maxwidgets")
        .and_then(|s| s.parse::<usize>().ok());
    BloggerSection {
        id: node.attr("id").unwrap_or("").to_string(),
        name: node
            .attr("name")
            .map(|s| s.to_string())
            .unwrap_or_else(|| node.attr("id").unwrap_or("").to_string()),
        class: node.attr("class").map(|s| s.to_string()),
        max_widgets,
        show_add_element: node.attr("showaddelement") != Some("no"),
        widgets: node.children_named("b:widget").iter().map(|w| parse_widget(w)).collect(),
    }
}

/// Walk the tree collecting every `<b:includable>` id and every
/// template-language expression sample.
fn inventory(node: &XmlNode, includable_ids: &mut Vec<String>, samples: &mut Vec<String>, count: &mut usize) {
    if node.name == "b:includable" {
        if let Some(id) = node.attr("id") {
            includable_ids.push(id.to_string());
        }
    }
    for (name, value) in &node.attrs {
        if name.starts_with("expr:") {
            *count += 1;
            if samples.len() < 20 {
                samples.push(format!("{name}=\"{value}\""));
            }
        }
    }
    if node.name == "b:if" {
        if let Some(cond) = node.attr("cond") {
            *count += 1;
            if samples.len() < 20 {
                samples.push(format!("b:if cond=\"{cond}\""));
            }
        }
    }
    if node.name == "b:loop" {
        if let Some(values) = node.attr("values") {
            *count += 1;
            if samples.len() < 20 {
                samples.push(format!("b:loop values=\"{values}\""));
            }
        }
    }
    // `data:…` references inside text (e.g. `<data:title/>` is an
    // element; `data:blog.title` inside an attribute value or a
    // `<b:eval>` is text). Count each occurrence.
    let mut text = node.text.as_str();
    while let Some(pos) = text.find("data:") {
        *count += 1;
        if samples.len() < 20 {
            let end = text[pos..].find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '<' || c == '>' || c == ')').map(|e| pos + e).unwrap_or(text.len());
            samples.push(text[pos..end].to_string());
        }
        text = &text[pos + 5..];
    }
    for child in &node.children {
        // `<data:title/>` elements are data references too.
        if child.name.starts_with("data:") {
            *count += 1;
            if samples.len() < 20 {
                samples.push(child.name.clone());
            }
        }
        inventory(child, includable_ids, samples, count);
    }
}

/// Parse a Blogger template XML string.
///
/// Fails when the input is not XML at all, when the root element is
/// not `<html>`, or when the file has no `<b:section>` — a template
/// with no sections has no layout for the editor to edit, so it is
/// an error, not an empty theme.
pub fn parse_blogger_xml(xml: &str) -> Result<BloggerTheme, BloggerError> {
    let root = parse_xml(xml).map_err(|e| BloggerError::InvalidXml(e.0))?;
    if root.name != "html" {
        return Err(BloggerError::NotBlogger(format!(
            "Root element is <{}>, expected <html>.",
            root.name
        )));
    }
    let has_blogger_attr = root
        .attrs
        .iter()
        .any(|(n, _)| n.starts_with("b:") || n.starts_with("xmlns:b"));
    // The skin is usually under <head>, but real templates put it
    // elsewhere (see find_anywhere): search the whole tree.
    let has_skin = find_anywhere(&root, "b:skin").is_some();
    if !has_blogger_attr && !has_skin {
        return Err(BloggerError::NotBlogger(
            "No Blogger markers found — no b:* attributes and no <b:skin>. This looks like plain HTML, not a Blogger template.".to_string(),
        ));
    }
    let mut sections: Vec<BloggerSection> = Vec::new();
    let mut section_nodes: Vec<&XmlNode> = Vec::new();
    find_all(&root, "b:section", &mut section_nodes);
    for node in section_nodes {
        sections.push(parse_section(node));
    }
    if sections.is_empty() {
        return Err(BloggerError::NotBlogger(
            "No <b:section> found — a Blogger template needs at least one section to lay out.".to_string(),
        ));
    }
    let mut includable_ids: Vec<String> = Vec::new();
    let mut samples: Vec<String> = Vec::new();
    let mut expression_count = 0usize;
    inventory(&root, &mut includable_ids, &mut samples, &mut expression_count);

    // Skin and title are found anywhere in the tree, not only
    // under <head> (see find_anywhere / blog_title): real templates
    // escape their <head> tags or move the skin out of the head.
    let skin_css = find_anywhere(&root, "b:skin")
        .map(|n| n.text.clone())
        .unwrap_or_default();
    let template_skin_css = find_anywhere(&root, "b:template-skin").map(|n| n.text.clone());
    let (head_title, title_from_og_title) = blog_title(&root);
    let variables = parse_skin_variables(&skin_css);

    Ok(BloggerTheme {
        blogger_version: root.attr("b:version").unwrap_or("").to_string(),
        layouts_version: root.attr("b:layoutsVersion").unwrap_or("").to_string(),
        default_widget_version: root.attr("b:defaultwidgetVersion").unwrap_or("").to_string(),
        responsive: root.attr("b:responsive") == Some("true"),
        skin_css,
        variables,
        template_skin_css,
        sections,
        includable_ids,
        expression_samples: samples,
        expression_count,
        head_title,
        title_from_og_title,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMPLE: &str = r##"<?xml version="1.0" encoding="UTF-8" ?>
<!DOCTYPE html>
<html b:version="2" b:layoutsVersion="3" b:defaultwidgetversion="2" b:responsive="true"
      xmlns:b="http://www.google.com/2005/gml/b" xmlns:data="http://www.google.com/2005/gml/data"
      xmlns:expr="http://www.google.com/2005/gml/expr">
<head>
<title>My Blog</title>
<b:skin><![CDATA[
<Variable name="linkColor" description="Link color" type="color" default="#ff0000" value="#cc0000"/>
body { color: $(linkColor); background: $(bgColor); }
]]></b:skin>
</head>
<body>
<b:section class="main" id="main" name="Main" showaddelement="yes">
  <b:widget id="Blog1" type="Blog" locked="true" title="Blog Posts">
    <b:widget-settings>
      <b:widget-setting name="postsPerPage">7</b:widget-setting>
    </b:widget-settings>
    <b:includable id="main"><b:loop values="data:posts" var="post" /></b:includable>
  </b:widget>
</b:section>
<b:section class="sidebar" id="sidebar" name="Sidebar" showaddelement="yes">
  <b:widget id="Label1" type="Label" locked="false" title="Labels" />
</b:section>
</body>
</html>"##;

    #[test]
    fn parses_sections_widgets_and_skin_variables() {
        let theme = parse_blogger_xml(SIMPLE).expect("parse");
        assert_eq!(theme.blogger_version, "2");
        assert_eq!(theme.layouts_version, "3");
        assert!(theme.responsive);
        assert_eq!(theme.head_title.as_deref(), Some("My Blog"));
        assert_eq!(theme.sections.len(), 2);
        assert_eq!(theme.sections[0].id, "main");
        assert_eq!(theme.sections[0].widgets.len(), 1);
        let blog = &theme.sections[0].widgets[0];
        assert_eq!(blog.widget_type, "Blog");
        assert!(blog.locked);
        assert_eq!(blog.setting("postsPerPage"), "7");
        assert_eq!(blog.includables, vec!["main"]);
        assert_eq!(theme.variables.len(), 1);
        assert_eq!(theme.variables[0].name, "linkColor");
        assert_eq!(theme.variables[0].value, "#cc0000");
    }

    #[test]
    fn variable_substitution_reports_unknown_names() {
        let theme = parse_blogger_xml(SIMPLE).expect("parse");
        let (css, unknown) = substitute_skin_variables(&theme.skin_css, &theme.variables);
        assert!(css.contains("#cc0000"), "{css}");
        assert_eq!(unknown, vec!["bgColor"]);
        assert!(css.contains("$(bgColor)"));
    }

    #[test]
    fn expression_inventory_counts_but_never_runs() {
        let theme = parse_blogger_xml(SIMPLE).expect("parse");
        assert!(theme.expression_count >= 1, "{}", theme.expression_count);
        assert!(theme.includable_ids.contains(&"main".to_string()));
    }

    #[test]
    fn skin_outside_an_escaped_head_and_og_title_fallback() {
        // The real Azuranook template (Dec 2026): its <head> tags
        // are escaped as text, the meta tags inside are real
        // elements, and <b:skin> / <b:template-skin> sit as direct
        // children of <html>. The old head-only lookup lost the
        // whole skin and the title.
        let xml = r##"<?xml version="1.0" encoding="UTF-8" ?>
<!DOCTYPE html>
<html b:version="2" b:responsive="true" xmlns:b="http://www.google.com/2005/gml/b">
&lt;head&gt;
<meta content="Azura Nook" property="og:title"/>
<title>Page not found</title>
<title><data:blog.pageName/></title>
&lt;/head&gt;
<b:template-skin><![CDATA[ .x { color: red; } ]]></b:template-skin>
<b:skin><![CDATA[ body { color: #333; font-family: 'Montserrat', arial, sans-serif; } ]]></b:skin>
<body>
<b:section class="main" id="main" name="Main" showaddelement="yes">
  <b:widget id="Blog1" type="Blog" locked="true" title="Blog Posts" />
</b:section>
</body>
</html>"##;
        let theme = parse_blogger_xml(xml).expect("parse");
        assert!(theme.skin_css.contains("#333"), "{}", theme.skin_css);
        assert!(theme.template_skin_css.is_some());
        assert_eq!(theme.head_title.as_deref(), Some("Azura Nook"));
        assert!(theme.title_from_og_title);
        assert_eq!(theme.sections.len(), 1);
    }

    #[test]
    fn literal_title_used_when_no_og_title() {
        let theme = parse_blogger_xml(SIMPLE).expect("parse");
        assert_eq!(theme.head_title.as_deref(), Some("My Blog"));
        assert!(!theme.title_from_og_title);
    }

    #[test]
    fn non_blogger_input_is_an_error_not_a_guess() {
        assert!(parse_blogger_xml("<html><body><p>hi</p></body></html>").is_err());
        assert!(parse_blogger_xml("not xml at all").is_err());
        assert!(parse_blogger_xml("<html b:version=\"2\"><body></body></html>").is_err());
    }

    #[test]
    fn serialize_node_round_trips_a_widget() {
        let theme = parse_blogger_xml(SIMPLE).expect("parse");
        let raw = &theme.sections[0].widgets[0].raw_xml;
        assert!(raw.contains("<b:widget"), "{raw}");
        assert!(raw.contains("Blog1"), "{raw}");
        // The serialised form parses again to the same widget.
        let reparsed = parse_xml(&format!("<root>{raw}</root>")).expect("reparse");
        let widget = reparsed.children.iter().find(|c| c.name == "b:widget").expect("widget");
        assert_eq!(widget.attr("id"), Some("Blog1"));
    }

    #[test]
    fn tag_attr_handles_both_quote_styles() {
        assert_eq!(tag_attr(r#"<Variable name="x" default='y'/>"#, "name"), "x");
        assert_eq!(tag_attr(r#"<Variable name="x" default='y'/>"#, "default"), "y");
        assert_eq!(tag_attr(r#"<Variable name="x"/>"#, "missing"), "");
    }
}
