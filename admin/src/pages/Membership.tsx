/**
 * Plugins > Membership (WORDLESS v3, Package B — new-plugins #2).
 *
 * Plans, member subscriptions, and the paywall. A plan is priced in
 * naira (stored as kobo on the server); a free plan (price ₦0) needs
 * no checkout. Gating lives on the post itself (`membershipGate` in
 * Writer Studio) — a post setting, not a different editor. Payment
 * is verified server-side from the provider webhook; the browser is
 * never trusted for payment status.
 */
import { useCallback, useEffect, useState } from "react";
import { api } from "../lib/api";
import type { MembershipPlan, MembershipSubscription } from "../lib/types";
import { EmptyState, ErrorBox, Spinner } from "../components/ui";

/** Kobo to naira, Nigerian format: 250000 -> ₦2,500. Kobo only when
 *  the amount is not a whole naira. */
export function formatNaira(minor: number): string {
  const naira = Math.floor(minor / 100);
  const kobo = minor % 100;
  const grouped = naira.toString().replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  return kobo === 0 ? `₦${grouped}` : `₦${grouped}.${String(kobo).padStart(2, "0")}`;
}

const INTERVAL_LABEL: Record<string, string> = {
  monthly: "Monthly",
  yearly: "Yearly",
  one_time: "One-off",
};

export function MembershipPage(): React.ReactElement {
  const [plans, setPlans] = useState<MembershipPlan[]>([]);
  const [subs, setSubs] = useState<MembershipSubscription[]>([]);
  const [activeMembers, setActiveMembers] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [name, setName] = useState("");
  const [priceNaira, setPriceNaira] = useState("2500");
  const [interval, setInterval] = useState("monthly");
  const [description, setDescription] = useState("");

  const load = useCallback(async () => {
    try {
      const [p, s] = await Promise.all([
        api.listMembershipPlans(),
        api.listMembershipSubscriptions(),
      ]);
      setPlans(p.plans);
      setSubs(s.subscriptions);
      setActiveMembers(s.activeMembers);
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to load membership.");
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    void load();
  }, [load]);

  async function createPlan(e: React.FormEvent): Promise<void> {
    e.preventDefault();
    const priceMinor = Math.round(Number(priceNaira) * 100);
    if (name.trim() === "" || Number.isNaN(priceMinor) || priceMinor < 0) {
      setError("Give the plan a name and a price in naira (0 for a free plan).");
      return;
    }
    setSaving(true);
    setError(null);
    try {
      await api.createMembershipPlan({
        name: name.trim(),
        priceMinor,
        interval,
        description: description.trim(),
      });
      setNotice(`Plan “${name.trim()}” created.`);
      setName("");
      setPriceNaira("2500");
      setDescription("");
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to create the plan.");
    } finally {
      setSaving(false);
    }
  }

  async function togglePlan(plan: MembershipPlan): Promise<void> {
    try {
      await api.updateMembershipPlan(plan.id, { active: !plan.active });
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to update the plan.");
    }
  }

  async function cancelSub(sub: MembershipSubscription): Promise<void> {
    if (!window.confirm(`Cancel ${sub.memberName}’s ${sub.planName} subscription?`)) return;
    try {
      await api.cancelMembershipSubscription(sub.id);
      setNotice(`Cancelled ${sub.memberName}’s subscription.`);
      await load();
    } catch (err) {
      setError(err instanceof Error ? err.message : "Failed to cancel the subscription.");
    }
  }

  if (loading) return <Spinner />;

  return (
    <div>
      {error !== null && <ErrorBox message={error} onDismiss={() => setError(null)} />}
      {notice !== null && (
        <p className="notice" role="status">
          {notice} <button type="button" onClick={() => setNotice(null)}>Dismiss</button>
        </p>
      )}

      <section>
        <h2>Members</h2>
        <p className="muted">
          {activeMembers} active member{activeMembers === 1 ? "" : "s"} right now. A member is anyone with
          an active subscription — free or paid.
        </p>
        {subs.length === 0 ? (
          <EmptyState>No subscriptions yet. Members appear here once someone joins a plan.</EmptyState>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Member</th>
                <th>Plan</th>
                <th>Status</th>
                <th>Ends</th>
                <th>Provider</th>
                <th aria-label="Actions" />
              </tr>
            </thead>
            <tbody>
              {subs.map((s) => (
                <tr key={s.id}>
                  <td>
                    {s.memberName}
                    <br />
                    <span className="muted">{s.memberEmail}</span>
                  </td>
                  <td>
                    {s.planName} ({formatNaira(s.priceMinor)})
                  </td>
                  <td>{s.status}</td>
                  <td>{s.endsAt === "" ? "Never" : new Date(s.endsAt).toLocaleDateString("en-NG", { day: "numeric", month: "short", year: "numeric" })}</td>
                  <td>{s.provider === "" ? "Free" : s.provider}</td>
                  <td>
                    {s.status === "active" && (
                      <button type="button" onClick={() => void cancelSub(s)}>
                        Cancel
                      </button>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      <section>
        <h2>Plans</h2>
        {plans.length === 0 ? (
          <EmptyState>No plans yet. Create the first one below.</EmptyState>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Plan</th>
                <th>Price</th>
                <th>Billing</th>
                <th>Status</th>
                <th aria-label="Actions" />
              </tr>
            </thead>
            <tbody>
              {plans.map((p) => (
                <tr key={p.id}>
                  <td>
                    {p.name}
                    {p.description !== "" && (
                      <>
                        <br />
                        <span className="muted">{p.description}</span>
                      </>
                    )}
                  </td>
                  <td>{formatNaira(p.priceMinor)}</td>
                  <td>{INTERVAL_LABEL[p.interval] ?? p.interval}</td>
                  <td>{p.active ? "Active" : "Inactive"}</td>
                  <td>
                    <button type="button" onClick={() => void togglePlan(p)}>
                      {p.active ? "Deactivate" : "Activate"}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </section>

      <section>
        <h2>New plan</h2>
        <p className="muted">
          Paid plans are checked out through Paystack or Flutterwave and verified server-side from the
          provider webhook — never from the browser. A free plan (₦0) activates immediately, no checkout.
        </p>
        <form onSubmit={(e) => void createPlan(e)} className="form-grid">
          <label>
            Plan name
            <input value={name} onChange={(e) => setName(e.target.value)} maxLength={100} placeholder="e.g. Premium" />
          </label>
          <label>
            Price (₦ per period)
            <input
              value={priceNaira}
              onChange={(e) => setPriceNaira(e.target.value)}
              type="number"
              min="0"
              step="1"
            />
          </label>
          <label>
            Billing period
            <select value={interval} onChange={(e) => setInterval(e.target.value)}>
              <option value="monthly">Monthly</option>
              <option value="yearly">Yearly</option>
              <option value="one_time">One-off</option>
            </select>
          </label>
          <label>
            Description (shown on the plans page)
            <input value={description} onChange={(e) => setDescription(e.target.value)} maxLength={500} />
          </label>
          <button type="submit" disabled={saving}>
            {saving ? "Creating…" : "Create plan"}
          </button>
        </form>
      </section>
    </div>
  );
}
