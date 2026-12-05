/**
 * Plugins > Ads (WORDLESS v3, Package B — docs/v3/10-ads-contract.md).
 *
 * AdSense, Media.net, Ezoic, Adsterra, PropellerAds, pasted code and
 * house ads. The AdSense publisher id is pasted once in Settings;
 * units then only carry their slot id. Every slot on the public site
 * is labelled "Advertisement" and reserves its space before the ad
 * loads, so the page never jumps.
 *
 * Honest numbers: ad networks do not report impressions or clicks
 * to WORDLESS, so the inventory says "not reported by network"
 * instead of inventing numbers. House ads are the exception — their
 * clicks are counted on this site and shown for real.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { AdPlacementInventory, AdSettings, AdUnit } from "../lib/types";
import {
  AD_FORMAT_LABELS,
  AD_NETWORK_LABELS,
  AD_PLACEMENTS,
  formatLabel,
  inventorySummary,
  networkLabel,
  placementLabel,
  reportingLine,
} from "../lib/ads";
import { EmptyState, ErrorBox, Spinner } from "../components/ui";

interface UnitDraft {
  name: string;
  placement: string;
  network: string;
  slot: string;
  format: string;
  width: string;
  height: string;
  layoutKey: string;
  customCode: string;
  scriptUrl: string;
  houseImageUrl: string;
  houseLinkUrl: string;
  houseAlt: string;
  afterParagraphs: string;
  everyN: string;
  showOn: string;
  enabled: boolean;
}

function blankDraft(): UnitDraft {
  return {
    name: "",
    placement: "sidebar",
    network: "adsense",
    slot: "",
    format: "responsive",
    width: "",
    height: "",
    layoutKey: "",
    customCode: "",
    scriptUrl: "",
    houseImageUrl: "",
    houseLinkUrl: "",
    houseAlt: "",
    afterParagraphs: "",
    everyN: "",
    showOn: "all",
    enabled: true,
  };
}

function draftFromUnit(u: AdUnit): UnitDraft {
  return {
    name: u.name,
    placement: u.placement,
    network: u.network,
    slot: u.slot,
    format: u.format,
    width: u.width === null ? "" : String(u.width),
    height: u.height === null ? "" : String(u.height),
    layoutKey: u.layout_key,
    customCode: u.custom_code,
    scriptUrl: u.script_url,
    houseImageUrl: u.house_image_url,
    houseLinkUrl: u.house_link_url,
    houseAlt: u.house_alt,
    afterParagraphs: u.after_paragraphs === null ? "" : String(u.after_paragraphs),
    everyN: u.every_n === null ? "" : String(u.every_n),
    showOn: u.show_on,
    enabled: u.enabled,
  };
}

function draftToInput(d: UnitDraft): Record<string, unknown> {
  const num = (v: string): number | null => {
    const n = Number(v);
    return v.trim() === "" || !Number.isFinite(n) ? null : Math.max(0, Math.floor(n));
  };
  return {
    name: d.name,
    placement: d.placement,
    network: d.network,
    slot: d.slot,
    format: d.format,
    width: num(d.width),
    height: num(d.height),
    layoutKey: d.layoutKey,
    customCode: d.customCode,
    scriptUrl: d.scriptUrl,
    houseImageUrl: d.houseImageUrl,
    houseLinkUrl: d.houseLinkUrl,
    houseAlt: d.houseAlt,
    afterParagraphs: num(d.afterParagraphs),
    everyN: num(d.everyN),
    showOn: d.showOn,
    enabled: d.enabled,
  };
}

export function AdsPage(): React.ReactElement {
  const [settings, setSettings] = useState<AdSettings | null>(null);
  const [units, setUnits] = useState<AdUnit[]>([]);
  const [inventory, setInventory] = useState<AdPlacementInventory[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);

  // Settings form state (mirrors the stored settings once loaded).
  const [publisherId, setPublisherId] = useState("");
  const [autoAds, setAutoAds] = useState(false);
  const [consentMode, setConsentMode] = useState("banner");
  const [medianetId, setMedianetId] = useState("");
  const [ezoicUrl, setEzoicUrl] = useState("");
  const [inContentAfter, setInContentAfter] = useState("3");
  const [inFeedEvery, setInFeedEvery] = useState("5");

  // Unit form state.
  const [draft, setDraft] = useState<UnitDraft>(blankDraft());
  const [editingId, setEditingId] = useState<number | null>(null);
  const [showForm, setShowForm] = useState(false);

  const load = useCallback(async () => {
    setLoading(true);
    try {
      const [s, u, inv] = await Promise.all([
        api.getAdsSettings(),
        api.listAdUnits(),
        api.getAdsInventory(),
      ]);
      setSettings(s);
      setPublisherId(s.adsense_publisher_id);
      setAutoAds(s.auto_ads);
      setConsentMode(s.consent_mode);
      setMedianetId(s.medianet_customer_id);
      setEzoicUrl(s.ezoic_script_url);
      setInContentAfter(String(s.default_in_content_after));
      setInFeedEvery(String(s.default_in_feed_every));
      setUnits(u);
      setInventory(inv);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load ads.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  if (loading && settings === null) return <Spinner />;

  async function saveSettings(): Promise<void> {
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      const next = await api.saveAdsSettings({
        adsensePublisherId: publisherId.trim(),
        autoAds,
        consentMode,
        medianetCustomerId: medianetId.trim(),
        ezoicScriptUrl: ezoicUrl.trim(),
        defaultInContentAfter: Math.max(1, Number(inContentAfter) || 3),
        defaultInFeedEvery: Math.max(1, Number(inFeedEvery) || 5),
      });
      setSettings(next);
      setNotice("Ad settings saved.");
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save settings.");
    } finally {
      setSaving(false);
    }
  }

  function startNew(): void {
    setDraft(blankDraft());
    setEditingId(null);
    setShowForm(true);
  }

  function startEdit(u: AdUnit): void {
    setDraft(draftFromUnit(u));
    setEditingId(u.id);
    setShowForm(true);
  }

  async function saveUnit(): Promise<void> {
    setSaving(true);
    setError(null);
    setNotice(null);
    try {
      if (editingId === null) {
        const created = await api.createAdUnit(draftToInput(draft));
        setUnits((prev) => [...prev, created]);
        setNotice(`Ad unit "${created.name}" added.`);
      } else {
        const updated = await api.updateAdUnit(editingId, draftToInput(draft));
        setUnits((prev) => prev.map((u) => (u.id === updated.id ? updated : u)));
        setNotice(`Ad unit "${updated.name}" saved.`);
      }
      setShowForm(false);
      setEditingId(null);
      setInventory(await api.getAdsInventory());
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to save the ad unit.");
    } finally {
      setSaving(false);
    }
  }

  async function toggleUnit(u: AdUnit): Promise<void> {
    setError(null);
    try {
      const updated = await api.updateAdUnit(u.id, { enabled: !u.enabled });
      setUnits((prev) => prev.map((x) => (x.id === updated.id ? updated : x)));
      setInventory(await api.getAdsInventory());
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to update the ad unit.");
    }
  }

  async function deleteUnit(u: AdUnit): Promise<void> {
    if (!window.confirm(`Remove the ad unit "${u.name}"? It will stop showing everywhere.`)) return;
    setError(null);
    try {
      await api.deleteAdUnit(u.id);
      setUnits((prev) => prev.filter((x) => x.id !== u.id));
      setInventory(await api.getAdsInventory());
      setNotice(`Ad unit "${u.name}" removed.`);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to remove the ad unit.");
    }
  }

  const inventoryByPlacement = new Map(inventory.map((row) => [row.placement, row]));

  return (
    <div>
      {error !== null && <ErrorBox message={error} onDismiss={() => setError(null)} />}
      {notice !== null && (
        <p role="status" style={{ background: "#ecfdf5", border: "1px solid #a7f3d0", borderRadius: "6px", padding: "10px 12px" }}>
          {notice}
        </p>
      )}
      <p className="muted">
        Earn from your site with ads from Google AdSense and other networks, or your own house ads.
        Every ad on your site is labelled “Advertisement” and reserves its space before it loads, so
        pages never jump. Ad networks do not report views or clicks to Wordless — the inventory below
        says so plainly instead of guessing.
      </p>

      <section>
        <h2>Settings</h2>
        <label>
          AdSense publisher ID
          <input
            type="text"
            value={publisherId}
            onChange={(e) => setPublisherId(e.target.value)}
            placeholder="ca-pub-1234567890123456"
            autoComplete="off"
          />
        </label>
        <p className="muted">
          Paste it once here, from your AdSense account. Ad units then only need their slot ID.
        </p>
        <label>
          <input type="checkbox" checked={autoAds} onChange={(e) => setAutoAds(e.target.checked)} />{" "}
          AdSense auto ads — let Google place ads on every page by itself
        </label>
        <label>
          Asking visitors about ads
          <select value={consentMode} onChange={(e) => setConsentMode(e.target.value)}>
            <option value="off">Don’t ask — show ads straight away</option>
            <option value="banner">Ask first with a banner</option>
            <option value="strict">Ask first, and don’t count house-ad clicks until they accept</option>
          </select>
        </label>
        <p className="muted">
          With “ask first”, tracking ads wait until the visitor accepts. Your own house ads always
          show — they set no third-party cookies.
        </p>
        <label>
          Media.net customer ID
          <input
            type="text"
            value={medianetId}
            onChange={(e) => setMedianetId(e.target.value)}
            placeholder="8CU…"
            autoComplete="off"
          />
        </label>
        <label>
          Ezoic loader script URL
          <input
            type="text"
            value={ezoicUrl}
            onChange={(e) => setEzoicUrl(e.target.value)}
            placeholder="https://…/ezoic.js"
            autoComplete="off"
          />
        </label>
        <p className="muted">Paste the loader URL from your Ezoic dashboard. Leave it empty if you don’t use Ezoic.</p>
        <label>
          Inside articles — show an ad after every
          <input
            type="number"
            min={1}
            max={20}
            value={inContentAfter}
            onChange={(e) => setInContentAfter(e.target.value)}
          />{" "}
          paragraphs
        </label>
        <label>
          Between posts — show an ad after every
          <input
            type="number"
            min={1}
            max={20}
            value={inFeedEvery}
            onChange={(e) => setInFeedEvery(e.target.value)}
          />{" "}
          posts
        </label>
        <p>
          <button type="button" onClick={() => void saveSettings()} disabled={saving}>
            {saving ? "Saving…" : "Save settings"}
          </button>
        </p>
      </section>

      <section>
        <h2>Ad units</h2>
        {units.length === 0 ? (
          <EmptyState>No ad units yet — add your first one below.</EmptyState>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Name</th>
                <th>Where</th>
                <th>Network</th>
                <th>Format</th>
                <th>Live</th>
                <th aria-label="Actions" />
              </tr>
            </thead>
            <tbody>
              {units.map((u) => (
                <tr key={u.id}>
                  <td>{u.name}</td>
                  <td>{placementLabel(u.placement)}</td>
                  <td>{networkLabel(u.network)}</td>
                  <td>{formatLabel(u.format)}</td>
                  <td>
                    <button type="button" onClick={() => void toggleUnit(u)}>
                      {u.enabled ? "On" : "Off"}
                    </button>
                  </td>
                  <td>
                    <button type="button" onClick={() => startEdit(u)}>
                      Edit
                    </button>{" "}
                    <button type="button" onClick={() => void deleteUnit(u)}>
                      Remove
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <p>
          <button type="button" onClick={startNew}>
            Add an ad unit
          </button>
        </p>
      </section>

      {showForm && (
        <section>
          <h2>{editingId === null ? "New ad unit" : "Edit ad unit"}</h2>
          <label>
            Name
            <input type="text" value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} placeholder="e.g. Header banner" />
          </label>
          <label>
            Where it shows
            <select value={draft.placement} onChange={(e) => setDraft({ ...draft, placement: e.target.value })}>
              {AD_PLACEMENTS.map((p) => (
                <option key={p} value={p}>
                  {placementLabel(p)}
                </option>
              ))}
            </select>
          </label>
          <label>
            Network
            <select value={draft.network} onChange={(e) => setDraft({ ...draft, network: e.target.value })}>
              {Object.entries(AD_NETWORK_LABELS).map(([value, label]) => (
                <option key={value} value={value}>
                  {label}
                </option>
              ))}
            </select>
          </label>
          {draft.network === "adsense" && (
            <>
              <label>
                Slot ID
                <input type="text" value={draft.slot} onChange={(e) => setDraft({ ...draft, slot: e.target.value })} placeholder="Digits from your AdSense ad unit" autoComplete="off" />
              </label>
              <label>
                Format
                <select value={draft.format} onChange={(e) => setDraft({ ...draft, format: e.target.value })}>
                  {Object.entries(AD_FORMAT_LABELS).map(([value, label]) => (
                    <option key={value} value={value}>
                      {label}
                    </option>
                  ))}
                </select>
              </label>
              {draft.format === "fixed" && (
                <>
                  <label>
                    Width (px)
                    <input type="number" min={0} value={draft.width} onChange={(e) => setDraft({ ...draft, width: e.target.value })} />
                  </label>
                  <label>
                    Height (px)
                    <input type="number" min={0} value={draft.height} onChange={(e) => setDraft({ ...draft, height: e.target.value })} />
                  </label>
                </>
              )}
              {draft.format === "in-feed" && (
                <label>
                  Layout key (optional, from AdSense)
                  <input type="text" value={draft.layoutKey} onChange={(e) => setDraft({ ...draft, layoutKey: e.target.value })} autoComplete="off" />
                </label>
              )}
            </>
          )}
          {draft.network === "medianet" && (
            <label>
              Container ID (crid)
              <input type="text" value={draft.slot} onChange={(e) => setDraft({ ...draft, slot: e.target.value })} placeholder="The crid from your Media.net tag" autoComplete="off" />
            </label>
          )}
          {(draft.network === "adsterra" || draft.network === "propeller") && (
            <>
              <label>
                Zone / key
                <input type="text" value={draft.slot} onChange={(e) => setDraft({ ...draft, slot: e.target.value })} autoComplete="off" />
              </label>
              <label>
                Script URL (from the network’s dashboard)
                <input type="text" value={draft.scriptUrl} onChange={(e) => setDraft({ ...draft, scriptUrl: e.target.value })} placeholder="https://…" autoComplete="off" />
              </label>
            </>
          )}
          {draft.network === "ezoic" && (
            <label>
              Script URL (from the Ezoic dashboard)
              <input type="text" value={draft.scriptUrl} onChange={(e) => setDraft({ ...draft, scriptUrl: e.target.value })} placeholder="https://…" autoComplete="off" />
            </label>
          )}
          {draft.network === "generic" && (
            <label>
              Ad code — paste the snippet from any network, as-is
              <textarea value={draft.customCode} onChange={(e) => setDraft({ ...draft, customCode: e.target.value })} rows={5} />
            </label>
          )}
          {draft.network === "house" && (
            <>
              <label>
                Banner image URL
                <input type="text" value={draft.houseImageUrl} onChange={(e) => setDraft({ ...draft, houseImageUrl: e.target.value })} placeholder="https://…" autoComplete="off" />
              </label>
              <label>
                Link — where the banner takes readers
                <input type="text" value={draft.houseLinkUrl} onChange={(e) => setDraft({ ...draft, houseLinkUrl: e.target.value })} placeholder="/your-page or https://…" autoComplete="off" />
              </label>
              <label>
                Short description (for screen readers)
                <input type="text" value={draft.houseAlt} onChange={(e) => setDraft({ ...draft, houseAlt: e.target.value })} />
              </label>
            </>
          )}
          {draft.placement === "in-content" && (
            <label>
              After how many paragraphs (leave empty for the site default)
              <input type="number" min={1} max={20} value={draft.afterParagraphs} onChange={(e) => setDraft({ ...draft, afterParagraphs: e.target.value })} />
            </label>
          )}
          {draft.placement === "in-feed" && (
            <label>
              After how many posts (leave empty for the site default)
              <input type="number" min={1} max={20} value={draft.everyN} onChange={(e) => setDraft({ ...draft, everyN: e.target.value })} />
            </label>
          )}
          <label>
            Show on
            <select value={draft.showOn} onChange={(e) => setDraft({ ...draft, showOn: e.target.value })}>
              <option value="all">Posts and pages</option>
              <option value="posts">Posts only</option>
              <option value="pages">Pages only</option>
            </select>
          </label>
          <label>
            <input type="checkbox" checked={draft.enabled} onChange={(e) => setDraft({ ...draft, enabled: e.target.checked })} />{" "}
            Live — show this ad unit
          </label>
          <p>
            <button type="button" onClick={() => void saveUnit()} disabled={saving}>
              {saving ? "Saving…" : editingId === null ? "Add ad unit" : "Save ad unit"}
            </button>{" "}
            <button type="button" onClick={() => setShowForm(false)}>
              Cancel
            </button>
          </p>
        </section>
      )}

      <section>
        <h2>Where ads show</h2>
        <p className="muted">
          Every placement on your site, and what each ad there is doing. Numbers only appear where
          they are real: ad networks do not send Wordless their view or click counts, so those rows
          say so. House ads show the clicks counted on this site.
        </p>
        {AD_PLACEMENTS.map((p) => {
          const row = inventoryByPlacement.get(p);
          return (
            <div key={p}>
              <h3>{placementLabel(p)}</h3>
              {row === undefined || row.units.length === 0 ? (
                <p className="muted">No ad units here yet.</p>
              ) : (
                <>
                  <p className="muted">{inventorySummary(row)}</p>
                  <ul>
                    {row.units.map((u) => (
                      <li key={u.id}>
                        <strong>{u.name}</strong> — {networkLabel(u.network)} · {formatLabel(u.format)}
                        {u.enabled ? "" : " (off)"}
                        <br />
                        <span className="muted">{reportingLine(row.reporting, u.id) ?? "No reporting yet."}</span>
                      </li>
                    ))}
                  </ul>
                </>
              )}
            </div>
          );
        })}
      </section>

      <section>
        <h2>Per post or page</h2>
        <p className="muted">
          To turn ads off for one post or page, open it in the editor and switch ads off there — the
          choice is saved with the post and does not affect the rest of the site.
        </p>
      </section>
    </div>
  );
}
