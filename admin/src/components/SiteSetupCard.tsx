import { useState } from "react";
import { api, ApiError } from "../lib/api";
import { t } from "../lib/strings";
import type { SiteSetupPlan } from "../lib/types";
import { Button, Card } from "./elements";

/**
 * AI site setup (Kernel 3): describe the site, get a starter plan
 * (pages, theme choice, plugin set). Nothing is created until the
 * owner approves the plan — and even then pages are created as
 * drafts only; theme and plugins are suggestions the owner applies
 * by hand. When no provider is configured the panel says so
 * honestly instead of showing a fake plan.
 */
export default function SiteSetupCard(): React.ReactElement {
  const [description, setDescription] = useState("");
  const [plan, setPlan] = useState<SiteSetupPlan | null>(null);
  const [working, setWorking] = useState(false);
  const [applying, setApplying] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  async function generate() {
    setWorking(true);
    setError(null);
    setNotice(null);
    try {
      setPlan(await api.siteSetupPlan(description));
    } catch (e) {
      if (e instanceof ApiError && e.status === 503) {
        setError(t("siteSetup.notConfigured"));
      } else {
        setError(e instanceof Error ? e.message : "Could not generate a plan.");
      }
    } finally {
      setWorking(false);
    }
  }

  async function approve() {
    if (plan === null) return;
    setApplying(true);
    setError(null);
    try {
      const res = await api.applySiteSetup(plan);
      setNotice(`${t("siteSetup.created")} (${res.created.length} draft(s).)`);
      setPlan(null);
      setDescription("");
    } catch (e) {
      setError(e instanceof Error ? e.message : "Could not apply the plan.");
    } finally {
      setApplying(false);
    }
  }

  return (
    <Card title={t("siteSetup.title")} sub={t("siteSetup.description")}>
      <div className="field">
        <label htmlFor="site-setup-desc">Describe your site</label>
        <textarea
          id="site-setup-desc"
          value={description}
          onChange={(e) => setDescription(e.target.value)}
          rows={3}
          placeholder={t("siteSetup.placeholder")}
        />
      </div>
      <Button
        variant="primary"
        disabled={working || description.trim() === ""}
        onClick={() => void generate()}
      >
        {working ? t("siteSetup.generating") : t("siteSetup.generate")}
      </Button>
      {error && <p role="alert">{error}</p>}
      {notice && <p role="status">{notice}</p>}
      {plan !== null ? (
        <div style={{ marginTop: 12 }}>
          <p>
            <strong>AI-generated plan</strong> · {plan.provider} / {plan.model}
          </p>
          {plan.raw ? <pre style={{ whiteSpace: "pre-wrap" }}>{plan.raw}</pre> : null}
          {plan.pages.length > 0 ? (
            <ul>
              {plan.pages.map((p) => (
                <li key={p.title}>
                  <strong>{p.title}</strong>
                  {p.body ? <span> — {p.body.slice(0, 120)}</span> : null}
                </li>
              ))}
            </ul>
          ) : null}
          <p>
            Theme: {plan.theme || "—"} · Plugins:{" "}
            {plan.plugins.length > 0 ? plan.plugins.join(", ") : "—"}
          </p>
          <p className="muted">{t("siteSetup.themeNote")}</p>
          <Button variant="primary" disabled={applying} onClick={() => void approve()}>
            {applying ? "Creating drafts…" : t("siteSetup.approve")}
          </Button>
        </div>
      ) : null}
    </Card>
  );
}
