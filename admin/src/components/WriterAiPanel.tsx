import { useState } from "react";
import { api, ApiError } from "../lib/api";
import { t } from "../lib/strings";
import type { WriterAssistResult } from "../lib/types";
import { Button, Input } from "./elements";

/**
 * AI writing assistant inside Writer Studio (Kernel 3).
 *
 * Outline, rewrite and SEO suggestions from the existing AI provider.
 * Output is always labelled AI-generated, and "Save as draft" sends
 * it to the approvals flow (`POST /api/ai/writer/propose`) — the
 * draft is created only when an owner approves it in Command Centre.
 * Nothing here publishes, and nothing here writes a post.
 *
 * When no provider is configured the API answers 503
 * `ai_not_configured` and this panel says so honestly instead of
 * showing a fake result. (SEO still returns its measured checks in
 * that case — the panel shows them with the note attached.)
 */
export default function WriterAiPanel({
  title,
  content,
}: {
  title: string;
  content: string;
}): React.ReactElement {
  const [focusKeyword, setFocusKeyword] = useState("");
  const [working, setWorking] = useState<string | null>(null);
  const [result, setResult] = useState<WriterAssistResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [draftNotice, setDraftNotice] = useState<string | null>(null);

  async function ask(kind: "outline" | "rewrite" | "seo") {
    setWorking(kind);
    setError(null);
    setDraftNotice(null);
    try {
      const res = await api.writerAssist(kind, title, content, focusKeyword);
      setResult(res);
    } catch (e) {
      if (e instanceof ApiError && e.status === 503) {
        setError(t("writerAi.notConfigured"));
      } else {
        setError(e instanceof Error ? e.message : t("writerAi.failed"));
      }
    } finally {
      setWorking(null);
    }
  }

  async function saveDraft() {
    if (result === null) return;
    setError(null);
    try {
      await api.proposeWriterDraft(title || "Untitled", result.output, `AI ${result.kind} — review before publishing`);
      setDraftNotice(t("writerAi.draftSaved"));
    } catch (e) {
      setError(e instanceof Error ? e.message : t("writerAi.failed"));
    }
  }

  return (
    <section aria-label={t("writerAi.title")} style={{ marginTop: 16 }}>
      <h4>{t("writerAi.title")}</h4>
      <div className="toolbar">
        <Input
          label={t("writerAi.focusKeyword")}
          value={focusKeyword}
          onChange={(e) => setFocusKeyword(e.target.value)}
          placeholder="e.g. school fees"
        />
        <Button size="small" disabled={working !== null} onClick={() => void ask("outline")}>
          {working === "outline" ? t("writerAi.working") : t("writerAi.outline")}
        </Button>
        <Button size="small" disabled={working !== null} onClick={() => void ask("rewrite")}>
          {working === "rewrite" ? t("writerAi.working") : t("writerAi.rewrite")}
        </Button>
        <Button size="small" disabled={working !== null} onClick={() => void ask("seo")}>
          {working === "seo" ? t("writerAi.working") : t("writerAi.seo")}
        </Button>
      </div>
      {error && <p role="alert">{error}</p>}
      {draftNotice && <p role="status">{draftNotice}</p>}
      {result !== null ? (
        <div style={{ marginTop: 12 }}>
          <p>
            <strong>{t("writerAi.label")}</strong> · {result.provider} / {result.model}
          </p>
          {result.note ? <p className="muted">{result.note}</p> : null}
          <pre style={{ whiteSpace: "pre-wrap" }}>{result.output}</pre>
          {result.checks ? (
            <ul>
              {result.checks.map((c) => (
                <li key={c.name}>
                  {c.passed ? "Pass" : "Check"} — {c.name}: {c.detail}
                </li>
              ))}
            </ul>
          ) : null}
          <Button size="small" variant="primary" onClick={() => void saveDraft()}>
            {t("writerAi.saveDraft")}
          </Button>
        </div>
      ) : null}
    </section>
  );
}
