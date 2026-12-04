import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";

/**
 * Vitest config (P2, closes P1 open item 15).
 *
 * `src/lib/builderHistory.test.ts` is a `node:test` file — its header
 * says so, and it runs with `node --test`. Vitest collects it anyway
 * and reports its suite as failed, which made `npm test` red for a
 * passing file. It is excluded here, NOT deleted: it still runs under
 * `node --test admin/src/lib/builderHistory.test.ts`.
 */
export default defineConfig({
  plugins: [react()],
  test: {
    exclude: [
      "**/node_modules/**",
      "**/dist/**",
      "src/lib/builderHistory.test.ts",
    ],
  },
});
