-- WORDLESS v3 — 0024 Membership (new-plugins builder #2).
-- First-class Membership plugin (slug "membership"): plans + paid
-- subscriptions with server-side payment verification (Paystack /
-- Flutterwave / Stripe HMAC via wordless-commerce — the browser is
-- never trusted for payment status). Post gating rides on
-- wp_postmeta `_wl_membership` (a post setting, not a different
-- editor): value "members" = any active subscription, or a plan slug
-- = an active subscription to that plan. No new cron trigger: expired
-- subscriptions are treated as expired on read, and the member
-- dashboard lists them; no sweep is needed.
-- Additive only. Same DDL is embedded in plugins/membership/wordless.json
-- (activation runs the manifest migration; wrangler applies this file).

CREATE TABLE IF NOT EXISTS wl_membership_plans (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  name TEXT NOT NULL,
  slug TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  price_minor INTEGER NOT NULL DEFAULT 0,
  currency TEXT NOT NULL DEFAULT 'NGN',
  interval TEXT NOT NULL DEFAULT 'monthly' CHECK (interval IN ('monthly', 'yearly', 'one_time')),
  duration_days INTEGER,
  active INTEGER NOT NULL DEFAULT 1,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (site_id, slug)
);
CREATE INDEX IF NOT EXISTS idx_wl_membership_plans_site ON wl_membership_plans (site_id, active);

CREATE TABLE IF NOT EXISTS wl_membership_subscriptions (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  user_id INTEGER NOT NULL,
  plan_id INTEGER NOT NULL,
  provider TEXT NOT NULL DEFAULT '',
  reference TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'active', 'cancelled', 'expired')),
  starts_at TEXT,
  ends_at TEXT,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS idx_wl_membership_subs_ref ON wl_membership_subscriptions (reference) WHERE reference <> '';
CREATE INDEX IF NOT EXISTS idx_wl_membership_subs_user ON wl_membership_subscriptions (site_id, user_id, status);
CREATE INDEX IF NOT EXISTS idx_wl_membership_subs_plan ON wl_membership_subscriptions (site_id, plan_id, status);
