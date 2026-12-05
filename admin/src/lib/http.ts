/**
 * fetch with a hard stop. A request that never answers must surface
 * an error instead of leaving the page on a skeleton forever (the
 * Domains page hung exactly this way). The caller's own signal is
 * respected; the timeout only adds its own abort.
 */

export class TimeoutError extends Error {
  constructor(timeoutMs: number) {
    super(`Request timed out after ${Math.round(timeoutMs / 1000)}s.`);
    this.name = "TimeoutError";
  }
}

export function isTimeoutError(err: unknown): boolean {
  return err instanceof TimeoutError || (err instanceof Error && err.name === "TimeoutError");
}

/** Run `fetch` with an AbortController that fires after `timeoutMs`.
 *  The abort reason is a TimeoutError, so callers can tell a stall
 *  from a refused connection. */
export async function fetchWithTimeout(
  input: string,
  init: RequestInit | undefined,
  timeoutMs: number,
  fetchFn: typeof fetch = fetch,
): Promise<Response> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(new TimeoutError(timeoutMs)), timeoutMs);
  // A caller-supplied signal still aborts: chain it onto ours.
  const callerSignal = init?.signal ?? null;
  const onCallerAbort = (): void => controller.abort(callerSignal !== null ? callerSignal.reason : undefined);
  if (callerSignal !== null) {
    if (callerSignal.aborted) {
      clearTimeout(timer);
      throw callerSignal.reason instanceof Error ? callerSignal.reason : new Error("Aborted");
    }
    callerSignal.addEventListener("abort", onCallerAbort, { once: true });
  }
  try {
    return await fetchFn(input, { ...init, signal: controller.signal });
  } catch (err) {
    if (controller.signal.aborted && controller.signal.reason instanceof TimeoutError) {
      throw controller.signal.reason;
    }
    throw err;
  } finally {
    clearTimeout(timer);
    callerSignal?.removeEventListener("abort", onCallerAbort);
  }
}
