import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  plugins: [react()],
  resolve: {
    dedupe: ["react", "react-dom"],
  },
  clearScreen: false,
  server: {
    port: 1424,
    strictPort: true,
    watch: {
      // .private 是便携版应用的数据目录（数据库、WebView 缓存），运行中的应用会锁住其中文件，
      // 被监听到会让开发服务器 EBUSY 崩溃
      ignored: ["**/src-tauri/**", "**/.private/**"],
    },
  },
});
