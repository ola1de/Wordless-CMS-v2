-- WORDLESS v3 Package B, new-plugins builder #1 — Events & Bookings plugin.
--
-- Tables (all site-scoped, `site_id` per contract 02-plugin-manifest.md
-- §3.1; `wl_events_*` prefix):
--   wl_events_calendar          — events with dates, venue, capacity
--                        (capacity -1 = unlimited); status
--                        draft / published / cancelled
--   wl_events_slots    — calendar slots for an event (appointments);
--                        a booking takes one slot; capacity is per slot
--   wl_events_bookings — bookings with a human reference (e.g.
--                        EVT-2026-000123); reminder_sent marks the
--                        reminder mail as queued/sent
-- Reminder + confirmation mail go only through the kernel mail service
-- (templates events.booking-confirmation, events.reminder). Reminders
-- are queued by POST /api/events/:id/remind (no new cron trigger —
-- 5/5 used); the mail queue's own retry sweep delivers them.
-- Additive only.

CREATE TABLE IF NOT EXISTS wl_events_calendar (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  title TEXT NOT NULL DEFAULT '',
  slug TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  venue TEXT NOT NULL DEFAULT '',
  starts_at TEXT NOT NULL DEFAULT '',
  ends_at TEXT NOT NULL DEFAULT '',
  capacity INTEGER NOT NULL DEFAULT -1,
  status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'published', 'cancelled')),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (site_id, slug)
);
CREATE INDEX IF NOT EXISTS idx_wl_events_calendar_site ON wl_events_calendar (site_id, status, starts_at);

CREATE TABLE IF NOT EXISTS wl_events_slots (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  event_id INTEGER NOT NULL,
  starts_at TEXT NOT NULL DEFAULT '',
  ends_at TEXT NOT NULL DEFAULT '',
  capacity INTEGER NOT NULL DEFAULT -1,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_events_slots_event ON wl_events_slots (site_id, event_id, starts_at);

CREATE TABLE IF NOT EXISTS wl_events_bookings (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  event_id INTEGER NOT NULL,
  slot_id INTEGER NOT NULL DEFAULT 0,
  name TEXT NOT NULL DEFAULT '',
  email TEXT NOT NULL DEFAULT '',
  phone TEXT NOT NULL DEFAULT '',
  reference TEXT NOT NULL DEFAULT '',
  status TEXT NOT NULL DEFAULT 'confirmed' CHECK (status IN ('confirmed', 'cancelled')),
  reminder_sent INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  UNIQUE (reference)
);
CREATE INDEX IF NOT EXISTS idx_wl_events_bookings_event ON wl_events_bookings (site_id, event_id, status, created_at);
CREATE INDEX IF NOT EXISTS idx_wl_events_bookings_slot ON wl_events_bookings (slot_id, status);
