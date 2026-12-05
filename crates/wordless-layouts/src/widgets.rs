//! Widgets and the Blogger-style layout document.
//!
//! The kernel widget list in `docs/v3/03-theme-contract.md` §4 is a
//! closed list (search, menu, recent posts, categories). Blogger
//! import (`docs/v3/09-blogger-compatibility.md`) needs a wider list,
//! so this module is the one place that list lives: every widget kind
//! WORDLESS can render, what Blogger gadget it came from (if any),
//! and the settings each kind accepts.
//!
//! A [`LayoutDocument`] is what the Layout editor works on: sections
//! (Blogger's `b:section`) holding widgets in order. All edits are
//! pure functions on the document, so the admin editor and the Rust
//! importer share the same rules — a move the editor allows, the
//! importer allows, and vice versa. Nothing here touches a database
//! or the network.
//!
//! Rules (Blogger's own, kept):
//! - The Blog widget (the post list) is locked: it cannot be removed
//!   or moved out of the main section. Blogger locks it the same way.
//! - A section holding a locked widget cannot be removed.
//! - Widget ids are unique across the whole document.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a widget does. Serialised kebab-case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WidgetKind {
    /// The post list itself — the Blogger Blog widget. Exactly one
    /// per document, locked, in the main section.
    BlogPosts,
    /// Site title / logo — the Blogger Header gadget.
    Header,
    /// Site search box — Blogger BlogSearch / CustomSearch.
    Search,
    /// A menu of pages or links — Blogger PageList.
    Menu,
    /// Recent posts — Blogger BlogList is close, PopularPosts is not.
    RecentPosts,
    /// Categories / tags — Blogger Label.
    Labels,
    /// Most-read posts — Blogger PopularPosts.
    PopularPosts,
    /// A list of links — Blogger LinkList.
    LinkList,
    /// A list of older posts by month — Blogger BlogArchive.
    BlogArchive,
    /// Free-form HTML — Blogger HTML gadget.
    Html,
    /// Plain text — Blogger Text gadget.
    Text,
    /// One image with an optional caption/link — Blogger Image /
    /// SingleImage.
    Image,
    /// An external feed — Blogger Feed.
    Feed,
    /// The author / profile box — Blogger Profile / BlogProfile.
    Profile,
    /// One chosen post — Blogger FeaturedPost.
    FeaturedPost,
    /// Follow links — Blogger Followers / FollowByEmail, minus the
    /// Google follower count, which cannot move (see the mapping
    /// table in `wordless-blogger`).
    Follow,
    /// An ad slot — Blogger AdSense. WORDLESS serves no ads; this
    /// renders an empty slot and keeps the settings so the export
    /// round-trips.
    AdSlot,
    /// Visit numbers — Blogger Stats. Needs the Analytics plugin;
    /// without it, renders a short note instead of numbers.
    Stats,
    /// A contact form — Blogger ContactForm. Needs the Forms plugin;
    /// without it, renders a link to the contact page.
    ContactForm,
    /// A Blogger gadget with no WORDLESS equivalent. Renders nothing
    /// on the site; kept verbatim so export back to Blogger XML
    /// restores it unchanged. Never silently dropped.
    BloggerRaw,
}

