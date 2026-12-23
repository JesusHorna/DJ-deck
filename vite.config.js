import { defineConfig } from "vite";

export default defineConfig({
  clearScreen: false,
  server: {
    port: 1426,
    strictPort: true,
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    target: "es2021",
  },
});
