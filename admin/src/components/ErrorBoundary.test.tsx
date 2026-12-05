// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { PageErrorBoundary } from "./ErrorBoundary";

function Thrower(): never {
  throw new Error("chunk failed to load");
}

describe("PageErrorBoundary", () => {
  it("shows a retry message instead of a stuck page when a child throws", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const root = createRoot(host);
    const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    try {
      act(() => {
        root.render(
          <PageErrorBoundary resetKey="domains">
            <Thrower />
          </PageErrorBoundary>,
        );
      });
      expect(host.textContent).toContain("This page couldn't load");
      expect(host.textContent).toContain("chunk failed to load");
      expect(host.textContent).toContain("Try again");
      expect(host.textContent).not.toContain("Loading page");
    } finally {
      act(() => root.unmount());
      host.remove();
      errorSpy.mockRestore();
    }
  });

  it("renders the child again after Retry is pressed", () => {
    const host = document.createElement("div");
    document.body.appendChild(host);
    const root = createRoot(host);
    const errorSpy = vi.spyOn(console, "error").mockImplementation(() => {});
    let shouldThrow = true;
    const Flaky = (): React.ReactElement => {
      if (shouldThrow) throw new Error("first load failed");
      return <p>Domains page is here</p>;
    };
    try {
      act(() => {
        root.render(
          <PageErrorBoundary resetKey="domains">
            <Flaky />
          </PageErrorBoundary>,
        );
      });
      expect(host.textContent).toContain("This page couldn't load");
      shouldThrow = false;
      const retry = Array.from(host.querySelectorAll("button")).find((b) => b.textContent === "Try again");
      expect(retry).toBeDefined();
      act(() => {
        retry?.dispatchEvent(new MouseEvent("click", { bubbles: true }));
      });
      expect(host.textContent).toContain("Domains page is here");
    } finally {
      act(() => root.unmount());
      host.remove();
      errorSpy.mockRestore();
    }
  });
});