impl WidgetKind {
    pub fn parse(s: &str) -> Option<WidgetKind> {
        match s {
            "blog-posts" => Some(WidgetKind::BlogPosts),
            "header" => Some(WidgetKind::Header),
            "search" => Some(WidgetKind::Search),
            "menu" => Some(WidgetKind::Menu),
            "recent-posts" => Some(WidgetKind::RecentPosts),
            "labels" => Some(WidgetKind::Labels),
            "popular-posts" => Some(WidgetKind::PopularPosts),
            "link-list" => Some(WidgetKind::LinkList),
            "blog-archive" => Some(WidgetKind::BlogArchive),
            "html" => Some(WidgetKind::Html),
            "text" => Some(WidgetKind::Text),
            "image" => Some(WidgetKind::Image),
            "feed" => Some(WidgetKind::Feed),
            "profile" => Some(WidgetKind::Profile),
            "featured-post" => Some(WidgetKind::FeaturedPost),
            "follow" => Some(WidgetKind::Follow),
            "ad-slot" => Some(WidgetKind::AdSlot),
            "stats" => Some(WidgetKind::Stats),
            "contact-form" => Some(WidgetKind::ContactForm),
            "blogger-raw" => Some(WidgetKind::BloggerRaw),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            WidgetKind::BlogPosts => "blog-posts",
            WidgetKind::Header => "header",
            WidgetKind::Search => "search",
            WidgetKind::Menu => "menu",
            WidgetKind::RecentPosts => "recent-posts",
            WidgetKind::Labels => "labels",
            WidgetKind::PopularPosts => "popular-posts",
            WidgetKind::LinkList => "link-list",
            WidgetKind::BlogArchive => "blog-archive",
            WidgetKind::Html => "html",
            WidgetKind::Text => "text",
            WidgetKind::Image => "image",
            WidgetKind::Feed => "feed",
            WidgetKind::Profile => "profile",
            WidgetKind::FeaturedPost => "featured-post",
            WidgetKind::Follow => "follow",
            WidgetKind::AdSlot => "ad-slot",
            WidgetKind::Stats => "stats",
            WidgetKind::ContactForm => "contact-form",
            WidgetKind::BloggerRaw => "blogger-raw",
        }
    }

    /// The plain-language name shown in the editor.
    pub fn label(self) -> &'static str {
        match self {
            WidgetKind::BlogPosts => "Blog posts",
            WidgetKind::Header => "Header",
            WidgetKind::Search => "Search",
            WidgetKind::Menu => "Menu",
            WidgetKind::RecentPosts => "Recent posts",
            WidgetKind::Labels => "Labels",
            WidgetKind::PopularPosts => "Popular posts",
            WidgetKind::LinkList => "Link list",
            WidgetKind::BlogArchive => "Blog archive",
            WidgetKind::Html => "HTML",
            WidgetKind::Text => "Text",
            WidgetKind::Image => "Image",
            WidgetKind::Feed => "Feed",
            WidgetKind::Profile => "Profile",
            WidgetKind::FeaturedPost => "Featured post",
            WidgetKind::Follow => "Follow",
            WidgetKind::AdSlot => "Ad slot",
            WidgetKind::Stats => "Site stats",
            WidgetKind::ContactForm => "Contact form",
            WidgetKind::BloggerRaw => "Blogger gadget (kept as-is)",
        }
    }

    /// One plain sentence saying what the widget does on the site.
    /// Shown in the add-widget picker; no jargon.
    pub fn description(self) -> &'static str {
        match self {
            WidgetKind::BlogPosts => "The list of posts on the home page. Every site has one, and it cannot be removed.",
            WidgetKind::Header => "The site title and logo at the top of the page.",
            WidgetKind::Search => "A box visitors use to search the site.",
            WidgetKind::Menu => "A list of pages, shown as links.",
            WidgetKind::RecentPosts => "The newest posts, with links.",
            WidgetKind::Labels => "The labels (categories) used on the site, with a post count each.",
            WidgetKind::PopularPosts => "The posts visitors read most.",
            WidgetKind::LinkList => "A list of links you choose, each with a title.",
            WidgetKind::BlogArchive => "Older posts grouped by month.",
            WidgetKind::Html => "Any HTML you paste in — a badge, a bit of code, an embed.",
            WidgetKind::Text => "A short block of plain text.",
            WidgetKind::Image => "One image, with an optional caption and link.",
            WidgetKind::Feed => "The latest items from another site's feed.",
            WidgetKind::Profile => "A short box about the author, with a photo.",
            WidgetKind::FeaturedPost => "One post you pick to show off.",
            WidgetKind::Follow => "Links where visitors can follow the site. Follower counts from Blogger do not carry over.",
            WidgetKind::AdSlot => "A space where an ad would go. Wordless shows no ads, so this stays empty and keeps its settings for export.",
            WidgetKind::Stats => "How many visits the site gets. Needs the Analytics plugin, otherwise it shows a short note instead.",
            WidgetKind::ContactForm => "A form visitors use to get in touch. Needs the Forms plugin, otherwise it shows a link to the contact page.",
            WidgetKind::BloggerRaw => "A Blogger gadget Wordless has no version of. It shows nothing here, but it is kept whole so it comes back if you export to Blogger again.",
        }
    }

    /// The Blogger gadget types that map to this kind (empty for
    /// WORDLESS-only kinds). The mapping table in `wordless-blogger`
    /// is built from this.
    pub fn blogger_types(self) -> &'static [&'static str] {
        match self {
            WidgetKind::BlogPosts => &["Blog"],
            WidgetKind::Header => &["Header"],
            WidgetKind::Search => &["BlogSearch", "CustomSearch"],
            WidgetKind::Menu => &["PageList"],
            WidgetKind::RecentPosts => &["BlogList"],
            WidgetKind::Labels => &["Label"],
            WidgetKind::PopularPosts => &["PopularPosts"],
            WidgetKind::LinkList => &["LinkList"],
            WidgetKind::BlogArchive => &["BlogArchive"],
            WidgetKind::Html => &["HTML"],
            WidgetKind::Text => &["Text"],
            WidgetKind::Image => &["Image", "SingleImage"],
            WidgetKind::Feed => &["Feed"],
            WidgetKind::Profile => &["Profile", "BlogProfile"],
            WidgetKind::FeaturedPost => &["FeaturedPost"],
            WidgetKind::Follow => &["Followers", "FollowByEmail"],
            WidgetKind::AdSlot => &["AdSense"],
            WidgetKind::Stats => &["Stats"],
            WidgetKind::ContactForm => &["ContactForm"],
            WidgetKind::BloggerRaw => &[],
        }
    }
}

