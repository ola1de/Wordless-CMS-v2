import { describe, expect, it } from "vitest";
import {
  formatVoteCount,
  pollBlockComment,
  pollChoiceLabel,
  pollIsClosed,
  pollPercentage,
  pollShortcode,
  pollStatusLabel,
  pollVisibilityLabel,
  validatePollDraft,
} from "./polls";
import type { WordlessPoll } from "./types";

function poll(over: Partial<WordlessPoll>): WordlessPoll {
  return {
    id: 1,
    question: "Tea or coffee?",
    description: "",
    choice: "single",
    status: "published",
    allowChange: false,
    resultsVisibility: "after_vote",
    endsAt: null,
    options: [],
    createdAt: "2026-12-05T00:00:00Z",
    updatedAt: "2026-12-05T00:00:00Z",
    ...over,
  };
}

describe("pollPercentage", () => {
  it("is zero when nobody has voted", () => {
    expect(pollPercentage(0, 0)).toBe(0);
    expect(pollPercentage(5, 0)).toBe(0);
  });

  it("rounds to one decimal", () => {
    expect(pollPercentage(1, 3)).toBe(33.3);
    expect(pollPercentage(2, 3)).toBe(66.7);
    expect(pollPercentage(1, 2)).toBe(50);
  });

  it("can pass 100 for multiple-choice polls", () => {
    // Each person may pick more than one answer, so shares are
    // measured against people, not answers — two answers can both
    // sit above 50%.
    expect(pollPercentage(8, 10)).toBe(80);
    expect(pollPercentage(7, 10)).toBe(70);
  });
});

describe("pollIsClosed", () => {
  it("is closed by status", () => {
    expect(pollIsClosed(poll({ status: "closed" }))).toBe(true);
    expect(pollIsClosed(poll({ status: "published" }))).toBe(false);
  });

  it("is closed after the end date", () => {
    const now = new Date("2026-12-06T12:00:00Z");
    expect(pollIsClosed(poll({ endsAt: "2026-12-05" }), now)).toBe(true);
    expect(pollIsClosed(poll({ endsAt: "2026-12-07" }), now)).toBe(false);
  });

  it("treats a bare end date as the end of that day", () => {
    const morning = new Date("2026-12-05T09:00:00Z");
    expect(pollIsClosed(poll({ endsAt: "2026-12-05" }), morning)).toBe(false);
  });
});

describe("labels", () => {
  it("uses plain words", () => {
    expect(pollStatusLabel("published")).toBe("Open");
    expect(pollStatusLabel("closed")).toBe("Closed");
    expect(pollStatusLabel("draft")).toBe("Draft");
    expect(pollChoiceLabel("single")).toBe("Pick one");
    expect(pollChoiceLabel("multiple")).toBe("Pick more than one");
    expect(pollVisibilityLabel("always")).toBe("Results shown to everyone");
    expect(pollVisibilityLabel("after_vote")).toBe("Results shown after voting");
    expect(pollVisibilityLabel("after_close")).toBe("Results shown once voting closes");
  });
});

describe("formatVoteCount", () => {
  it("pluralises", () => {
    expect(formatVoteCount(0)).toBe("0 votes");
    expect(formatVoteCount(1)).toBe("1 vote");
    expect(formatVoteCount(12)).toBe("12 votes");
  });
});

describe("insert forms", () => {
  it("builds the shortcode and the Writer block", () => {
    expect(pollShortcode(12)).toBe('[poll id="12"]');
    expect(pollBlockComment(12)).toBe('<!-- wp:poll {"pollId":12} /-->');
  });
});

describe("validatePollDraft", () => {
  it("needs a question and two answers", () => {
    expect(validatePollDraft("", [{ label: "Tea" }, { label: "Coffee" }])).toBe(
      "Write the question first.",
    );
    expect(validatePollDraft("Tea or coffee?", [{ label: "Tea" }])).toBe(
      "Add at least 2 answers.",
    );
    expect(
      validatePollDraft("Tea or coffee?", [{ label: "Tea" }, { label: "Coffee" }]),
    ).toBeNull();
  });

  it("caps the question and the answers", () => {
    expect(validatePollDraft("x".repeat(201), [{ label: "Tea" }, { label: "Coffee" }])).toBe(
      "Keep the question under 200 characters.",
    );
    expect(
      validatePollDraft("Tea or coffee?", [{ label: "x".repeat(121) }, { label: "Coffee" }]),
    ).toBe("Keep each answer under 120 characters.");
    const many = Array.from({ length: 11 }, (_, i) => ({ label: `Answer ${i}` }));
    expect(validatePollDraft("Tea or coffee?", many)).toBe("No more than 10 answers.");
  });
});
