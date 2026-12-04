-- WORDLESS v3 — 0026 Notifications centre (new-plugins builder #2).
-- Kernel service (not a plugin): one in-dashboard inbox for
-- everything — comment awaiting moderation, new order, new
-- subscription, failed mail, plugin update — with an email digest
-- via the kernel Mail service (template core.notification-digest).
-- The kernel inbox is its own table: Socio already owns
-- wl_notifications (migration 0013_p7, per-user social
-- notifications with no site_id and no message body), and kernel
-- rows need site_id, a title/body/link and digest state, so reusing
-- that table would mix ownership. The wl_mail_queue.notified flag
-- lets the scheduled sweep notify once per failed mail instead of
-- once per 5-minute tick.
-- Additive only.

CREATE TABLE IF NOT EXISTS wl_kernel_notifications (
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  site_id INTEGER NOT NULL DEFAULT 1,
  user_id INTEGER NOT NULL DEFAULT 0,
  kind TEXT NOT NULL,
  title TEXT NOT NULL,
  body TEXT NOT NULL DEFAULT '',
  link TEXT NOT NULL DEFAULT '',
  object_type TEXT NOT NULL DEFAULT '',
  object_id INTEGER NOT NULL DEFAULT 0,
  read_at TEXT,
  digest_sent_at TEXT,
  created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_wl_kernel_notifications_site ON wl_kernel_notifications (site_id, user_id, read_at, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_wl_kernel_notifications_kind ON wl_kernel_notifications (site_id, kind, created_at DESC);

ALTER TABLE wl_mail_queue ADD COLUMN notified INTEGER NOT NULL DEFAULT 0;