/// One setting a widget kind accepts, for the editor's settings form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WidgetSettingDef {
    pub key: String,
    pub label: String,
    /// `text` | `number` | `boolean` | `url` | `textarea`.
    #[serde(rename = "type")]
    pub setting_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    /// Plain-language help shown under the control.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub help: Option<String>,
}

fn setting(key: &str, label: &str, setting_type: &str, help: &str) -> WidgetSettingDef {
    WidgetSettingDef {
        key: key.to_string(),
        label: label.to_string(),
        setting_type: setting_type.to_string(),
        default: None,
        help: Some(help.to_string()),
    }
}

/// The settings the editor offers for one kind. Unknown keys in a
/// stored widget are kept (they may be Blogger settings the export
/// needs) but never shown as editable controls.
pub fn settings_for(kind: WidgetKind) -> Vec<WidgetSettingDef> {
    match kind {
        WidgetKind::BlogPosts => vec![
            setting("postsPerPage", "Posts per page", "number", "How many posts show on the home page."),
            setting("showComments", "Show comment counts", "boolean", "Show how many comments each post has."),
        ],
        WidgetKind::Header => vec![
            setting("showTitle", "Show the site title", "boolean", "Turn off to show only the logo image."),
            setting("imageUrl", "Logo image", "url", "A site image, or leave blank to use text only."),
        ],
        WidgetKind::Search => vec![],
        WidgetKind::Menu => vec![
            setting("showHome", "Include a Home link", "boolean", "Add a link back to the home page at the top."),
        ],
        WidgetKind::RecentPosts => vec![
            setting("count", "How many posts", "number", "Between 1 and 20."),
        ],
        WidgetKind::Labels => vec![
            setting("display", "Show as", "text", "Either \"list\" or \"cloud\"."),
            setting("showCounts", "Show post counts", "boolean", "Show how many posts each label has."),
        ],
        WidgetKind::PopularPosts => vec![
            setting("count", "How many posts", "number", "Between 1 and 10."),
            setting("showThumbnails", "Show thumbnails", "boolean", "Show a small image next to each post."),
        ],
        WidgetKind::LinkList => vec![
            setting("links", "Links", "textarea", "One link per line: title, then the address, separated by a comma."),
        ],
        WidgetKind::BlogArchive => vec![
            setting("display", "Show as", "text", "Either \"hierarchy\" (months under years) or \"flat\"."),
        ],
        WidgetKind::Html => vec![
            setting("content", "HTML", "textarea", "The HTML to show. Scripts are stripped for safety."),
        ],
        WidgetKind::Text => vec![
            setting("content", "Text", "textarea", "Plain text, shown as written."),
        ],
        WidgetKind::Image => vec![
            setting("imageUrl", "Image", "url", "A site image."),
            setting("caption", "Caption", "text", "Short text under the image."),
            setting("linkUrl", "Link", "url", "Where the image links to, if anywhere."),
        ],
        WidgetKind::Feed => vec![
            setting("feedUrl", "Feed address", "url", "The address of the feed to read."),
            setting("count", "How many items", "number", "Between 1 and 10."),
        ],
        WidgetKind::Profile => vec![
            setting("showPhoto", "Show the photo", "boolean", "Show the author's photo."),
            setting("bio", "Short bio", "textarea", "A sentence or two about the author."),
        ],
        WidgetKind::FeaturedPost => vec![
            setting("postSlug", "Post", "text", "The address (slug) of the post to feature."),
            setting("showImage", "Show the post image", "boolean", "Show the post's main image."),
        ],
        WidgetKind::Follow => vec![
            setting("showCounts", "Show follower counts", "boolean", "Blogger counts do not carry over, so this stays off unless you add your own numbers."),
        ],
        WidgetKind::AdSlot => vec![
            setting("clientId", "Ad client ID", "text", "Kept as it was in Blogger, so it exports back unchanged."),
            setting("slotId", "Ad slot ID", "text", "Kept as it was in Blogger, so it exports back unchanged."),
        ],
        WidgetKind::Stats => vec![],
        WidgetKind::ContactForm => vec![
            setting("emailTo", "Send messages to", "text", "The address that gets the messages."),
        ],
        WidgetKind::BloggerRaw => vec![],
    }
}

