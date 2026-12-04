//! Writer Studio AI assistant + AI site setup (Kernel 3).
//!
//! Three features, all built on the existing provider abstraction
//! (`crate::providers`) and the existing approvals flow
//! (`crate::service` / `crate::apply`):
//!
//! 1. **Writer assist** — outline, rewrite, SEO suggestions for the
//!    post open in Writer Studio. The output is returned labelled
//!    (`ai_generated: true`, provider + model named) and is never
//!    applied automatically: `propose_draft` turns it into a pending
//!    approval (a `create_post` draft proposal, exactly like the
//!    content-writer agent's), and approving that approval creates
//!    the draft. Nothing here publishes.
//! 2. **AI alt text** — a suggestion for one media item, from its
//!    filename/title. Returned as a suggestion only; the admin
//!    applies it explicitly through the existing
//!    `update_media_alt` endpoint. The model cannot see the image —
//!    the suggestion is built from the file's own metadata, and the
//!    response says so.
//! 3. **AI site setup** — "describe your school/shop/blog" returns a
//!    starter plan (pages, theme choice, plugin set). Nothing is
//!    created until the owner approves the plan; `apply_site_setup`
//!    then creates the pages as **drafts only** (v3 document JSON
//!    built from the plan text), never published.
//!
//! Honest degradation: when the selected provider is not configured,
//! every function fails with `ai_not_configured` (503) naming the
//! provider — except SEO, which still returns its deterministic
//! checks (title length, excerpt, keyword presence: measured from
//! the post, not generated) and says the AI suggestions need a
//! provider. No function ever invents a provider response.

use serde::{Deserialize, Serialize};
use wordless_db::Db;
use wordless_kernel::error::{bad_request, WordlessError};

use crate::env::AiEnv;
use crate::providers::types::{ai_not_configured, CompleteOptions};
use crate::providers::{get_selected_provider_id, resolve_provider};
use crate::service::create_approval;
use crate::types::{CreateAiTaskInput, ProposalActionType, ProposalRisk, ProposedAction};
use crate::{create_task, ApprovalView};

/// The three assist kinds the Writer Studio panel offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WriterAssistKind {
    Outline,
    Rewrite,
    Seo,
}

