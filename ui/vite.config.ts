import { svelte } from '@sveltejs/vite-plugin-svelte'
import tailwindcss from '@tailwindcss/vite'
import { defineConfig } from 'vite'

// The built app is served by the Python server (`video-to-tab serve`).
// In dev (`npm run dev`), API calls are proxied to it.
export default defineConfig({
  plugins: [svelte(), tailwindcss()],
  build: { outDir: '../src/video_to_tab/web', emptyOutDir: true },
  server: {
    proxy: {
      '/api': 'http://127.0.0.1:8737',
      '/files': 'http://127.0.0.1:8737',
    },
  },
})
