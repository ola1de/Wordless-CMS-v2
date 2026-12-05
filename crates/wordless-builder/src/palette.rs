//! P11 Visual Builder — palette data.
//!
//! The palette IS the library, not a copy: the icon list and element
//! export list come from the generated `palette_data` (derived from
//! `admin/src/components/icons.tsx` and `elements.tsx` by
//! `scripts/gen-builder-palette.mjs`); the widget/element definitions
//! below reference those same sources. `scripts/check-builder-palette.mjs`
//! fails when any list drifts from the TS sources.

use serde_json::{json, Value};
use std::collections::HashSet;

pub use crate::palette_data::{BUILDER_ICONS, ELEMENT_EXPORTS};

/// One editable setting of a widget/element, rendered by the admin
/// settings panel from this schema (no per-widget UI code).
pub struct FieldDef {
    /// Settings key, dotted for nested objects (`image.url`).
    pub key: &'static str,
    pub label: &'static str,
    /// `text` | `textarea` | `url` | `media` (media-library picker,
    /// stores a URL) | `color` | `number` | `checkbox` | `select` |
    /// `list-text` (one string per line) | `list-object` (rows of
    /// `options` keys) | `rows` (one row per line, cells split on `|`).
    pub kind: &'static str,
    /// `select` values, or `list-object` object keys.
    pub options: &'static [&'static str],
    pub placeholder: &'static str,
}

const fn f(
    key: &'static str,
    label: &'static str,
    kind: &'static str,
    options: &'static [&'static str],
    placeholder: &'static str,
) -> FieldDef {
    FieldDef {
        key,
        label,
        kind,
        options,
        placeholder,
    }
}

/// The Style tab, shared by every widget: typography, colour,
/// spacing, border/shadow and hover. Keys live under `style.*`, so
/// the renderer can read them without knowing the widget type. An
/// empty value means "inherit" — the renderer only emits what the
/// author actually set.
pub const STYLE_FIELDS: &[FieldDef] = &[
    f("style.color", "Text colour", "color", &[], ""),
    f("style.background", "Background colour", "color", &[], ""),
    f("style.font_size", "Font size (px)", "number", &[], ""),
    f(
        "style.font_weight",
        "Font weight",
        "select",
        &["", "400", "500", "600", "700"],
        "",
    ),
    f("style.margin_top", "Margin top (px)", "number", &[], ""),
    f("style.margin_bottom", "Margin bottom (px)", "number", &[], ""),
    f("style.padding", "Padding (px)", "number", &[], ""),
    f("style.border_radius", "Corner radius (px)", "number", &[], ""),
    f("style.border_width", "Border width (px)", "number", &[], ""),
    f("style.border_color", "Border colour", "color", &[], ""),
    f(
        "style.box_shadow",
        "Shadow",
        "select",
        &["none", "small", "medium", "large"],
        "",
    ),
    f("style.hover_color", "Hover text colour", "color", &[], ""),
    f(
        "style.hover_background",
        "Hover background colour",
        "color",
        &[],
        "",
    ),
];

/// The Responsive tab, shared by every widget: per-device font size,
/// alignment and visibility. Keys live under
/// `responsive.{tablet,phone}.*`; desktop is the base (the Content
/// and Style tabs). An empty value means "same as desktop".
pub const RESPONSIVE_FIELDS: &[FieldDef] = &[
    f(
        "responsive.tablet.font_size",
        "Tablet font size (px)",
        "number",
        &[],
        "",
    ),
    f(
        "responsive.tablet.align",
        "Tablet alignment",
        "select",
        &["", "left", "center", "right"],
        "",
    ),
    f("responsive.tablet.hide", "Hide on tablet", "checkbox", &[], ""),
    f(
        "responsive.phone.font_size",
        "Phone font size (px)",
        "number",
        &[],
        "",
    ),
    f(
        "responsive.phone.align",
        "Phone alignment",
        "select",
        &["", "left", "center", "right"],
        "",
    ),
    f("responsive.phone.hide", "Hide on phone", "checkbox", &[], ""),
];

fn fields_json(fields: &[FieldDef]) -> Value {
    Value::Array(
        fields
            .iter()
            .map(|f| {
                json!({
                    "key": f.key,
                    "label": f.label,
                    "kind": f.kind,
                    "options": f.options,
                    "placeholder": f.placeholder,
                })
            })
            .collect(),
    )
}

/// One palette entry: a widget or element the builder can drop onto
/// the canvas.
pub struct PaletteItem {
    /// The `widgetType` stored in the layout JSON.
    pub widget_type: &'static str,
    pub label: &'static str,
    /// An icon from the library (an `IconName` in `icons.tsx`).
    pub icon: &'static str,
    pub description: &'static str,
    /// The admin export this entry comes from (`elements.tsx`), or
    /// `""` for a core Elementor widget (no admin export).
    pub source_export: &'static str,
    pub fields: &'static [FieldDef],
}

