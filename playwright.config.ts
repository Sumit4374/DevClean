import { defineConfig } from "@playwright/test";
export default defineConfig({
  testDir: "tests",
  use: {
    baseURL: "http://127.0.0.1:4198",
    channel: "chrome",
    viewport: { width: 1320, height: 860 },
  },
  webServer: {
    command: "pnpm exec vite preview --host 127.0.0.1 --port 4198",
    url: "http://127.0.0.1:4198",
    reuseExistingServer: true,
  },
});
