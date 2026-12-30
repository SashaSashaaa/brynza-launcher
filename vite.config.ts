import react from "@vitejs/plugin-react";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: { port: 1420, strictPort: true, watch: { ignored: ["**/src-tauri/**", "**/target/**"] } },
  // Найстаріший WebKit, з яким працює Tauri на macOS 10.15.
  // Без вбудованих data:-шрифтів: їх блокує CSP.
  build: { target: ["safari15", "chrome105"], assetsInlineLimit: 0 },
});
