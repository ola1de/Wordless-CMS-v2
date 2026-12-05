/**
 * Poll helpers (WORDLESS v3, Package B — Polls plugin).
 *
 * Pure functions only, so the admin page and the tests share one
 * source of truth. The server enforces the same rules (see
 * `wordless-polls`); these helpers keep the admin page honest
 * before anything is sent.
 */
import type { PollChoice, PollResultsVisibility, PollStatus, WordlessPoll } from "./types";

export const POLL_MIN_OPTIONS = 2;
export const POLL_MAX_OPTIONS = 10;
export const POLL_MAX_QUESTION = 200;
export const POLL_MAX_OPTION_LABEL = 120;

/** Share of the vote, one decimal place. Zero votes, zero percent. */
export function pollPercentage(votes: number, totalBallots: number): number {
  if (totalBallots <= 0) return 0;
  return Math.round((votes / totalBallots) * 1000) / 10;
}

/** A poll is closed when its status says so, or its end date passed. */
export function pollIsClosed(poll: Pick<WordlessPoll, "status" | "endsAt">, now = new Date()): boolean {
  if (poll.status === "closed") return true;
  if (!poll.endsAt) return false;
  // A bare date ("2026-12-20") means the end of that day.
  const raw = poll.endsAt.length === 10 ? `${poll.endsAt}T23:59:59Z` : poll.endsAt;
  const ends = new Date(raw);
  if (Number.isNaN(ends.getTime())) return false;
  return now >= ends;
}

export function pollStatusLabel(status: PollStatus): string {
  if (status === "published") return "Open";
  if (status === "closed") return "Closed";
  return "Draft";
}

export function pollChoiceLabel(choice: PollChoice): string {
  return choice === "multiple" ? "Pick more than one" : "Pick one";
}

export function pollVisibilityLabel(visibility: PollResultsVisibility): string {
  if (visibility === "always") return "Results shown to everyone";
  if (visibility === "after_vote") return "Results shown after voting";
  return "Results shown once voting closes";
}

export function formatVoteCount(votes: number): string {
  return votes === 1 ? "1 vote" : `${votes} votes`;
}

/** `[poll id="12"]` — paste it into any post or page. */
export function pollShortcode(id: number): string {
  return `[poll id="${id}"]`;
}

/** `<!-- wp:poll {"pollId":12} /-->` — the Writer block form. */
export function pollBlockComment(id: number): string {
  return `<!-- wp:poll {"pollId":${id}} /-->`;
}

/**
 * Client-side check mirroring the server's rules. Returns the first
 * problem in plain words, or null when the draft is fine to send.
 */
export function validatePollDraft(
  question: string,
  options: { label: string }[],
): string | null {
  const q = question.trim();
  if (q === "") return "Write the question first.";
  if (q.length > POLL_MAX_QUESTION) return `Keep the question under ${POLL_MAX_QUESTION} characters.`;
  const labels = options.map((o) => o.label.trim()).filter((l) => l !== "");
  if (labels.length < POLL_MIN_OPTIONS) return `Add at least ${POLL_MIN_OPTIONS} answers.`;
  if (labels.length > POLL_MAX_OPTIONS) return `No more than ${POLL_MAX_OPTIONS} answers.`;
  if (labels.some((l) => l.length > POLL_MAX_OPTION_LABEL)) {
    return `Keep each answer under ${POLL_MAX_OPTION_LABEL} characters.`;
  }
  return null;
}