/// The full catalog, in picker order.
pub fn widget_catalog() -> Vec<WidgetKind> {
    vec![
        WidgetKind::BlogPosts,
        WidgetKind::Header,
        WidgetKind::Search,
        WidgetKind::Menu,
        WidgetKind::RecentPosts,
        WidgetKind::Labels,
        WidgetKind::PopularPosts,
        WidgetKind::LinkList,
        WidgetKind::BlogArchive,
        WidgetKind::Html,
        WidgetKind::Text,
        WidgetKind::Image,
        WidgetKind::Feed,
        WidgetKind::Profile,
        WidgetKind::FeaturedPost,
        WidgetKind::Follow,
        WidgetKind::AdSlot,
        WidgetKind::Stats,
        WidgetKind::ContactForm,
        WidgetKind::BloggerRaw,
    ]
}

/// One widget sitting in a section.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetInstance {
    /// Unique across the document, e.g. `Label1`.
    pub id: String,
    pub kind: WidgetKind,
    /// The title shown above the widget on the site (may be empty).
    #[serde(default)]
    pub title: String,
    /// Settings as a JSON object; keys come from
    /// [`settings_for`] plus any Blogger settings kept for export.
    #[serde(default)]
    pub settings: Value,
    /// Blogger locked this widget: it cannot be moved out of its
    /// section or removed. The Blog widget is always locked.
    #[serde(default)]
    pub locked: bool,
    /// The Blogger gadget type this came from, if any
    /// (e.g. `"Label"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blogger_type: Option<String>,
    /// For `BloggerRaw` widgets: the original `<b:widget>…</b:widget>`
    /// XML, verbatim, for export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blogger_raw: Option<String>,
}

impl WidgetInstance {
    pub fn new(id: &str, kind: WidgetKind) -> WidgetInstance {
        WidgetInstance {
            id: id.to_string(),
            kind,
            title: String::new(),
            settings: Value::Object(Default::default()),
            locked: kind == WidgetKind::BlogPosts,
            blogger_type: None,
            blogger_raw: None,
        }
    }

    /// True when this widget must stay where it is.
    pub fn is_locked(&self) -> bool {
        self.locked || self.kind == WidgetKind::BlogPosts
    }
}

/// One Blogger-style section: a named area of the page that holds
/// widgets in order. Sections render as columns in the editor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WidgetSection {
    /// Unique id, e.g. `sidebar` or `main`.
    pub id: String,
    /// The name shown in the editor, e.g. `Sidebar`.
    pub name: String,
    /// The CSS class from the Blogger section, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// How many widgets this section may hold (`None` = no limit).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_widgets: Option<usize>,
    /// Whether the editor offers "add a gadget" here.
    #[serde(default = "default_true")]
    pub show_add_element: bool,
    pub widgets: Vec<WidgetInstance>,
}

fn default_true() -> bool {
    true
}

impl WidgetSection {
    pub fn new(id: &str, name: &str) -> WidgetSection {
        WidgetSection {
            id: id.to_string(),
            name: name.to_string(),
            class: None,
            max_widgets: None,
            show_add_element: true,
            widgets: Vec::new(),
        }
    }