impl WriterAssistKind {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "outline" => Some(Self::Outline),
            "rewrite" => Some(Self::Rewrite),
            "seo" => Some(Self::Seo),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Outline => "outline",
            Self::Rewrite => "rewrite",
            Self::Seo => "seo",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WriterAssistRequest {
    pub kind: WriterAssistKind,
    pub title: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub focus_keyword: String,
}

/// One deterministic SEO check: measured from the post, never
/// generated. `passed` is a fact about the text, not a score.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SeoCheck {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

/// Labelled AI output. `ai_generated` is always true here — the UI
/// renders the label from it, and the field exists so no caller can
/// mistake this text for human-written copy.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WriterAssistResult {
    pub ai_generated: bool,
    pub provider: String,
    pub model: String,
    pub kind: String,
    pub output: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checks: Option<Vec<SeoCheck>>,
    /// Present when the provider was not configured and only the
    /// deterministic checks could be produced (SEO kind only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// Deterministic SEO checks for a post. No provider, no guessing.
pub fn seo_checks(title: &str, content: &str, focus_keyword: &str) -> Vec<SeoCheck> {
    let title_len = title.chars().count();
    let words = content.split_whitespace().count();
    let keyword = focus_keyword.trim().to_lowercase();
    let mut checks = vec![
        SeoCheck {
            name: "Title length".to_string(),
            passed: (10..=70).contains(&title_len),
            detail: format!("Title is {title_len} characters (aim for 10–70)."),
        },
        SeoCheck {
            name: "Body length".to_string(),
            passed: words >= 50,
            detail: format!("Body is {words} words (aim for at least 50)."),
        },
    ];
    if !keyword.is_empty() {
        let in_title = title.to_lowercase().contains(&keyword);
        let in_body = content.to_lowercase().contains(&keyword);
        checks.push(SeoCheck {
            name: "Focus keyword present".to_string(),
            passed: in_title || in_body,
            detail: if in_title {
                format!("\"{keyword}\" appears in the title.")
            } else if in_body {
                format!("\"{keyword}\" appears in the body, not the title.")
            } else {
                format!("\"{keyword}\" appears in neither the title nor the body.")
            },
        });
    }
    checks
}

async fn complete_with_resolved(
    db: &dyn Db,
    env: &AiEnv,
    system: &str,
    prompt: &str,
) -> Result<(String, String, String), WordlessError> {
    let resolved = resolve_provider(db, env).await?;
    if !resolved.configured {
        return Err(ai_not_configured(&format!(
            "{} is not configured. {}",
            resolved.provider.name(),
            resolved.provider.configured_detail(env)
        )));
    }
    let result = resolved
        .provider
        .complete(
            env,
            prompt,
            &CompleteOptions::new()
                .with_system(system)
                .with_max_tokens(1024)
                .with_temperature(0.7),
        )
        .await?;
    Ok((
        result.text,
        resolved.provider.id().as_str().to_string(),
        result.model,
    ))
}

/// Run one writer assist. Outline and rewrite need a configured
/// provider; SEO returns its deterministic checks even without one.
pub async fn writer_assist(
    db: &dyn Db,
    env: &AiEnv,
    req: &WriterAssistRequest,
) -> Result<WriterAssistResult, WordlessError> {
    let title = req.title.trim();
    if title.is_empty() || title.chars().count() > 1000 {
        return Err(bad_request("A title of 1–1000 characters is required."));
    }
    if req.content.chars().count() > 100_000 {
        return Err(bad_request("Content must be at most 100,000 characters."));
    }
    match req.kind {
        WriterAssistKind::Outline => {
            let (output, provider, model) = complete_with_resolved(
                db,
                env,
                "You are a writing assistant. Answer with a short outline only: headings and one line per section. No preamble, no filler.",
                &format!("Outline a post titled \"{title}\".\n\nDraft so far:\n{}", req.content),
            )
            .await?;
            Ok(WriterAssistResult {
                ai_generated: true,
                provider,
                model,
                kind: req.kind.as_str().to_string(),
                output,
                checks: None,
                note: None,
            })
        }
        WriterAssistKind::Rewrite => {
            if req.content.trim().is_empty() {
                return Err(bad_request("Rewrite needs the text to rewrite."));
            }
            let (output, provider, model) = complete_with_resolved(
                db,
                env,
                "You are a writing assistant. Rewrite the text below in plain, direct language. Keep the facts and the order. Return the rewrite only.",
                &format!("Title: \"{title}\"\n\n{}", req.content),
            )
            .await?;
            Ok(WriterAssistResult {
                ai_generated: true,
                provider,
                model,
                kind: req.kind.as_str().to_string(),
                output,
                checks: None,
                note: None,
            })
        }
        WriterAssistKind::Seo => {
            let checks = seo_checks(title, &req.content, &req.focus_keyword);
            match complete_with_resolved(
                db,
                env,
                "You are an SEO assistant. Suggest three concrete improvements for this post (title, headings, keyword use). Name what is wrong and what to change. No generic advice.",
                &format!(
                    "Title: \"{title}\"\nFocus keyword: \"{}\"\n\n{}",
                    req.focus_keyword, req.content
                ),
            )
            .await
            {
                Ok((output, provider, model)) => Ok(WriterAssistResult {
                    ai_generated: true,
                    provider,
                    model,
                    kind: req.kind.as_str().to_string(),
                    output,
                    checks: Some(checks),
                    note: None,
                }),
                Err(e) if e.code == "ai_not_configured" => Ok(WriterAssistResult {
                    ai_generated: true,
                    provider: get_selected_provider_id(db).await?.as_str().to_string(),
                    model: String::new(),
                    kind: req.kind.as_str().to_string(),
                    output: String::new(),
                    checks: Some(checks),
                    note: Some(
                        "AI suggestions need a configured provider. The checks above were measured from the post, not generated.".to_string(),
                    ),
                }),
                Err(e) => Err(e),
            }
        }
    }
}

/// Turn AI output into a pending approval: a `create_post` draft
/// proposal, exactly as the content-writer agent proposes. Approving
/// it creates the draft; nothing here writes a post. Returns the
/// pending approval view.
pub async fn propose_draft(
    db: &dyn Db,
    user_id: i64,
    title: &str,
    content: &str,
    summary: &str,
) -> Result<ApprovalView, WordlessError> {
    let title = title.trim();
    if title.is_empty() {
        return Err(bad_request("A title is required for the draft proposal."));
    }
    let task = create_task(
        db,
        CreateAiTaskInput {
            agent: "content-writer".to_string(),
            input: format!("Writer assist draft: {title}"),
            mode: None,
        },
    )
    .await?;
    let action = ProposedAction::new(
        ProposalActionType::CreatePost,
        summary.to_string(),
        ProposalRisk::Low,
        serde_json::json!({
            "title": title,
            "content": content,
            "status": "draft",
            "type": "post",
        }),
    );
    create_approval(db, &task.id, "content-writer", &action, user_id).await
}

/// Build a minimal v3 document from plain text: one paragraph block
/// per blank-line-separated paragraph. This is what AI-generated
/// starter text becomes before `create_post` accepts it — the
/// document validator refuses plain text, and the text must never be
/// stored as a fake document.
pub fn plain_text_to_document(text: &str) -> String {
    let mut blocks: Vec<serde_json::Value> = Vec::new();
    let mut n = 0usize;
    for para in text.split("\n\n") {
        let para = para.trim().replace('\n', " ");
        if para.is_empty() {
            continue;
        }
        n += 1;
        blocks.push(serde_json::json!({
            "id": format!("b{n:02}"),
            "type": "paragraph",
            "attrs": {},
            "content": para,
        }));
    }
    if blocks.is_empty() {
        blocks.push(serde_json::json!({
            "id": "b01",
            "type": "paragraph",
            "attrs": {},
            "content": "",
        }));
    }
    serde_json::json!({ "version": 3, "blocks": blocks }).to_string()
}

/// AI alt-text suggestion for one media item. The model cannot see
/// the image: the suggestion is built from the file's own name and
/// title, and the response says so. The suggestion is never applied
/// automatically — the admin applies it explicitly.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AltTextSuggestion {
    pub ai_generated: bool,
    pub provider: String,
    pub model: String,
    pub media_id: i64,
    pub suggestion: String,
    pub note: String,
}

