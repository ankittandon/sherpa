import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri picks up the dev server from this file.
export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
  build: {
    target: "esnext",
    minify: false,
  },
});