    pub fn find_widget(&self, widget_id: &str) -> Option<&WidgetInstance> {
        self.widgets.iter().find(|w| w.id == widget_id)
    }
}

/// The whole editable layout: sections in display order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LayoutDocument {
    pub sections: Vec<WidgetSection>,
}

impl Default for LayoutDocument {
    fn default() -> Self {
        LayoutDocument {
            sections: vec![
                WidgetSection {
                    id: "header".to_string(),
                    name: "Header".to_string(),
                    class: Some("header".to_string()),
                    max_widgets: None,
                    show_add_element: true,
                    widgets: vec![WidgetInstance::new("Header1", WidgetKind::Header)],
                },
                WidgetSection {
                    id: "main".to_string(),
                    name: "Main".to_string(),
                    class: Some("main".to_string()),
                    max_widgets: None,
                    show_add_element: true,
                    widgets: vec![WidgetInstance::new("Blog1", WidgetKind::BlogPosts)],
                },
                WidgetSection {
                    id: "sidebar".to_string(),
                    name: "Sidebar".to_string(),
                    class: Some("sidebar".to_string()),
                    max_widgets: None,
                    show_add_element: true,
                    widgets: vec![
                        WidgetInstance::new("BlogSearch1", WidgetKind::Search),
                        WidgetInstance::new("Label1", WidgetKind::Labels),
                    ],
                },
                WidgetSection {
                    id: "footer".to_string(),
                    name: "Footer".to_string(),
                    class: Some("footer".to_string()),
                    max_widgets: None,
                    show_add_element: true,
                    widgets: vec![],
                },
            ],
        }
    }
}

/// One failed edit, with the reason in plain words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WidgetEditError(pub String);

impl std::fmt::Display for WidgetEditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WidgetEditError {}

fn err(msg: impl Into<String>) -> WidgetEditError {
    WidgetEditError(msg.into())
}

impl LayoutDocument {
    pub fn find_section(&self, section_id: &str) -> Option<&WidgetSection> {
        self.sections.iter().find(|s| s.id == section_id)
    }

    pub fn find_section_mut(&mut self, section_id: &str) -> Option<&mut WidgetSection> {
        self.sections.iter_mut().find(|s| s.id == section_id)
    }

    /// Where a widget lives, as (section index, widget index).
    pub fn locate(&self, widget_id: &str) -> Option<(usize, usize)> {
        for (si, section) in self.sections.iter().enumerate() {
            if let Some(wi) = section.widgets.iter().position(|w| w.id == widget_id) {
                return Some((si, wi));
            }
        }
        None
    }

    pub fn widget_ids(&self) -> Vec<&str> {
        self.sections
            .iter()
            .flat_map(|s| s.widgets.iter().map(|w| w.id.as_str()))
            .collect()
    }

    /// A fresh id for a new widget of this kind: the kind's Blogger
    /// name plus the next free number (`Label1`, `Label2`, …).
    pub fn next_widget_id(&self, kind: WidgetKind) -> String {
        let base = kind
            .blogger_types()
            .first()
            .copied()
            .unwrap_or_else(|| kind.name());
        let taken = self.widget_ids();
        let mut n = 1;
        loop {
            let id = format!("{base}{n}");
            if !taken.contains(&id.as_str()) {
                return id;
            }
            n += 1;
        }
    }

    /// Add a widget to a section (at the end, or at `position`).
    /// The Blog widget cannot be added — a document has exactly one,
    /// and it is created with the document.
    pub fn add_widget(
        &mut self,
        section_id: &str,
        kind: WidgetKind,
        position: Option<usize>,
    ) -> Result<&WidgetInstance, WidgetEditError> {
        if kind == WidgetKind::BlogPosts {
            return Err(err(
                "The blog posts widget already exists — a site has exactly one, in the main section.",
            ));
        }
        let id = self.next_widget_id(kind);
        let section = self
            .find_section_mut(section_id)
            .ok_or_else(|| err(format!("No section called \"{section_id}\".")))?;
        if !section.show_add_element {
            return Err(err(format!(
                "The \"{}\" section does not accept new widgets.",
                section.name
            )));
        }
        if let Some(max) = section.max_widgets {
            if section.widgets.len() >= max {
                return Err(err(format!(
                    "The \"{}\" section already holds its limit of {max} widget(s).",
                    section.name
                )));
            }
        }
        let widget = WidgetInstance::new(&id, kind);
        let at = position.unwrap_or(section.widgets.len()).min(section.widgets.len());
        section.widgets.insert(at, widget);
        Ok(&section.widgets[at])
    }