pub async fn alt_text_suggestion(
    db: &dyn Db,
    env: &AiEnv,
    site_id: i64,
    media_id: i64,
) -> Result<AltTextSuggestion, WordlessError> {
    let record = wordless_media::service::get_media_record(db, site_id, media_id)
        .await?
        .ok_or_else(|| {
            WordlessError::new("not_found", 404, &format!("Media {media_id} not found."))
        })?;
    let (output, provider, model) = complete_with_resolved(
        db,
        env,
        "You write alt text for images. Reply with one alt-text sentence only, under 125 characters, describing what the image most likely shows. Never invent people, places or text that is not in the file name or title.",
        &format!(
            "File name: \"{}\"\nTitle: \"{}\"\nCurrent alt text: \"{}\"",
            record.filename, record.title, record.alt
        ),
    )
    .await?;
    Ok(AltTextSuggestion {
        ai_generated: true,
        provider,
        model,
        media_id,
        suggestion: output.trim().to_string(),
        note: "AI suggestion from the file name and title — the model cannot see the image. Review it before use; it is never applied automatically.".to_string(),
    })
}

/// One starter page in a site-setup plan.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupPage {
    pub title: String,
    #[serde(default)]
    pub body: String,
}

/// A site-setup plan: starter pages, a theme choice, a plugin set.
/// Labelled AI output; creating anything from it is a separate,
/// owner-approved step (`apply_site_setup`).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteSetupPlan {
    pub ai_generated: bool,
    pub provider: String,
    pub model: String,
    pub description: String,
    pub pages: Vec<SetupPage>,
    pub theme: String,
    pub plugins: Vec<String>,
    /// The plan's own words when the model did not return JSON.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
}

