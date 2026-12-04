/**
 * Advanced Toggles (Package B, docs/v3/06-toggles-contract.md §10) —
 * the one screen where every switch in the OS lives, grouped by job.
 *
 * Each row shows the name, a plain-language description, what the
 * switch affects, its current state, who changed it and when, and
 * where the value comes from ("Set for this site", "Network default",
 * or "Wordless default"). A per-row scope control chooses whether a
 * change is a site override or a network default; a site override
 * shows a "Reset to network default" action. Switches with an unmet
 * dependency render disabled with the reason underneath — never
 * silently inert. Destructive switches (maintenance mode on, any
 * plugin on/off) ask for confirmation that names what happens and
 * what is kept. Plugin rows show the approval summary (capabilities
 * in plain language, tables, menu items) and the data-kept promise.
 */
import { useCallback, useEffect, useMemo, useState } from "react";
import { api } from "../lib/api";
import { formatDateTime } from "../lib/format";
import type { ToggleList, ToggleView } from "../lib/types";
import { Alert, Badge, Button, Card, Input, Modal, Select, Skeleton, Toggle } from "../components/elements";

const GROUP_ORDER = ["Content", "Appearance", "Plugins", "Mail", "Security", "Site"];

function sourceLabel(source: ToggleView["source"]): { label: string; tone: "teal" | "amber" | "grey" } {
  if (source === "site") return { label: "Set for this site", tone: "teal" };
  if (source === "network") return { label: "Network default", tone: "amber" };
  return { label: "Wordless default", tone: "grey" };
}

