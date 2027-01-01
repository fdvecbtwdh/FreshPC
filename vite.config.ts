import { defineConfig } from "vite";

// Tauri 开发/构建配置：固定 1420 端口，产物输出到 dist/（会被内嵌进 exe）。
export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    target: "es2022",
    outDir: "dist",
    emptyOutDir: true,
    minify: "esbuild",
    sourcemap: false,
  },
});
