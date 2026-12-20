import { svelte } from '@sveltejs/vite-plugin-svelte'
import tailwindcss from '@tailwindcss/vite'
import { defineConfig } from 'vite'

// The built app is embedded in the binary by crates/vtt-server (`video-to-tab serve`).
// In dev (`npm run dev`), API calls are proxied to a running `video-to-tab serve`.
export default defineConfig({
  plugins: [svelte(), tailwindcss()],
  build: { outDir: '../crates/vtt-server/web', emptyOutDir: true },
  server: {
    proxy: {
      '/api': 'http://127.0.0.1:8737',
      '/files': 'http://127.0.0.1:8737',
    },
  },
})
