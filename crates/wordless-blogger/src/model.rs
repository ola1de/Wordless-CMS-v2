//! The parsed shape of a Blogger (Blogspot) template.
//!
//! A Blogger template is one XML file. Its structure, as Blogger
//! itself documents it:
//!
//! ```xml
//! <?xml version="1.0" encoding="UTF-8" ?>
//! <!DOCTYPE html>
//! <html b:version="2" b:layoutsVersion="3" b:defaultwidgetversion="2"
//!       b:responsive="true" xmlns:b="…" xmlns:data="…" xmlns:expr="…">
//!   <head>
//!     <b:skin><![CDATA[ /* CSS with <Variable> definitions */ ]]></b:skin>
//!     <b:template-skin><![CDATA[ /* conditional CSS */ ]]></b:template-skin>
//!     <b:defaultmarkups>…</b:defaultmarkups>
//!   </head>
//!   <body>
//!     <b:section id="main" class="main" name="Main" showaddelement="yes">
//!       <b:widget id="Blog1" type="Blog" locked="true" title="Blog Posts" />
//!     </b:section>
//!   </body>
//! </html>
//! ```
//!
//! Sections hold widgets only — never raw HTML. Widgets carry
//! `<b:widget-settings>` (named settings) and `<b:includable>`
//! blocks (the widget's rendering code, in Blogger's template
//! language). The template language (`b:if`, `b:loop`, `data:…`,
//! `expr:…`) is inventoried here but never executed: WORDLESS does
//! not run Blogger expressions, and the import report says so
//! (see `docs/v3/09-blogger-compatibility.md` §5).

use serde::{Deserialize, Serialize};

/// One `<Variable>` definition from inside `b:skin`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BloggerVariable {
    pub name: String,
    /// `color` | `font` | `length` | … — as declared.
    #[serde(default)]
    pub variable_type: String,
    #[serde(default)]
    pub description: String,
    /// The declared default value.
    #[serde(default)]
    pub default: String,
    /// The value in use (`value` attribute when present, else the
    /// default).
    pub value: String,
}

/// One `<b:widget>` inside a section.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BloggerWidget {
    /// e.g. `Label1`. Unique across the template.
    pub id: String,
    /// e.g. `Label`, `Blog`, `AdSense`.
    #[serde(rename = "type")]
    pub widget_type: String,
    #[serde(default)]
    pub title: String,
    /// Blogger locked this widget: the Layout editor cannot move or
    /// remove it.
    #[serde(default)]
    pub locked: bool,
    /// `yes` | `no` | `default` | `only` — whether it shows on
    /// mobile. `None` means Blogger's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mobile: Option<String>,
    /// `all` | `archive` | `main` | `item` — which pages it shows
    /// on. `None` means all pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_type: Option<String>,
    /// `false` hides the widget on the live blog.
    #[serde(default = "default_true")]
    pub visible: bool,
    /// Named settings from `<b:widget-settings>`, in file order.
    #[serde(default)]
    pub settings: Vec<(String, String)>,
    /// The ids of this widget's `<b:includable>` blocks.
    #[serde(default)]
    pub includables: Vec<String>,
    /// The widget's XML exactly as it appeared in the file, for
    /// passthrough widgets that export back unchanged.
    pub raw_xml: String,
}

fn default_true() -> bool {
    true
}

impl BloggerWidget {
    /// One named setting, or `""` when absent.
    pub fn setting(&self, name: &str) -> &str {
        self.settings
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .unwrap_or("")
    }
}

/// One `<b:section>` in the body.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BloggerSection {
    /// e.g. `sidebar`. Unique across the template.
    pub id: String,
    /// The display name from `name`, or the id when absent.
    pub name: String,
    /// The `class` attribute, if any (`main`, `sidebar`, `header`,
    /// `footer`, `navbar` — Blogger uses these to move widgets to
    /// the right place when the owner switches themes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    /// `maxwidgets` — how many widgets the section may hold.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_widgets: Option<usize>,
    /// `showaddelement` — whether the Layout editor offers "add a
    /// gadget" here.
    #[serde(default = "default_true")]
    pub show_add_element: bool,
    pub widgets: Vec<BloggerWidget>,
}