    /// Move a widget — the drag-and-drop operation. `to_index` is
    /// the position in the target section after the move. Moving
    /// within the same section reorders; moving across sections
    /// relocates. Locked widgets stay in their section.
    pub fn move_widget(
        &mut self,
        widget_id: &str,
        to_section_id: &str,
        to_index: usize,
    ) -> Result<(), WidgetEditError> {
        let (from_si, from_wi) = self
            .locate(widget_id)
            .ok_or_else(|| err(format!("No widget called \"{widget_id}\".")))?;
        let to_si = self
            .sections
            .iter()
            .position(|s| s.id == to_section_id)
            .ok_or_else(|| err(format!("No section called \"{to_section_id}\".")))?;
        let widget = &self.sections[from_si].widgets[from_wi];
        if widget.is_locked() && from_si != to_si {
            return Err(err(format!(
                "The \"{}\" widget is locked in the \"{}\" section — it cannot move to another section.",
                widget.title_or_kind(),
                self.sections[from_si].name
            )));
        }
        if let Some(max) = self.sections[to_si].max_widgets {
            let growing = from_si != to_si && self.sections[to_si].widgets.len() >= max;
            if growing {
                return Err(err(format!(
                    "The \"{}\" section already holds its limit of {max} widget(s).",
                    self.sections[to_si].name
                )));
            }
        }
        let widget = self.sections[from_si].widgets.remove(from_wi);
        let target = &mut self.sections[to_si];
        // Dropping below the removed widget in the same section
        // shifts the target index by one.
        let at = if from_si == to_si && to_index > from_wi {
            to_index.saturating_sub(1)
        } else {
            to_index
        }
        .min(target.widgets.len());
        target.widgets.insert(at, widget);
        Ok(())
    }

    /// Remove a widget. Locked widgets (including the blog posts
    /// widget) cannot be removed.
    pub fn remove_widget(&mut self, widget_id: &str) -> Result<WidgetInstance, WidgetEditError> {
        let (si, wi) = self
            .locate(widget_id)
            .ok_or_else(|| err(format!("No widget called \"{widget_id}\".")))?;
        if self.sections[si].widgets[wi].is_locked() {
            return Err(err(format!(
                "The \"{}\" widget is locked — it cannot be removed.",
                self.sections[si].widgets[wi].title_or_kind()
            )));
        }
        Ok(self.sections[si].widgets.remove(wi))
    }

    /// Change a widget's title and settings. Only known settings for
    /// the kind are replaced; anything else in the stored settings
    /// (e.g. Blogger settings kept for export) is left alone.
    /// `settings` keys must be strings of at most 10,000 chars.
    pub fn configure_widget(
        &mut self,
        widget_id: &str,
        title: Option<&str>,
        settings: &Value,
    ) -> Result<(), WidgetEditError> {
        let (si, wi) = self
            .locate(widget_id)
            .ok_or_else(|| err(format!("No widget called \"{widget_id}\".")))?;
        let widget = &mut self.sections[si].widgets[wi];
        if let Some(t) = title {
            if t.len() > 120 {
                return Err(err("A widget title can be at most 120 characters."));
            }
            widget.title = t.to_string();
        }
        let patch = settings
            .as_object()
            .ok_or_else(|| err("Widget settings must be an object."))?;
        let known: Vec<String> = settings_for(widget.kind)
            .into_iter()
            .map(|d| d.key)
            .collect();
        let mut current = widget.settings.as_object().cloned().unwrap_or_default();
        for (key, value) in patch {
            if !known.contains(key) {
                return Err(err(format!(
                    "\"{key}\" is not a setting for a {} widget.",
                    widget.kind.label()
                )));
            }
            if let Some(text) = value.as_str() {
                if text.len() > 10_000 {
                    return Err(err(format!("The \"{key}\" setting is too long.")));
                }
            }
            current.insert(key.clone(), value.clone());
        }
        widget.settings = Value::Object(current);
        Ok(())
    }

