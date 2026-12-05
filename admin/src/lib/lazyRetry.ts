/**
 * Lazy page imports with a retry. A chunk request that fails once
 * (flaky network, a stale deploy, a cold edge) is retried before the
 * page gives up — and when it does give up, the error boundary in
 * App.tsx shows "This page couldn't load — Retry" instead of the
 * spinner hanging forever.
 */
import type { ComponentType, LazyExoticComponent } from "react";
import { lazy } from "react";

export async function importWithRetry<T>(
  importFn: () => Promise<T>,
  retries = 2,
  delayMs = 800,
): Promise<T> {
  let lastError: unknown = null;
  for (let attempt = 0; attempt <= retries; attempt++) {
    try {
      return await importFn();
    } catch (err) {
      lastError = err;
      if (attempt < retries) {
        await new Promise((resolve) => setTimeout(resolve, delayMs * (attempt + 1)));
      }
    }
  }
  throw lastError instanceof Error ? lastError : new Error("Failed to load this page.");
}

/** Drop-in for React.lazy: `lazyPage(() => import("./pages/Domains"))`.
 *  Same inference shape as `lazy` itself — T is read straight off
 *  the module's default export, props and all. */
export function lazyPage<T extends ComponentType<any>>(
  importFn: () => Promise<{ default: T }>,
): LazyExoticComponent<T> {
  return lazy(() => importWithRetry<{ default: T }>(importFn));
}
