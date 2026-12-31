import { svelte } from '@sveltejs/vite-plugin-svelte'
import tailwindcss from '@tailwindcss/vite'
import { defineConfig, type Plugin } from 'vite'
import { APP_NAME, TAGLINE } from './src/lib/brand.ts'

// The app name lives in src/lib/brand.ts: put it in index.html (%APP_NAME%) and in the web
// app manifest (served in dev, emitted at build).
function brand(): Plugin {
  const manifest = JSON.stringify(
    {
      name: APP_NAME,
      short_name: APP_NAME,
      description: TAGLINE,
      start_url: '/',
      display: 'standalone',
      background_color: '#161513',
      theme_color: '#161513',
      icons: [
        { src: '/icon-192.png', sizes: '192x192', type: 'image/png', purpose: 'any maskable' },
        { src: '/icon-512.png', sizes: '512x512', type: 'image/png', purpose: 'any maskable' },
        { src: '/icon.svg', sizes: 'any', type: 'image/svg+xml', purpose: 'any maskable' },
      ],
    },
    null,
    2,
  )
  return {
    name: 'brand',
    transformIndexHtml: (html) => html.replaceAll('%APP_NAME%', APP_NAME),
    configureServer(server) {
      server.middlewares.use('/manifest.webmanifest', (_req, res) => {
        res.setHeader('Content-Type', 'application/manifest+json')
        res.end(manifest)
      })
    },
    generateBundle() {
      this.emitFile({ type: 'asset', fileName: 'manifest.webmanifest', source: manifest })
    },
  }
}

// The built app is embedded in the binary by crates/vtt-server (`pickpocket serve`).
// In dev (`npm run dev`), API calls are proxied to a running `pickpocket serve`.
const api = process.env.VTT_API ?? 'http://127.0.0.1:8737'

export default defineConfig({
  plugins: [svelte(), tailwindcss(), brand()],
  build: { outDir: '../crates/vtt-server/web', emptyOutDir: true },
  server: {
    proxy: {
      '/api': api,
      '/files': api,
    },
  },
})