fn parse_plan(text: &str) -> (Vec<SetupPage>, String, Vec<String>, Option<String>) {
    // Lenient: find the first {...} block and parse it; anything else
    // is returned as raw text so the owner still sees what the model
    // said instead of a silent empty plan.
    if let (Some(start), Some(end)) = (text.find('{'), text.rfind('}')) {
        if end > start {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&text[start..=end]) {
                let pages: Vec<SetupPage> = v
                    .get("pages")
                    .and_then(|p| p.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|p| {
                                p.get("title").and_then(|t| t.as_str()).map(|t| SetupPage {
                                    title: t.to_string(),
                                    body: p
                                        .get("body")
                                        .and_then(|b| b.as_str())
                                        .unwrap_or("")
                                        .to_string(),
                                })
                            })
                            .take(10)
                            .collect()
                    })
                    .unwrap_or_default();
                let theme = v
                    .get("theme")
                    .and_then(|t| t.as_str())
                    .unwrap_or("")
                    .to_string();
                let plugins = v
                    .get("plugins")
                    .and_then(|p| p.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|p| p.as_str().map(|s| s.to_string()))
                            .take(10)
                            .collect()
                    })
                    .unwrap_or_default();
                if !pages.is_empty() {
                    return (pages, theme, plugins, None);
                }
            }
        }
    }
    (Vec::new(), String::new(), Vec::new(), Some(text.to_string()))
}

/// Generate a starter plan from a one-line site description. The
/// plan is text + structure only; nothing is created here.
pub async fn site_setup_plan(
    db: &dyn Db,
    env: &AiEnv,
    description: &str,
) -> Result<SiteSetupPlan, WordlessError> {
    let description = description.trim();
    if description.is_empty() || description.chars().count() > 500 {
        return Err(bad_request(
            "Describe the site in 1–500 characters (school, shop, blog, …).",
        ));
    }
    let (output, provider, model) = complete_with_resolved(
        db,
        env,
        "You plan starter sites. Reply with JSON only, exactly: {\"pages\": [{\"title\": \"...\", \"body\": \"...\"}], \"theme\": \"journal|blank-canvas|campus|storefront|community\", \"plugins\": [\"edu\"|\"market\"|\"socio\"]}. Three to five pages. Page bodies are two or three plain sentences each.",
        &format!("Site description: \"{description}\""),
    )
    .await?;
    let (pages, theme, plugins, raw) = parse_plan(&output);
    Ok(SiteSetupPlan {
        ai_generated: true,
        provider,
        model,
        description: description.to_string(),
        pages,
        theme,
        plugins,
        raw,
    })
}

