/**
 * The single translation layer (Kernel 3).
 *
 * Every user-facing string in new or changed admin UI goes through
 * `t()` with a key from this module — never a hardcoded English
 * sentence in a component. English ships first (`en`); a second
 * language is a second object with the same keys, added later
 * without touching any component. `t()` falls back to the key
 * itself for a missing translation so a gap is visible, never
 * silently blank.
 *
 * Existing P0–P2 UI keeps its own inline strings for now; the
 * migration is new/changed screens first, one screen at a time.
 */

export const strings = {
  "revisions.title": "Revision history",
  "revisions.empty": "No revisions yet. The first edit creates one.",
  "revisions.restore": "Restore",
  "revisions.restoring": "Restoring…",
  "revisions.restored": "Restored. The version before the restore was saved as a revision, so this can be undone.",
  "revisions.confirmRestore": "Restore this version? The current version is saved first, so you can undo.",
  "revisions.loadFailed": "Could not load the revision history.",
  "revisions.restoreFailed": "Could not restore that revision.",
  "revisions.unknownAuthor": "Unknown user",
  "revisions.beforeRestore": "Before restore",

  "writerAi.title": "AI writing assistant",
  "writerAi.outline": "Outline",
  "writerAi.rewrite": "Rewrite",
  "writerAi.seo": "SEO suggestions",
  "writerAi.working": "Asking the AI…",
  "writerAi.label": "AI-generated — review before using",
  "writerAi.saveDraft": "Save as draft (needs approval)",
  "writerAi.draftSaved": "Draft proposal saved. It waits in Command Centre approvals — nothing was published.",
  "writerAi.notConfigured": "No AI provider is configured. Set one up in Command Centre > AI providers before using the writing assistant.",
  "writerAi.failed": "The AI request failed.",
  "writerAi.focusKeyword": "Focus keyword (optional)",

  "siteSetup.title": "AI site setup",
  "siteSetup.description": "Describe your school, shop or blog and the AI drafts starter pages, a theme choice and a plugin set for you to approve.",
  "siteSetup.placeholder": "e.g. A small primary school in Ado-Ekiti with six classes, a fees page and a notice board…",
  "siteSetup.generate": "Generate plan",
  "siteSetup.generating": "Generating plan…",
  "siteSetup.approve": "Approve and create drafts",
  "siteSetup.created": "Draft pages created. Nothing was published — review them in Posts first.",
  "siteSetup.themeNote": "Theme and plugins are suggestions only; apply them yourself from Themes and Plugins.",
  "siteSetup.notConfigured": "No AI provider is configured. Set one up in Command Centre > AI providers first.",

  "media.altMissing": "Alt text missing",
  "media.suggestAlt": "Suggest alt text",
  "media.altSuggestion": "AI suggestion — review before applying",
  "media.applyAlt": "Use this alt text",
  "media.altApplied": "Alt text saved.",
  "media.altNotConfigured": "No AI provider is configured, so no alt text can be suggested. Add alt text by hand, or set up a provider in Command Centre.",
  "media.decorative": "Decorative image (needs no alt text)",

  "channels.title": "Notification channels",
  "channels.notBuilt": "Designed, not built yet",
  "channels.notConfigured": "Not configured",

  "search.suggestions": "Suggestions",
  "search.noSuggestions": "No suggestions.",

  "pwa.offline": "You are offline. Showing the last saved copy of this page.",
} as const;

export type StringKey = keyof typeof strings;

/** Look a user-facing string up by key. Unknown keys return the key
 *  itself, so a missing translation is visible in the UI instead of
 *  rendering nothing. */
export function t(key: StringKey): string {
  return strings[key] ?? key;
}

/** Every key the layer knows, for the coverage test and for a
 *  future second language to check itself against. */
export function allStringKeys(): StringKey[] {
  return Object.keys(strings) as StringKey[];
}