/// A parsed Blogger template.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BloggerTheme {
    /// `b:version` from the `<html>` tag (`"2"` on current
    /// templates; `"1"` on old ones).
    #[serde(default)]
    pub blogger_version: String,
    /// `b:layoutsVersion` (`"3"` on current templates).
    #[serde(default)]
    pub layouts_version: String,
    /// `b:defaultwidgetversion` (`"2"` on current templates).
    #[serde(default)]
    pub default_widget_version: String,
    /// `b:responsive` (`"true"` on current templates).
    #[serde(default)]
    pub responsive: bool,
    /// The raw CSS inside `<b:skin>`, including its `<Variable>`
    /// definitions.
    #[serde(default)]
    pub skin_css: String,
    /// The `<Variable>` definitions found in the skin, in file order.
    #[serde(default)]
    pub variables: Vec<BloggerVariable>,
    /// The raw CSS inside `<b:template-skin>`, if any (conditional
    /// CSS Blogger adds for its own layout modes).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template_skin_css: Option<String>,
    /// Sections in file order, with their widgets.
    #[serde(default)]
    pub sections: Vec<BloggerSection>,
    /// The ids of every `<b:includable>` in the template (widget
    /// includables plus `<b:defaultmarkups>`), in file order.
    #[serde(default)]
    pub includable_ids: Vec<String>,
    /// Blogger template-language expressions found in the markup,
    /// as samples (at most 20): `b:if` conditions, `b:loop` values,
    /// `data:` / `expr:` references. These are inventoried, never
    /// executed — see the module docs.
    #[serde(default)]
    pub expression_samples: Vec<String>,
    /// How many template-language expressions were found in total
    /// (the samples above are capped at 20).
    #[serde(default)]
    pub expression_count: usize,
    /// The `<title>` text of the template's head, if any — or the
    /// `og:title` meta content when the template has no usable
    /// `<title>` (see `parse.rs`: real templates often carry only a
    /// dynamic `<data:blog.pageTitle/>` title or a conditional
    /// "Page not found" branch, while the blog's own title sits in
    /// its `og:title` meta tag).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head_title: Option<String>,
    /// True when `head_title` came from the `og:title` meta tag
    /// rather than a `<title>` element.
    #[serde(default)]
    pub title_from_og_title: bool,
}

impl BloggerTheme {
    /// Every widget in the template, in section order.
    pub fn all_widgets(&self) -> Vec<&BloggerWidget> {
        self.sections
            .iter()
            .flat_map(|s| s.widgets.iter())
            .collect()
    }

    /// The Blog widget (the post list), if the template has one.
    pub fn blog_widget(&self) -> Option<&BloggerWidget> {
        self.all_widgets().into_iter().find(|w| w.widget_type == "Blog")
    }

    /// One variable by name.
    pub fn variable(&self, name: &str) -> Option<&BloggerVariable> {
        self.variables.iter().find(|v| v.name == name)
    }
}

/// How far a Blogger gadget got when mapped to WORDLESS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MappingStatus {
    /// Works the same on WORDLESS as on Blogger.
    Supported,
    /// Works, but something is lost or different — the report names
    /// what.
    Partial,
    /// No WORDLESS feature behind it: it renders as an empty slot or
    /// a short note, and its settings are kept so export restores it.
    Placeholder,
    /// No WORDLESS equivalent at all: kept verbatim as a
    /// `blogger-raw` widget, renders nothing, exports back unchanged.
    Passthrough,
}

impl MappingStatus {
    pub fn name(self) -> &'static str {
        match self {
            MappingStatus::Supported => "supported",
            MappingStatus::Partial => "partial",
            MappingStatus::Placeholder => "placeholder",
            MappingStatus::Passthrough => "passthrough",
        }
    }

    /// Plain words for the import report.
    pub fn label(self) -> &'static str {
        match self {
            MappingStatus::Supported => "Works the same",
            MappingStatus::Partial => "Works with a difference",
            MappingStatus::Placeholder => "Kept as an empty slot",
            MappingStatus::Passthrough => "Kept as-is, shows nothing",
        }
    }
}
