/**
 * Ads — small pure helpers for the admin Ads page (docs/v3/10-ads-contract.md).
 * Labels are plain words a site owner would use; the reporting note is
 * honest by design: ad networks do not report impressions or clicks to
 * WORDLESS, so the page says so instead of inventing numbers. Only
 * house ads carry a real counted number.
 */
import type { AdPlacementInventory, AdUnitReporting } from "./types";

/** Placements in the order the page shows them. */
export const AD_PLACEMENTS = [
  "header",
  "in-content",
  "sidebar",
  "footer",
  "in-feed",
  "sticky",
  "floating",
] as const;

export type AdPlacement = (typeof AD_PLACEMENTS)[number];

export const AD_PLACEMENT_LABELS: Record<string, string> = {
  header: "Header",
  "in-content": "Inside articles",
  sidebar: "Sidebar",
  footer: "Footer",
  "in-feed": "Between posts",
  sticky: "Sticky bar",
  floating: "Floating box",
};

export const AD_NETWORK_LABELS: Record<string, string> = {
  adsense: "Google AdSense",
  medianet: "Media.net",
  ezoic: "Ezoic",
  adsterra: "Adsterra",
  propeller: "PropellerAds",
  generic: "Pasted code",
  house: "House ad",
};

export const AD_FORMAT_LABELS: Record<string, string> = {
  responsive: "Responsive",
  "in-article": "In-article",
  "in-feed": "In-feed",
  fixed: "Fixed size",
};

export function placementLabel(placement: string): string {
  return AD_PLACEMENT_LABELS[placement] ?? placement;
}

export function networkLabel(network: string): string {
  return AD_NETWORK_LABELS[network] ?? network;
}

export function formatLabel(format: string): string {
  return AD_FORMAT_LABELS[format] ?? format;
}

/** The reporting line for one unit: a real number only where one
 *  exists (house-ad clicks), otherwise the honest "not reported"
 *  note. Returns `null` when the unit has no reporting row at all. */
export function reportingLine(
  reporting: AdUnitReporting[],
  unitId: number,
): string | null {
  const row = reporting.find((r) => r.unit_id === unitId);
  if (row === undefined) return null;
  if (row.clicks !== null) {
    const clicks = row.clicks === 1 ? "1 click" : `${row.clicks} clicks`;
    return `${clicks} counted on this site. Impressions are not counted.`;
  }
  return row.note;
}

/** One-line summary for a placement row: how many units are live,
 *  and how many of them have any real numbers at all. */
export function inventorySummary(row: AdPlacementInventory): string {
  const live = row.units.filter((u) => u.enabled).length;
  const total = row.units.length;
  const counted = row.reporting.filter((r) => r.clicks !== null).length;
  if (total === 0) return "No ad units here yet.";
  const units = total === 1 ? "1 unit" : `${total} units`;
  const livePart = live === total ? "all live" : `${live} live`;
  const countedPart =
    counted === 0
      ? "no numbers reported by the network"
      : `${counted} with real click counts`;
  return `${units} (${livePart}), ${countedPart}.`;
}