/// Apply an approved plan: create each page as a **draft** (never
/// published). The theme/plugin choices are returned for the owner
/// to apply in the theme/plugin screens — this function does not
/// activate anything. Returns the created draft post ids + titles.
pub async fn apply_site_setup(
    db: &dyn Db,
    site_id: i64,
    user_id: i64,
    plan: &SiteSetupPlan,
) -> Result<Vec<serde_json::Value>, WordlessError> {
    if plan.pages.is_empty() {
        return Err(bad_request(
            "This plan has no pages to create. Generate a plan first.",
        ));
    }
    let mut created = Vec::new();
    for page in &plan.pages {
        let title = page.title.trim();
        if title.is_empty() {
            continue;
        }
        let post = wordless_cms::posts::create_post(
            db,
            site_id,
            wordless_cms::posts::CreatePostInput {
                title: title.to_string(),
                content: Some(plain_text_to_document(&page.body)),
                excerpt: None,
                slug: None,
                status: Some("draft".to_string()),
                post_type: Some("page".to_string()),
                author_id: user_id,
                parent_id: None,
                mime_type: None,
                featured_image_id: None,
            },
        )
        .await?;
        created.push(serde_json::json!({ "id": post.id, "title": post.title }));
    }
    Ok(created)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::SqliteDb;
    use futures_executor::block_on;

    fn run<F: std::future::Future>(f: F) -> F::Output {
        block_on(f)
    }

    async fn use_mock(db: &SqliteDb) {
        crate::providers::select_provider(db, "mock").await.unwrap();
    }

    #[test]
    fn seo_checks_are_measured_not_generated() {
        let checks = seo_checks("Short", "word ".repeat(60).as_str(), "yams");
        assert_eq!(checks.len(), 3);
        assert!(!checks[0].passed); // title too short
        assert!(checks[1].passed); // 60 words
        assert!(!checks[2].passed); // keyword absent
        let checks = seo_checks("All about yams and harvest", "yams yams", "yams");
        assert!(checks[2].passed);
    }

    #[test]
    fn plain_text_to_document_shapes() {
        let doc = plain_text_to_document("First para.\n\nSecond para.");
        let v: serde_json::Value = serde_json::from_str(&doc).unwrap();
        assert_eq!(v["version"], 3);
        assert_eq!(v["blocks"].as_array().unwrap().len(), 2);
        assert_eq!(v["blocks"][0]["type"], "paragraph");
        assert_eq!(v["blocks"][0]["content"], "First para.");
    }

    #[test]
    fn parse_plan_json_and_raw() {
        let (pages, theme, plugins, raw) = parse_plan(
            r#"{"pages": [{"title": "Home", "body": "Welcome."}], "theme": "campus", "plugins": ["edu"]}"#,
        );
        assert_eq!(pages.len(), 1);
        assert_eq!(theme, "campus");
        assert_eq!(plugins, vec!["edu".to_string()]);
        assert!(raw.is_none());
        let (pages, _, _, raw) = parse_plan("just some words, no json");
        assert!(pages.is_empty());
        assert!(raw.is_some());
    }

    #[test]
    fn assist_with_mock_is_labelled() {
        let db = SqliteDb::new();
        run(use_mock(&db));
        let res = run(writer_assist(
            &db,
            &AiEnv::empty(),
            &WriterAssistRequest {
                kind: WriterAssistKind::Outline,
                title: "Yam Festival".to_string(),
                content: "A harvest celebration.".to_string(),
                focus_keyword: String::new(),
            },
        ))
        .unwrap();
        assert!(res.ai_generated);
        assert_eq!(res.provider, "mock");
        assert_eq!(res.kind, "outline");
        assert!(!res.output.is_empty());
    }

    #[test]
    fn assist_without_provider_is_honest() {
        let db = SqliteDb::new();
        // Default provider is workers-ai; AiEnv::empty() has no binding.
        let err = run(writer_assist(
            &db,
            &AiEnv::empty(),
            &WriterAssistRequest {
                kind: WriterAssistKind::Rewrite,
                title: "Yam Festival".to_string(),
                content: "Some text.".to_string(),
                focus_keyword: String::new(),
            },
        ))
        .unwrap_err();
        assert_eq!(err.code, "ai_not_configured");
        // SEO still returns its measured checks, with the honest note.
        let res = run(writer_assist(
            &db,
            &AiEnv::empty(),
            &WriterAssistRequest {
                kind: WriterAssistKind::Seo,
                title: "Yam Festival".to_string(),
                content: "Short body.".to_string(),
                focus_keyword: "yams".to_string(),
            },
        ))
        .unwrap();
        assert!(res.checks.is_some());
        assert!(res.note.is_some());
        assert!(res.output.is_empty());
    }

    #[test]
    fn propose_draft_creates_pending_approval_not_a_post() {
        let db = SqliteDb::new();
        run(use_mock(&db));
        let approval = run(propose_draft(
            &db,
            1,
            "AI draft title",
            "AI draft body.",
            "Writer assist: save as draft",
        ))
        .unwrap();
        assert_eq!(approval.status.as_str(), "pending");
        // No post was created by proposing.
        let posts = run(wordless_cms::posts::list_posts(
            &db,
            1,
            wordless_cms::posts::ListPostsOptions::default(),
        ))
        .unwrap();
        assert!(posts.posts.is_empty());
    }

    #[test]
    fn apply_site_setup_creates_drafts_only() {
        let db = SqliteDb::new();
        run(use_mock(&db));
        let plan = SiteSetupPlan {
            ai_generated: true,
            provider: "mock".to_string(),
            model: "mock-1.0".to_string(),
            description: "A school site".to_string(),
            pages: vec![
                SetupPage {
                    title: "Admissions".to_string(),
                    body: "How to join the school.".to_string(),
                },
                SetupPage {
                    title: "About".to_string(),
                    body: "Our story.".to_string(),
                },
            ],
            theme: "campus".to_string(),
            plugins: vec!["edu".to_string()],
            raw: None,
        };
        let created = run(apply_site_setup(&db, 1, 1, &plan)).unwrap();
        assert_eq!(created.len(), 2);
        let posts = run(wordless_cms::posts::list_posts(
            &db,
            1,
            wordless_cms::posts::ListPostsOptions::default(),
        ))
        .unwrap();
        assert_eq!(posts.posts.len(), 2);
        assert!(posts.posts.iter().all(|p| p.status.as_str() == "draft"));
        assert!(posts.posts.iter().all(|p| p.post_type == "page"));
    }
}
