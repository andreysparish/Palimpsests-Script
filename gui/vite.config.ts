import { defineConfig } from "vite";

// The window's shell expects the page on a fixed port while it is being worked on.
export default defineConfig({
  clearScreen: false,
  // Relative, so that the built page opens from a file as well as from the shell.
  base: "./",
  // JSX is turned into calls by the bundler itself: nothing else is needed for it.
  esbuild: { jsx: "automatic" },
  server: {
    port: 1430,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**", "**/core/**"] },
  },
});
