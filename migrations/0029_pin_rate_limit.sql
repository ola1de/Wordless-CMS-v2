-- WORDLESS v3 integration pass — PIN brute-force rate limit.
--
-- Additive only: one new table; no existing table is altered and no
-- existing row is touched. A wrong PIN is counted per card (site +
-- admission number + term + session). After 5 wrong PINs the card
-- locks for 15 minutes; while locked the checker still answers the
-- same 404 as a wrong PIN or an unpublished card, so a lockout leaks
-- nothing. A correct PIN clears the count. The lockout is a
-- best-effort D1 row, not a security boundary on its own: the PIN
-- is still 6 digits with a 5-use limit, and the checker's 404s stay
-- indistinguishable by design.
CREATE TABLE IF NOT EXISTS wl_edu_pin_attempts (
  site_id INTEGER NOT NULL,
  admission_number TEXT NOT NULL,
  term TEXT NOT NULL,
  session TEXT NOT NULL,
  failed_count INTEGER NOT NULL DEFAULT 0,
  locked_until TEXT,
  updated_at TEXT NOT NULL,
  PRIMARY KEY (site_id, admission_number, term, session)
);
