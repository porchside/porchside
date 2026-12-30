import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [svelte()],
  // The server doesn't allow fonts that are written into the page itself.
  build: { assetsInlineLimit: 0 },
  // Run the server on port 8080 while working on the interface.
  server: { proxy: { "/api": { target: "http://localhost:8080", ws: true } } },
});
