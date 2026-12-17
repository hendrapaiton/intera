import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import { resolve } from "node:path";

// Keputusan tetap (plan Task 7): lib-mode ES, satu bundle hashed di
// web/dist/islands/, manifest Vite untuk resolusi server.
export default defineConfig({
  plugins: [react()],
  build: {
    manifest: true,
    outDir: "dist/islands",
    emptyOutDir: true,
    cssCodeSplit: false,
    lib: {
      entry: resolve(__dirname, "src/islands/main.tsx"),
      formats: ["es"],
    },
    rollupOptions: {
      output: {
        entryFileNames: "[name]-[hash].js",
        chunkFileNames: "[name]-[hash].js",
        assetFileNames: "[name]-[hash][extname]",
      },
    },
  },
  test: {
    environment: "jsdom",
  },
});