export function TogglesPage({ timezone }: { timezone: string }): React.ReactElement {
  const [list, setList] = useState<ToggleList | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [scopes, setScopes] = useState<Record<string, "site" | "network">>({});
  const [confirming, setConfirming] = useState<ToggleView | null>(null);

  const load = useCallback(async () => {
    try {
      setList(await api.listToggles());
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load toggles.");
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  const apply = useCallback(
    async (toggle: ToggleView, enabled: boolean, scope: "site" | "network"): Promise<void> => {
      setError(null);
      setNotice(null);
      setBusy(toggle.id);
      try {
        const updated = await api.setToggle(toggle.id, enabled, scope, true);
        setList((prev) =>
          prev === null
            ? prev
            : { ...prev, toggles: prev.toggles.map((t) => (t.id === updated.id ? updated : t)) },
        );
        setNotice(`“${toggle.name}” is now ${enabled ? "on" : "off"} (${scope === "network" ? "network default" : "this site"}).`);
        if (toggle.kind === "plugin") {
          // The App's strict suite gate reads GET /api/plugins/v3;
          // re-read it so the School / Store / Community / SEO nav
          // appears or disappears without a reload.
          window.dispatchEvent(new Event("wordless:v3-plugins-changed"));
        }
        window.dispatchEvent(new Event("wordless:toggles-changed"));
      } catch (err) {
        setError(err instanceof Error ? err.message : `Failed to change “${toggle.name}”.`);
      } finally {
        setBusy(null);
        setConfirming(null);
      }
    },
    [],
  );

  const flip = useCallback(
    (toggle: ToggleView, enabled: boolean): void => {
      if (toggle.destructive) {
        // The confirm step names what happens and what is kept.
        setConfirming({ ...toggle, enabled });
        return;
      }
      void apply(toggle, enabled, scopes[toggle.id] ?? "site");
    },
    [apply, scopes],
  );

  const reset = useCallback(
    async (toggle: ToggleView): Promise<void> => {
      setError(null);
      setNotice(null);
      setBusy(toggle.id);
      try {
        const updated = await api.resetToggle(toggle.id);
        setList((prev) =>
          prev === null
            ? prev
            : { ...prev, toggles: prev.toggles.map((t) => (t.id === updated.id ? updated : t)) },
        );
        setNotice(`“${toggle.name}” now follows the network default again.`);
        window.dispatchEvent(new Event("wordless:toggles-changed"));
      } catch (err) {
        setError(err instanceof Error ? err.message : `Failed to reset “${toggle.name}”.`);
      } finally {
        setBusy(null);
      }
    },
    [],
  );

  const q = search.trim().toLowerCase();
  const groups = useMemo(() => {
    if (list === null) return [];
    return GROUP_ORDER.map((group) => ({
      group,
      toggles: list.toggles.filter(
        (t) =>
          t.group === group &&
          (q === "" || `${t.name} ${t.description} ${t.effect}`.toLowerCase().includes(q)),
      ),
    })).filter((g) => g.toggles.length > 0);
  }, [list, q]);

  if (list === null && error === null) {
    return <Skeleton height={220} label="Loading toggles" />;
  }

  return (
    <div>
      {error !== null ? <Alert tone="err" title="Toggles" onDismiss={() => setError(null)}>{error}</Alert> : null}
      {notice !== null ? <Alert tone="ok" onDismiss={() => setNotice(null)}>{notice}</Alert> : null}

      <div className="toolbar">
        <Input
          label="Search toggles"
          type="search"
          placeholder="Search toggles, e.g. “maintenance” or “mail”…"
          value={search}
          onChange={(e) => setSearch(e.target.value)}
        />
      </div>

      {list !== null && groups.length === 0 ? (
        <Card title="No toggles match" sub={`Nothing matches “${search.trim()}”. Try another word.`}>
          <p className="muted">Every switch in the OS lives here, grouped by job: Content, Appearance, Plugins, Mail, Security, Site.</p>
        </Card>
      ) : null}

      {groups.map(({ group, toggles }) => (
        <Card
          key={group}
          title={group}
          sub={group === "Plugins"
            ? "Switching a plugin off hides its pages, routes and menu within one request. Its data is kept."
            : group === "Site"
              ? "Switches that take the public site down or keep search engines out. Admins can still sign in."
              : undefined}
        >
          {toggles.map((toggle) => {
            const source = sourceLabel(toggle.source);
            const scope = scopes[toggle.id] ?? "site";
            return (
              <div key={toggle.id} className="toggle-row" style={{ padding: "12px 0", borderTop: "1px solid var(--wl-color-border)" }}>
                <div style={{ display: "flex", gap: 12, alignItems: "flex-start", justifyContent: "space-between" }}>
                  <div style={{ minWidth: 0 }}>
                    <div className="row-title">{toggle.name}</div>
                    <p className="muted" style={{ margin: "4px 0" }}>{toggle.description}</p>
                    <p className="muted" style={{ margin: "4px 0" }}>
                      <strong>Affects:</strong> {toggle.effect}
                    </p>
                    {toggle.effectNote !== null ? (
                      <p className="muted" style={{ margin: "4px 0" }}>{toggle.effectNote}</p>
                    ) : null}
                    <p className="muted" style={{ margin: "4px 0" }}>
                      <Badge tone={source.tone}>{source.label}</Badge>{" "}
                      {toggle.changedAt !== null ? (
                        <span>
                          Changed {toggle.changedByName !== null && toggle.changedByName !== undefined ? `by ${toggle.changedByName}` : toggle.changedBy !== null ? `by user #${toggle.changedBy}` : ""}{" "}
                          {formatDateTime(toggle.changedAt, timezone)}
                        </span>
                      ) : (
                        <span>Not changed yet</span>
                      )}
                    </p>
                    {toggle.kind === "plugin" && toggle.approval !== null && toggle.approval !== undefined ? (
                      <p className="muted" style={{ margin: "4px 0" }}>
                        Adds: {toggle.approval.capabilities.join("; ")}
                        {toggle.approval.tables.length > 0 ? ` Tables: ${toggle.approval.tables.join(", ")}.` : ""}
                        {toggle.approval.menu.length > 0 ? ` Menu: ${toggle.approval.menu.join(", ")}.` : ""}
                      </p>
                    ) : null}
                    {!toggle.available && toggle.unavailableReason !== null ? (
                      <p className="muted" style={{ margin: "4px 0" }}>{toggle.unavailableReason}</p>
                    ) : null}
                  </div>
                  <div style={{ display: "flex", flexDirection: "column", gap: 8, alignItems: "flex-end", flexShrink: 0 }}>
                    <Toggle
                      label={toggle.enabled ? "On" : "Off"}
                      checked={toggle.enabled}
                      disabled={!toggle.available || busy === toggle.id}
                      onChange={(checked) => flip(toggle, checked)}
                    />
                    <Select
                      label="Applies to"
                      id={`toggle-scope-${toggle.id}`}
                      value={scope}
                      disabled={toggle.kind === "delegated" || busy === toggle.id}
                      onChange={(e) => setScopes((prev) => ({ ...prev, [toggle.id]: e.target.value as "site" | "network" }))}
                    >
                      <option value="site">This site</option>
                      <option value="network">Network default</option>
                    </Select>
                    {toggle.kind === "core" && toggle.source === "site" ? (
                      <Button size="small" variant="ghost" disabled={busy === toggle.id} onClick={() => void reset(toggle)}>
                        Reset to network default
                      </Button>
                    ) : null}
                  </div>
                </div>
              </div>
            );
          })}
        </Card>
      ))}

      {confirming !== null ? (
        <Modal
          title={`${confirming.enabled ? "Switch on" : "Switch off"} “${confirming.name}”?`}
          onClose={() => setConfirming(null)}
          actions={
            <>
              <Button variant="secondary" onClick={() => setConfirming(null)}>Cancel</Button>
              <Button
                variant={confirming.enabled ? "primary" : "danger"}
                disabled={busy === confirming.id}
                onClick={() => void apply(confirming, confirming.enabled, scopes[confirming.id] ?? "site")}
              >
                {busy === confirming.id ? "Switching…" : confirming.enabled ? "Switch on" : "Switch off"}
              </Button>
            </>
          }
        >
          <p>{confirming.effect}</p>
          {confirming.kind === "plugin" && !confirming.enabled ? (
            <p>Its data is kept — switching it back on brings everything back.</p>
          ) : null}
          {confirming.id === "maintenance" && confirming.enabled ? (
            <p>Visitors will see the maintenance page. You can still sign in and use the admin.</p>
          ) : null}
        </Modal>
      ) : null}
    </div>
  );
}