    /// Add an empty section at the end.
    pub fn add_section(&mut self, id: &str, name: &str) -> Result<(), WidgetEditError> {
        if id.is_empty() || id.len() > 40 || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return Err(err(
                "A section id uses letters, numbers, dashes and underscores only, up to 40 characters.",
            ));
        }
        if self.find_section(id).is_some() {
            return Err(err(format!("There is already a section called \"{id}\".")));
        }
        if name.trim().is_empty() || name.len() > 60 {
            return Err(err("A section needs a name of 1–60 characters."));
        }
        self.sections.push(WidgetSection::new(id, name.trim()));
        Ok(())
    }

    /// Remove a section. Refused when it holds a locked widget; its
    /// other widgets are dropped with it, so the caller should move
    /// them first.
    pub fn remove_section(&mut self, section_id: &str) -> Result<WidgetSection, WidgetEditError> {
        let pos = self
            .sections
            .iter()
            .position(|s| s.id == section_id)
            .ok_or_else(|| err(format!("No section called \"{section_id}\".")))?;
        if self.sections[pos].widgets.iter().any(|w| w.is_locked()) {
            return Err(err(format!(
                "The \"{}\" section holds a locked widget, so it cannot be removed. Move the other widgets out first.",
                self.sections[pos].name
            )));
        }
        Ok(self.sections.remove(pos))
    }

    /// Rename a section.
    pub fn rename_section(&mut self, section_id: &str, name: &str) -> Result<(), WidgetEditError> {
        if name.trim().is_empty() || name.len() > 60 {
            return Err(err("A section needs a name of 1–60 characters."));
        }
        let section = self
            .find_section_mut(section_id)
            .ok_or_else(|| err(format!("No section called \"{section_id}\".")))?;
        section.name = name.trim().to_string();
        Ok(())
    }

    /// Every problem with the document, in plain words. Empty means
    /// the document is sound: exactly one blog-posts widget, unique
    /// ids, no section over its limit.
    pub fn validate(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let blog_count = self
            .sections
            .iter()
            .flat_map(|s| s.widgets.iter())
            .filter(|w| w.kind == WidgetKind::BlogPosts)
            .count();
        if blog_count == 0 {
            problems.push("The layout has no blog posts widget — a site needs one to show its posts.".to_string());
        } else if blog_count > 1 {
            problems.push(format!("The layout has {blog_count} blog posts widgets — a site has exactly one."));
        }
        let mut seen: Vec<&str> = Vec::new();
        for section in &self.sections {
            for widget in &section.widgets {
                if seen.contains(&widget.id.as_str()) {
                    problems.push(format!("Two widgets are called \"{}\" — ids must be unique.", widget.id));
                }
                seen.push(widget.id.as_str());
            }
            if let Some(max) = section.max_widgets {
                if section.widgets.len() > max {
                    problems.push(format!(
                        "The \"{}\" section holds {} widgets but its limit is {max}.",
                        section.name,
                        section.widgets.len()
                    ));
                }
            }
        }
        problems
    }

    /// Serialise for storage (one JSON string, e.g. a site option).
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| "{\"sections\":[]}".to_string())
    }

    /// Parse stored JSON leniently: bad JSON is `None`, never a
    /// panic, and the caller falls back to the default document.
    pub fn from_json(raw: &str) -> Option<LayoutDocument> {
        serde_json::from_str(raw).ok()
    }
}