/// The 30 core Elementor widgets the P11 renderer supports: the
/// original ten, the Ads agent's `ad`, and the P11 parity expansion
/// (icon-box … menu-anchor) plus the Wordless-native `poll`.
pub const CORE_WIDGETS: &[PaletteItem] = &[
    PaletteItem {
        widget_type: "heading",
        label: "Heading",
        icon: "typeHeading",
        description: "A title line, H1 to H6.",
        source_export: "",
        fields: &[
            f("title", "Title", "text", &[], "Welcome to Wordless"),
            f(
                "header_size",
                "Size",
                "select",
                &["h1", "h2", "h3", "h4", "h5", "h6"],
                "",
            ),
            f("align", "Alignment", "select", &["left", "center", "right"], ""),
        ],
    },
    PaletteItem {
        widget_type: "text-editor",
        label: "Text",
        icon: "fileText",
        description: "A paragraph of formatted text.",
        source_export: "",
        fields: &[f("editor", "Text", "textarea", &[], "Write something…")],
    },
    PaletteItem {
        widget_type: "image",
        label: "Image",
        icon: "image",
        description: "A picture, optionally linked and captioned.",
        source_export: "",
        fields: &[
            f("image.url", "Image", "media", &[], "https://…"),
            f("image.alt", "Alt text", "text", &[], "What the image shows"),
            f("caption", "Caption", "text", &[], ""),
            f("link.url", "Link URL", "url", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "button",
        label: "Button",
        icon: "link",
        description: "A call-to-action button or link.",
        source_export: "Button",
        fields: &[
            f("text", "Button text", "text", &[], "Get started"),
            f("link.url", "Link URL", "url", &[], "https://…"),
            f("align", "Alignment", "select", &["left", "center", "right"], ""),
        ],
    },
    PaletteItem {
        widget_type: "spacer",
        label: "Spacer",
        icon: "layers",
        description: "Empty vertical space.",
        source_export: "",
        fields: &[f("space.size", "Height (px)", "number", &[], "50")],
    },
    PaletteItem {
        widget_type: "divider",
        label: "Divider",
        icon: "layout",
        description: "A horizontal rule between sections.",
        source_export: "",
        fields: &[],
    },
    PaletteItem {
        widget_type: "video",
        label: "Video",
        icon: "video",
        description: "An embedded YouTube, Vimeo, Dailymotion or hosted video.",
        source_export: "",
        fields: &[
            f(
                "video_type",
                "Source",
                "select",
                &["youtube", "vimeo", "dailymotion", "hosted"],
                "",
            ),
            f("youtube_url", "YouTube URL", "url", &[], "https://www.youtube.com/watch?v=…"),
            f("vimeo_url", "Vimeo URL", "url", &[], ""),
            f("external_url", "Hosted video URL", "url", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "icon-list",
        label: "Icon List",
        icon: "list",
        description: "A list of items, each with an icon.",
        source_export: "",
        fields: &[f(
            "icon_list",
            "Items",
            "list-object",
            &["icon", "text"],
            "One item per row: icon name, then text",
        )],
    },
    PaletteItem {
        widget_type: "image-box",
        label: "Image Box",
        icon: "image",
        description: "An image with a title and description.",
        source_export: "",
        fields: &[
            f("image.url", "Image", "media", &[], "https://…"),
            f("image.alt", "Alt text", "text", &[], ""),
            f("title_text", "Title", "text", &[], ""),
            f("description_text", "Description", "textarea", &[], ""),
            f("link.url", "Link URL", "url", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "google-maps",
        label: "Map",
        icon: "globe",
        description: "An embedded Google map for an address.",
        source_export: "",
        fields: &[
            f("address", "Address", "text", &[], "Lagos, Nigeria"),
            f("zoom.size", "Zoom (1–21)", "number", &[], "12"),
            f("height.size", "Height (px)", "number", &[], "400"),
        ],
    },
    // Ads (docs/v3/10-ads-contract.md §4): the first-class `ad`
    // gadget — the same stable type the Layout editor hosts and the
    // Blogger AdSense import maps to. Pick a saved ad unit, or fill
    // in a network and slot here. The renderer (wordless-elementor)
    // renders it as a labelled, reserved-space slot; tracking
    // networks activate client-side after consent.
    PaletteItem {
        widget_type: "ad",
        label: "Ad",
        icon: "priceTag",
        description: "An ad slot: a saved ad unit, or a network and slot filled in here.",
        source_export: "",
        fields: &[
            f("unit_id", "Saved ad unit (optional)", "text", &[], "e.g. 12"),
            f(
                "network",
                "Network",
                "select",
                &[
                    "adsense", "medianet", "ezoic", "adsterra", "propeller", "generic",
                    "house",
                ],
                "",
            ),
            f("slot", "Ad slot / unit ID", "text", &[], "AdSense slot, Media.net unit ID, zone ID…"),
            f(
                "format",
                "Format",
                "select",
                &["responsive", "in-article", "in-feed", "fixed"],
                "",
            ),
            f(
                "placement",
                "Placement",
                "select",
                &[
                    "header", "sidebar", "footer", "in-content", "in-feed", "sticky",
                    "floating",
                ],
                "",
            ),
            f("width", "Width (px, fixed size only)", "number", &[], "300"),
            f("height", "Height (px, fixed size only)", "number", &[], "250"),
            f("layout_key", "In-feed layout key (optional)", "text", &[], ""),
            f("custom_code", "Pasted ad code (other networks only)", "textarea", &[], "Paste the network's ad code here"),
            f("script_url", "Script URL (Adsterra / PropellerAds / Ezoic)", "url", &[], "https://…"),
            f("house_image_url", "House ad image URL", "url", &[], "https://…"),
            f("house_link_url", "House ad link", "url", &[], "https://…"),
            f("house_alt", "House ad alt text", "text", &[], "What the banner shows"),
        ],
    },
    // P11 parity expansion — Elementor free widgets, in the order
    // the audit listed them, then the Wordless-native `poll`.
    PaletteItem {
        widget_type: "icon-box",
        label: "Icon Box",
        icon: "award",
        description: "An icon with a title and a short description.",
        source_export: "",
        fields: &[
            f("icon", "Icon name", "text", &[], "star"),
            f("title_text", "Title", "text", &[], ""),
            f("description_text", "Description", "textarea", &[], ""),
            f("link.url", "Link URL", "url", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "accordion",
        label: "Accordion",
        icon: "chevronDown",
        description: "Collapsible panels — the first one starts open.",
        source_export: "",
        fields: &[f(
            "items",
            "Items",
            "list-object",
            &["title", "content"],
            "One item per row: title, then content",
        )],
    },
    PaletteItem {
        widget_type: "toggle",
        label: "Toggle",
        icon: "chevronRight",
        description: "FAQ-style collapsible items, each independent.",
        source_export: "",
        fields: &[f(
            "items",
            "Items",
            "list-object",
            &["title", "content"],
            "One item per row: title, then content",
        )],
    },
    PaletteItem {
        widget_type: "testimonial",
        label: "Testimonial",
        icon: "quote",
        description: "A quote with a name, role, photo and star rating.",
        source_export: "",
        fields: &[
            f("image.url", "Photo", "media", &[], "https://…"),
            f("image.alt", "Photo alt text", "text", &[], ""),
            f("name", "Name", "text", &[], ""),
            f("title", "Role or title", "text", &[], ""),
            f("content", "Quote", "textarea", &[], ""),
            f("rating", "Rating (0–5)", "number", &[], "5"),
        ],
    },
    PaletteItem {
        widget_type: "counter",
        label: "Counter",
        icon: "chart",
        description: "A big number with a label — readers, sales, years.",
        source_export: "",
        fields: &[
            f("number", "Number", "text", &[], "1,204"),
            f("prefix", "Prefix", "text", &[], ""),
            f("suffix", "Suffix", "text", &[], "+"),
            f("label", "Label", "text", &[], "Readers"),
        ],
    },
    PaletteItem {
        widget_type: "social-icons",
        label: "Social Icons",
        icon: "share",
        description: "Links to the site's social profiles.",
        source_export: "",
        fields: &[f(
            "icons",
            "Profiles",
            "list-object",
            &["network", "url"],
            "One profile per row: network (facebook, x, instagram…), then URL",
        )],
    },
    PaletteItem {
        widget_type: "icon",
        label: "Icon",
        icon: "sparkles",
        description: "A single icon, optionally linked.",
        source_export: "",
        fields: &[
            f("icon", "Icon name", "text", &[], "star"),
            f("link.url", "Link URL", "url", &[], ""),
            f("align", "Alignment", "select", &["left", "center", "right"], ""),
        ],
    },
    PaletteItem {
        widget_type: "image-gallery",
        label: "Image Gallery",
        icon: "image",
        description: "A grid of photos with captions.",
        source_export: "",
        fields: &[
            f(
                "images",
                "Images",
                "list-object",
                &["url", "alt", "caption"],
                "One image per row: URL, alt text, caption",
            ),
            f("columns", "Columns (1–6)", "number", &[], "3"),
        ],
    },
    PaletteItem {
        widget_type: "image-carousel",
        label: "Image Carousel",
        icon: "film",
        description: "Photos in a sliding row.",
        source_export: "",
        fields: &[
            f(
                "images",
                "Images",
                "list-object",
                &["url", "alt", "caption"],
                "One image per row: URL, alt text, caption",
            ),
            f("autoplay", "Autoplay", "checkbox", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "star-rating",
        label: "Star Rating",
        icon: "star",
        description: "Five stars, filled to the rating.",
        source_export: "",
        fields: &[f("rating", "Rating (0–5)", "number", &[], "4")],
    },
    PaletteItem {
        widget_type: "html",
        label: "HTML",
        icon: "code",
        description: "Raw HTML, cleaned before it reaches the page.",
        source_export: "",
        fields: &[f("html", "HTML", "textarea", &[], "<p>…</p>")],
    },
    PaletteItem {
        widget_type: "call-to-action",
        label: "Call to Action",
        icon: "target",
        description: "A boxed prompt: image, title, text, button.",
        source_export: "",
        fields: &[
            f("image.url", "Image", "media", &[], "https://…"),
            f("image.alt", "Alt text", "text", &[], ""),
            f("title", "Title", "text", &[], ""),
            f("description", "Description", "textarea", &[], ""),
            f("button_text", "Button text", "text", &[], "Get started"),
            f("link.url", "Link URL", "url", &[], "https://…"),
        ],
    },
    PaletteItem {
        widget_type: "form",
        label: "Form",
        icon: "pen",
        description: "A short form. Fields render; submission handling is plugin work.",
        source_export: "",
        fields: &[
            f(
                "fields",
                "Fields",
                "list-object",
                &["label", "type", "placeholder", "required"],
                "One field per row: label, type (text/email/tel/number/textarea), placeholder, required",
            ),
            f("button_text", "Button text", "text", &[], "Send"),
        ],
    },
    PaletteItem {
        widget_type: "posts",
        label: "Post Grid",
        icon: "posts",
        description: "A grid of hand-picked posts. A live feed is plugin work.",
        source_export: "",
        fields: &[
            f(
                "posts",
                "Posts",
                "list-object",
                &["title", "excerpt", "url", "image"],
                "One post per row: title, excerpt, URL, image URL",
            ),
            f("columns", "Columns (1–6)", "number", &[], "3"),
        ],
    },
    PaletteItem {
        widget_type: "slides",
        label: "Slides",
        icon: "play",
        description: "A slider: image, title and text per slide.",
        source_export: "",
        fields: &[f(
            "slides",
            "Slides",
            "list-object",
            &["image", "title", "text"],
            "One slide per row: image URL, title, text",
        )],
    },
    PaletteItem {
        widget_type: "price-table",
        label: "Price Table",
        icon: "priceTag",
        description: "One pricing plan: price, features, button.",
        source_export: "",
        fields: &[
            f("title", "Plan name", "text", &[], "Starter"),
            f("price", "Price", "text", &[], "5000"),
            f("currency", "Currency", "text", &[], "₦"),
            f("period", "Period", "text", &[], "/month"),
            f("features", "Features", "list-text", &[], "One feature per line"),
            f("button_text", "Button text", "text", &[], "Choose"),
            f("link.url", "Link URL", "url", &[], ""),
            f("featured", "Featured plan", "checkbox", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "countdown",
        label: "Countdown",
        icon: "timer",
        description: "Counts down to a date. The live tick is client-side.",
        source_export: "",
        fields: &[
            f("target_date", "Target date", "text", &[], "2026-12-25"),
            f("label", "Label", "text", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "menu-anchor",
        label: "Menu Anchor",
        icon: "link",
        description: "An anchor a menu link can jump to.",
        source_export: "",
        fields: &[f("anchor", "Anchor", "text", &[], "pricing")],
    },
    PaletteItem {
        widget_type: "poll",
        label: "Poll",
        icon: "clipboardCheck",
        description: "A poll by id. The Polls plugin fills it in; without it, a plain note shows.",
        source_export: "",
        fields: &[f("pollId", "Poll ID", "text", &[], "")],
    },
];

/// The 26 shared admin elements, one palette entry per export in
/// `elements.tsx` — the full library, not a subset. Several exports
/// share one node type (Badge/Tag, Avatar/AvatarStack,
/// Toast/ToastProvider/useToast, Progress/ProgressRange,
/// CommandPalette/useCommandPaletteHotkey); each entry still appears
/// under its own name so the palette covers every export.
pub const ELEMENT_ITEMS: &[PaletteItem] = &[
    PaletteItem {
        widget_type: "button",
        label: "Button",
        icon: "link",
        description: "The shared Button element.",
        source_export: "Button",
        fields: &[
            f("text", "Button text", "text", &[], "Get started"),
            f("link.url", "Link URL", "url", &[], "https://…"),
            f("align", "Alignment", "select", &["left", "center", "right"], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-input",
        label: "Input",
        icon: "pen",
        description: "A text field with a label.",
        source_export: "Input",
        fields: &[
            f("label", "Label", "text", &[], "Your name"),
            f("placeholder", "Placeholder", "text", &[], ""),
            f(
                "inputType",
                "Type",
                "select",
                &["text", "email", "tel", "number"],
                "",
            ),
            f("required", "Required", "checkbox", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-select",
        label: "Select",
        icon: "chevronDown",
        description: "A dropdown with options.",
        source_export: "Select",
        fields: &[
            f("label", "Label", "text", &[], "Pick one"),
            f(
                "options",
                "Options",
                "list-object",
                &["label", "value"],
                "One option per row: label, then value",
            ),
            f("required", "Required", "checkbox", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-toggle",
        label: "Toggle",
        icon: "check",
        description: "An on/off checkbox with a label.",
        source_export: "Toggle",
        fields: &[
            f("label", "Label", "text", &[], "Subscribe"),
            f("checked", "Checked", "checkbox", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-tabs",
        label: "Tabs",
        icon: "layers",
        description: "Tabbed panels; the first tab shows on the page.",
        source_export: "Tabs",
        fields: &[f(
            "tabs",
            "Tabs",
            "list-object",
            &["title", "content"],
            "One tab per row: title, then content",
        )],
    },
    PaletteItem {
        widget_type: "wordless-modal",
        label: "Modal",
        icon: "external",
        description: "A button that opens a dialog panel.",
        source_export: "Modal",
        fields: &[
            f("buttonText", "Button text", "text", &[], "Open"),
            f("title", "Dialog title", "text", &[], ""),
            f("content", "Dialog content", "textarea", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-drawer",
        label: "Drawer",
        icon: "menu",
        description: "A button that opens a side panel.",
        source_export: "Drawer",
        fields: &[
            f("buttonText", "Button text", "text", &[], "Open panel"),
            f("title", "Panel title", "text", &[], ""),
            f("content", "Panel content", "textarea", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-toast",
        label: "Toast",
        icon: "bell",
        description: "A short status notice.",
        source_export: "Toast",
        fields: &[
            f("message", "Message", "text", &[], "Saved."),
            f("tone", "Tone", "select", &["info", "ok", "warn", "err"], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-toast",
        label: "Toast Provider",
        icon: "bell",
        description: "The toast host — inserts a toast notice.",
        source_export: "ToastProvider",
        fields: &[
            f("message", "Message", "text", &[], "Saved."),
            f("tone", "Tone", "select", &["info", "ok", "warn", "err"], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-toast",
        label: "useToast",
        icon: "bell",
        description: "The toast hook — inserts a toast notice.",
        source_export: "useToast",
        fields: &[
            f("message", "Message", "text", &[], "Saved."),
            f("tone", "Tone", "select", &["info", "ok", "warn", "err"], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-table",
        label: "Table",
        icon: "table",
        description: "A data table with headers and rows.",
        source_export: "Table",
        fields: &[
            f("headers", "Headers", "list-text", &[], "One header per line"),
            f("rows", "Rows", "rows", &[], "One row per line, cells separated by |"),
        ],
    },
    PaletteItem {
        widget_type: "wordless-badge",
        label: "Badge",
        icon: "star",
        description: "A small coloured label.",
        source_export: "Badge",
        fields: &[
            f("text", "Text", "text", &[], "New"),
            f(
                "tone",
                "Tone",
                "select",
                &["teal", "amber", "red", "blue", "grey"],
                "",
            ),
        ],
    },
    PaletteItem {
        widget_type: "wordless-badge",
        label: "Tag",
        icon: "priceTag",
        description: "A pill tag — the same badge element.",
        source_export: "Tag",
        fields: &[
            f("text", "Text", "text", &[], "New"),
            f(
                "tone",
                "Tone",
                "select",
                &["teal", "amber", "red", "blue", "grey"],
                "",
            ),
        ],
    },
    PaletteItem {
        widget_type: "wordless-avatar",
        label: "Avatar",
        icon: "user",
        description: "A person's initials in a circle, with a name.",
        source_export: "Avatar",
        fields: &[
            f("name", "Name", "text", &[], "Ada Lovelace"),
            f("subtitle", "Subtitle", "text", &[], "Author"),
        ],
    },
    PaletteItem {
        widget_type: "wordless-avatar",
        label: "Avatar Stack",
        icon: "users",
        description: "Overlapping avatars — inserts one avatar.",
        source_export: "AvatarStack",
        fields: &[
            f("name", "Name", "text", &[], "Ada Lovelace"),
            f("subtitle", "Subtitle", "text", &[], "Author"),
        ],
    },
    PaletteItem {
        widget_type: "wordless-breadcrumbs",
        label: "Breadcrumbs",
        icon: "chevronRight",
        description: "A trail of links back to the home page.",
        source_export: "Breadcrumbs",
        fields: &[f(
            "items",
            "Crumbs",
            "list-object",
            &["label", "href"],
            "One crumb per row: label, then link URL",
        )],
    },
    PaletteItem {
        widget_type: "wordless-stepper",
        label: "Stepper",
        icon: "clipboardCheck",
        description: "A sequence of steps, each done, current or todo.",
        source_export: "Stepper",
        fields: &[f(
            "steps",
            "Steps",
            "list-object",
            &["label", "state"],
            "One step per row: label, then done/current/todo",
        )],
    },
    PaletteItem {
        widget_type: "wordless-empty-state",
        label: "Empty State",
        icon: "info",
        description: "A friendly 'nothing here yet' block.",
        source_export: "EmptyState",
        fields: &[
            f("title", "Title", "text", &[], "Nothing here yet"),
            f("text", "Text", "textarea", &[], ""),
            f("buttonText", "Button text", "text", &[], ""),
            f("buttonLink.url", "Button link", "url", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-skeleton",
        label: "Skeleton",
        icon: "layers",
        description: "Loading placeholder bars.",
        source_export: "Skeleton",
        fields: &[f("lines", "Lines (1–8)", "number", &[], "3")],
    },
    PaletteItem {
        widget_type: "wordless-progress",
        label: "Progress",
        icon: "chart",
        description: "A progress bar with a label.",
        source_export: "Progress",
        fields: &[
            f("label", "Label", "text", &[], "Uploading"),
            f("value", "Value (0–100)", "number", &[], "50"),
        ],
    },
    PaletteItem {
        widget_type: "wordless-progress",
        label: "Progress Range",
        icon: "chart",
        description: "A progress bar with a range — same element.",
        source_export: "ProgressRange",
        fields: &[
            f("label", "Label", "text", &[], "Uploading"),
            f("value", "Value (0–100)", "number", &[], "50"),
        ],
    },
    PaletteItem {
        widget_type: "wordless-search",
        label: "Command Palette",
        icon: "search",
        description: "A search box — the command palette's visual form.",
        source_export: "CommandPalette",
        fields: &[f("placeholder", "Placeholder", "text", &[], "Search…")],
    },
    PaletteItem {
        widget_type: "wordless-search",
        label: "useCommandPaletteHotkey",
        icon: "search",
        description: "The palette hotkey — inserts a search box.",
        source_export: "useCommandPaletteHotkey",
        fields: &[f("placeholder", "Placeholder", "text", &[], "Search…")],
    },
    PaletteItem {
        widget_type: "wordless-card",
        label: "Card",
        icon: "layout",
        description: "A content card: image, title, text, button.",
        source_export: "Card",
        fields: &[
            f("title", "Title", "text", &[], ""),
            f("text", "Text", "textarea", &[], ""),
            f("image.url", "Image", "media", &[], "https://…"),
            f("image.alt", "Alt text", "text", &[], ""),
            f("buttonText", "Button text", "text", &[], ""),
            f("buttonLink.url", "Button link", "url", &[], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-alert",
        label: "Alert",
        icon: "alert",
        description: "A notice box with a tone.",
        source_export: "Alert",
        fields: &[
            f("title", "Title", "text", &[], ""),
            f("text", "Text", "textarea", &[], ""),
            f("tone", "Tone", "select", &["ok", "warn", "err", "info"], ""),
        ],
    },
    PaletteItem {
        widget_type: "wordless-stat",
        label: "Stat Card",
        icon: "chart",
        description: "A big number with a label.",
        source_export: "StatCard",
        fields: &[
            f("value", "Value", "text", &[], "1,204"),
            f("label", "Label", "text", &[], "Readers"),
        ],
    },
];

/// The responsive preview devices (doc §6.4: review at 1440 / 768 /
/// 360 px — the builder canvas previews at exactly those widths).
pub struct DeviceDef {
    pub id: &'static str,
    pub label: &'static str,
    pub width: u32,
}

pub const BUILDER_DEVICES: &[DeviceDef] = &[
    DeviceDef {
        id: "desktop",
        label: "Desktop",
        width: 1440,
    },
    DeviceDef {
        id: "tablet",
        label: "Tablet",
        width: 768,
    },
    DeviceDef {
        id: "phone",
        label: "Phone",
        width: 360,
    },
];

/// True when `name` is an icon in the library.
pub fn icon_known(name: &str) -> bool {
    BUILDER_ICONS.iter().any(|(n, _)| *n == name)
}

/// True when `widget_type` is a core Elementor widget.
pub fn is_core_widget(widget_type: &str) -> bool {
    CORE_WIDGETS
        .iter()
        .any(|w| w.widget_type == widget_type)
}

/// True when `widget_type` is a builder-native element widget.
pub fn is_element_widget(widget_type: &str) -> bool {
    ELEMENT_ITEMS
        .iter()
        .any(|w| w.widget_type == widget_type)
}

/// The settings schema of one palette item as JSON (what the API
/// returns and the admin settings panel renders from).
pub fn item_json(item: &PaletteItem) -> Value {
    json!({
        "type": item.widget_type,
        "label": item.label,
        "icon": item.icon,
        "description": item.description,
        "sourceExport": item.source_export,
        "fields": fields_json(item.fields),
        // Every widget gets the same Style and Responsive tabs; the
        // admin renders them from these schemas, no per-widget UI.
        "styleFields": fields_json(STYLE_FIELDS),
        "responsiveFields": fields_json(RESPONSIVE_FIELDS),
    })
}

/// Widget types that are admin-UI primitives, not page content:
/// they live in the palette so old layouts still render, but the
/// builder shows them under their own "Admin components" tab.
pub const ADMIN_ELEMENT_TYPES: &[&str] = &[
    "wordless-toast",
    "wordless-skeleton",
    "wordless-search",
    "wordless-breadcrumbs",
    "wordless-stepper",
    "wordless-modal",
    "wordless-drawer",
];

/// The full palette as JSON: core widgets, elements (one entry per
/// admin export), icons with groups, and preview devices. Extension
/// widgets are added by the route (they are gated, not static).
///
/// The served `elements` list is NOT the raw `ELEMENT_ITEMS`: it is
/// de-duplicated by widget type (Tag, Avatar Stack, Progress Range,
/// the second Toast and Command Palette rows, and the Button row that
/// already lives in `widgets` are dropped — 7 repeated rows), and
/// the admin primitives above move to `adminComponents`. The raw
/// list stays intact in `ELEMENT_ITEMS` so the palette check
/// (`scripts/check-builder-palette.mjs`) can still prove every
/// admin export is covered exactly once.
pub fn palette_json() -> Value {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut elements: Vec<Value> = Vec::new();
    let mut admin_components: Vec<Value> = Vec::new();
    for item in ELEMENT_ITEMS {
        if item.widget_type == "button" {
            continue; // already a core widget
        }
        if !seen.insert(item.widget_type) {
            continue; // second row for the same type
        }
        if ADMIN_ELEMENT_TYPES.contains(&item.widget_type) {
            admin_components.push(item_json(item));
        } else {
            elements.push(item_json(item));
        }
    }
    json!({
        "widgets": CORE_WIDGETS.iter().map(item_json).collect::<Vec<_>>(),
        "elements": elements,
        "adminComponents": admin_components,
        "icons": BUILDER_ICONS.iter().map(|(name, group)| json!({
            "name": name,
            "group": group,
        })).collect::<Vec<_>>(),
        "devices": BUILDER_DEVICES.iter().map(|d| json!({
            "id": d.id,
            "label": d.label,
            "width": d.width,
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn palette_covers_every_element_export_exactly_once() {
        let listed: Vec<&str> = ELEMENT_ITEMS
            .iter()
            .map(|i| i.source_export)
            .collect();
        assert_eq!(listed.len(), ELEMENT_EXPORTS.len());
        let mut a: Vec<&str> = listed.clone();
        let mut b: Vec<&str> = ELEMENT_EXPORTS.to_vec();
        a.sort_unstable();
        b.sort_unstable();
        assert_eq!(a, b, "every elements.tsx export must appear exactly once");
    }

    #[test]
    fn palette_icons_are_all_known_and_unique() {
        assert_eq!(BUILDER_ICONS.len(), 104);
        let names: HashSet<&str> = BUILDER_ICONS.iter().map(|(n, _)| *n).collect();
        assert_eq!(names.len(), 104);
        for item in CORE_WIDGETS.iter().chain(ELEMENT_ITEMS.iter()) {
            assert!(
                icon_known(item.icon),
                "palette item {} uses unknown icon {}",
                item.widget_type,
                item.icon
            );
        }
    }

    #[test]
    fn element_widget_types_match_the_renderer() {
        // The renderer's list is the truth for what renders; the
        // palette must not offer a type the renderer drops. (The
        // wordless-elementor dev-dependency exists for this test.)
        for item in ELEMENT_ITEMS {
            let t = item.widget_type;
            assert!(
                wordless_elementor::is_supported_widget(t),
                "palette element {t} is not rendered by wordless-elementor"
            );
        }
        for item in CORE_WIDGETS {
            assert!(
                wordless_elementor::is_supported_widget(item.widget_type),
                "core widget {} is not rendered",
                item.widget_type
            );
        }
        assert_eq!(CORE_WIDGETS.len(), 30);
        assert_eq!(ELEMENT_ITEMS.len(), 26);
    }

    #[test]
    fn palette_json_dedupes_elements_and_moves_admin_primitives() {
        let palette = palette_json();
        let widgets = palette["widgets"].as_array().expect("widgets array");
        let elements = palette["elements"].as_array().expect("elements array");
        let admin = palette["adminComponents"]
            .as_array()
            .expect("adminComponents array");
        assert_eq!(widgets.len(), 30);
        // 26 element rows minus the 7 repeated rows (Button, Tag,
        // Avatar Stack, Progress Range, 2nd/3rd Toast, 2nd Command
        // Palette) = 19 distinct types, split 12 page + 7 admin.
        assert_eq!(elements.len(), 12);
        assert_eq!(admin.len(), 7);
        let types = |items: &[Value]| -> Vec<String> {
            items
                .iter()
                .map(|i| i["type"].as_str().unwrap().to_string())
                .collect()
        };
        let element_types = types(elements);
        let admin_types = types(admin);
        assert_eq!(
            admin_types,
            vec![
                "wordless-modal".to_string(),
                "wordless-drawer".to_string(),
                "wordless-toast".to_string(),
                "wordless-breadcrumbs".to_string(),
                "wordless-stepper".to_string(),
                "wordless-skeleton".to_string(),
                "wordless-search".to_string(),
            ]
        );
        // No type appears twice anywhere in the served palette.
        let mut all = types(widgets);
        all.extend(element_types.iter().cloned());
        all.extend(admin_types.iter().cloned());
        let unique: HashSet<&str> = all.iter().map(String::as_str).collect();
        assert_eq!(all.len(), unique.len(), "duplicate type in palette: {all:?}");
        assert_eq!(all.len(), 30 + 19);
        // Every wordless-* type the renderer knows is served exactly
        // once, in one of the two element lists.
        let mut served: Vec<String> = element_types
            .iter()
            .chain(admin_types.iter())
            .cloned()
            .collect();
        served.sort_unstable();
        let mut rendered: Vec<String> = wordless_elementor::WORDLESS_ELEMENT_WIDGETS
            .iter()
            .map(|s| s.to_string())
            .collect();
        rendered.sort_unstable();
        assert_eq!(served, rendered);
    }

    #[test]
    fn every_palette_item_carries_style_and_responsive_fields() {
        for item in CORE_WIDGETS.iter().chain(ELEMENT_ITEMS.iter()) {
            let json = item_json(item);
            let style = json["styleFields"]
                .as_array()
                .expect("styleFields array");
            let responsive = json["responsiveFields"]
                .as_array()
                .expect("responsiveFields array");
            assert_eq!(style.len(), STYLE_FIELDS.len());
            assert_eq!(responsive.len(), RESPONSIVE_FIELDS.len());
            assert!(style.iter().all(|f| f["key"]
                .as_str()
                .is_some_and(|k| k.starts_with("style."))));
            assert!(responsive.iter().all(|f| f["key"]
                .as_str()
                .is_some_and(|k| k.starts_with("responsive."))));
        }
        assert_eq!(STYLE_FIELDS.len(), 13);
        assert_eq!(RESPONSIVE_FIELDS.len(), 6);
        // Image fields are media pickers, not raw URL inputs.
        for (widget_type, key) in [
            ("image", "image.url"),
            ("image-box", "image.url"),
            ("testimonial", "image.url"),
            ("call-to-action", "image.url"),
        ] {
            let item = CORE_WIDGETS
                .iter()
                .find(|w| w.widget_type == widget_type)
                .unwrap();
            let field = item
                .fields
                .iter()
                .find(|f| f.key == key)
                .unwrap_or_else(|| panic!("{widget_type} needs {key}"));
            assert_eq!(field.kind, "media", "{widget_type} {key} must be a media picker");
        }
    }

    #[test]
    fn poll_entry_matches_the_polls_renderer_key() {
        // The Polls plugin reads `pollId` first (see
        // wordless-elementor's `poll` arm); the schema must use it.
        let poll = CORE_WIDGETS
            .iter()
            .find(|w| w.widget_type == "poll")
            .expect("poll must be a core widget");
        assert!(poll.fields.iter().any(|f| f.key == "pollId"));
        // The Ads agent's `ad` entry is the schema the renderer reads.
        let ad = CORE_WIDGETS
            .iter()
            .find(|w| w.widget_type == "ad")
            .expect("ad must be a core widget");
        assert!(ad.fields.iter().any(|f| f.key == "network"));
        assert!(ad.fields.iter().any(|f| f.key == "slot"));
    }
}
