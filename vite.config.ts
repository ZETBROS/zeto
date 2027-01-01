import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  build: {
    rollupOptions: {
      output: {
        manualChunks(id) {
          const norm = id.replace(/\\/g, "/");
          if (norm.includes("/node_modules/")) {
            if (
              norm.includes("/node_modules/react/") ||
              norm.includes("/node_modules/react-dom/") ||
              norm.includes("/node_modules/scheduler/")
            ) {
              return "vendor-react";
            }
            if (norm.includes("/node_modules/katex/")) return "vendor-katex";
            if (norm.includes("/node_modules/lucide-react/")) return "vendor-icons";
            return undefined;
          }
          if (
            norm.includes("/src/components/automation/") ||
            norm.endsWith("/src/components/AutomationStudio.tsx")
          ) {
            return "feature-automation";
          }
          if (
            norm.includes("/src/components/settings/") ||
            norm.endsWith("/src/components/SettingsModal.tsx")
          ) {
            return "feature-settings";
          }
          if (norm.includes("/src/components/messenger/")) return "feature-messenger";
          if (norm.includes("/src/components/org/")) return "feature-org";
          return undefined;
        },
      },
    },
  },
  server: {
    host: "127.0.0.1",
    port: 4200,
    strictPort: true,
    watch: {
      ignored: ["**/release/**", "**/build/**", "**/data/**", "**/src-tauri/**"],
    },
    proxy: {
      "/api": {
        target: "http://127.0.0.1:4201",
        changeOrigin: true,
      },
    },
  },
});