impl WidgetInstance {
    fn title_or_kind(&self) -> String {
        if self.title.is_empty() {
            self.kind.label().to_string()
        } else {
            self.title.clone()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_document_has_one_locked_blog_widget() {
        let doc = LayoutDocument::default();
        assert_eq!(doc.sections.len(), 4);
        assert!(doc.validate().is_empty());
        let (si, _) = doc.locate("Blog1").expect("Blog1");
        assert_eq!(doc.sections[si].id, "main");
        assert!(doc.sections[si].widgets[0].is_locked());
    }

    #[test]
    fn add_widget_appends_with_a_free_id() {
        let mut doc = LayoutDocument::default();
        let added = doc.add_widget("sidebar", WidgetKind::Labels, None).unwrap();
        assert_eq!(added.id, "Label2");
        assert_eq!(doc.find_section("sidebar").unwrap().widgets.len(), 3);
        // Adding the blog widget is refused.
        assert!(doc.add_widget("sidebar", WidgetKind::BlogPosts, None).is_err());
    }

    #[test]
    fn add_widget_respects_the_section_limit() {
        let mut doc = LayoutDocument::default();
        doc.find_section_mut("sidebar").unwrap().max_widgets = Some(2);
        let err = doc.add_widget("sidebar", WidgetKind::Text, None).unwrap_err();
        assert!(err.0.contains("limit"));
    }

    #[test]
    fn move_widget_reorders_within_a_section() {
        let mut doc = LayoutDocument::default();
        doc.add_widget("sidebar", WidgetKind::Text, None).unwrap();
        // Sidebar: BlogSearch1, Label1, Text1. Drag Text1 to the top.
        doc.move_widget("Text1", "sidebar", 0).unwrap();
        let ids: Vec<&str> = doc
            .find_section("sidebar")
            .unwrap()
            .widgets
            .iter()
            .map(|w| w.id.as_str())
            .collect();
        assert_eq!(ids, vec!["Text1", "BlogSearch1", "Label1"]);
    }

    #[test]
    fn move_widget_across_sections() {
        let mut doc = LayoutDocument::default();
        doc.move_widget("Label1", "footer", 0).unwrap();
        assert!(doc.find_section("sidebar").unwrap().find_widget("Label1").is_none());
        assert!(doc.find_section("footer").unwrap().find_widget("Label1").is_some());
    }

    #[test]
    fn locked_widget_cannot_leave_its_section_or_be_removed() {
        let mut doc = LayoutDocument::default();
        assert!(doc.move_widget("Blog1", "sidebar", 0).is_err());
        assert!(doc.remove_widget("Blog1").is_err());
        assert!(doc.remove_section("main").is_err());
    }

    #[test]
    fn remove_widget_drops_it() {
        let mut doc = LayoutDocument::default();
        let removed = doc.remove_widget("Label1").unwrap();
        assert_eq!(removed.id, "Label1");
        assert!(doc.validate().is_empty());
    }

    #[test]
    fn configure_widget_only_accepts_known_settings() {
        let mut doc = LayoutDocument::default();
        doc.configure_widget("Label1", Some("Topics"), &json!({"display": "cloud", "showCounts": true}))
            .unwrap();
        let label = doc.find_section("sidebar").unwrap().find_widget("Label1").unwrap();
        assert_eq!(label.title, "Topics");
        assert_eq!(label.settings["display"], "cloud");
        let err = doc
            .configure_widget("Label1", None, &json!({"nope": 1}))
            .unwrap_err();
        assert!(err.0.contains("\"nope\""));
    }

    #[test]
    fn sections_can_be_added_renamed_and_removed() {
        let mut doc = LayoutDocument::default();
        doc.add_section("extra", "Extra").unwrap();
        assert!(doc.add_section("extra", "Again").is_err());
        doc.rename_section("extra", "More stuff").unwrap();
        assert_eq!(doc.find_section("extra").unwrap().name, "More stuff");
        doc.remove_section("extra").unwrap();
        assert!(doc.find_section("extra").is_none());
    }

    #[test]
    fn validate_catches_a_missing_blog_widget_and_duplicate_ids() {
        let mut doc = LayoutDocument::default();
        let mut broken = doc.clone();
        broken.sections[1].widgets.clear();
        assert!(broken.validate().iter().any(|p| p.contains("no blog posts widget")));
        let mut dup = doc.clone();
        let copy = dup.sections[2].widgets[0].clone();
        dup.sections[3].widgets.push(copy);
        assert!(dup.validate().iter().any(|p| p.contains("unique")));
        let _ = &mut doc;
    }

    #[test]
    fn json_round_trips() {
        let doc = LayoutDocument::default();
        let json = doc.to_json();
        let back = LayoutDocument::from_json(&json).expect("parse");
        assert_eq!(back, doc);
        assert!(LayoutDocument::from_json("not json").is_none());
    }

    #[test]
    fn every_widget_kind_has_a_label_and_description() {
        for kind in widget_catalog() {
            assert!(!kind.label().is_empty(), "{kind:?}");
            assert!(!kind.description().is_empty(), "{kind:?}");
            assert!(!settings_for(kind).is_empty() || kind == WidgetKind::Search || kind == WidgetKind::Stats || kind == WidgetKind::BloggerRaw);
        }
    }
}
