import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vitest/config";

export default defineConfig(({ mode }) => ({
  plugins: [svelte()],
  envPrefix: ["VITE_", "TAURI_ENV_PLATFORM"],
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**"] } },
  build: { target: ["es2022", "safari16"] },
  resolve: mode === "test" ? { conditions: ["browser"] } : {},
  test: { environment: "jsdom" }
}));
