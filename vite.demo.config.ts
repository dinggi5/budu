import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { resolve } from "node:path";

const root = resolve(__dirname, "demo");
const bridge = resolve(root, "bridge.ts");

export default defineConfig({
  root,
  base: "./",
  publicDir: resolve(__dirname, "public"),
  define: {
    "import.meta.env.BUDU_BROWSER_DEMO": "true",
    "import.meta.env.BUDU_DEMO_APPROVAL_INPUT": JSON.stringify("budu-demo"),
  },
  plugins: [react(), tailwindcss()],
  resolve: {
    alias: {
      "@": resolve(__dirname, "src"),
      "@tauri-apps/api/core": resolve(root, "commands.ts"),
      "@tauri-apps/api/event": bridge,
      "@tauri-apps/api/window": bridge,
      "@tauri-apps/api/app": bridge,
      "@tauri-apps/plugin-opener": bridge,
    },
  },
  build: {
    outDir: resolve(__dirname, "docs/demo"),
    emptyOutDir: true,
    rollupOptions: {
      output: { manualChunks: { react: ["react", "react-dom/client"], motion: ["framer-motion"] } },
    },
  },
});
