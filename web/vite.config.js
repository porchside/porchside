import { svelte } from "@sveltejs/vite-plugin-svelte";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [svelte()],
  // Run the server on port 8080 while working on the interface.
  server: { proxy: { "/api": { target: "http://localhost:8080", ws: true } } },
});
