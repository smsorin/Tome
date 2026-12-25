import { svelte } from '@sveltejs/vite-plugin-svelte'
import { svelteTesting } from '@testing-library/svelte/vite'
import { VitePWA } from 'vite-plugin-pwa'
import { defineConfig } from 'vitest/config'

// Installable app (O2) whose shell works offline (O3): the service worker
// precaches the built files and answers navigations with index.html. It
// leaves /api alone; the app keeps its own copies of API data (lib/offline.ts).
// Everything is same-origin; Workbox's runtime is emitted into dist/.
const pwa = VitePWA({
  registerType: 'prompt', // never reload by itself (lib/update.svelte.ts)
  injectRegister: false, // registered in main.ts
  includeAssets: ['favicon.svg', 'icons/apple-touch-icon.png'],
  manifest: {
    name: 'Tracker',
    short_name: 'Tracker',
    description: 'Notes, journals and tasks',
    start_url: '/today',
    scope: '/',
    display: 'standalone',
    background_color: '#ffffff',
    theme_color: '#3b6ea5',
    icons: [
      { src: '/icons/icon-192.png', sizes: '192x192', type: 'image/png' },
      { src: '/icons/icon-512.png', sizes: '512x512', type: 'image/png' },
      { src: '/icons/maskable-512.png', sizes: '512x512', type: 'image/png', purpose: 'maskable' },
    ],
  },
  // The worker is src/sw.ts, which also sends waiting edits (D-049).
  strategies: 'injectManifest',
  srcDir: 'src',
  filename: 'sw.ts',
  injectManifest: { globPatterns: ['**/*.{js,css,html,svg,png,woff2}'] },
})

// Dev: `npm run dev` serves the UI with hot reload and proxies the API to the
// Rust server (`make dev-server`, port 4747). Release: `npm run build` writes
// dist/, which the tracker binary embeds.
export default defineConfig({
  plugins: [svelte(), svelteTesting(), ...(process.env.VITEST ? [] : [pwa])],
  server: {
    proxy: {
      '/api': 'http://127.0.0.1:4747',
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
  test: {
    environment: 'jsdom',
    include: ['src/**/*.test.ts'],
    setupFiles: ['src/test-setup.ts'],
    coverage: {
      provider: 'v8',
      include: ['src/**/*.{ts,svelte}'],
      exclude: [
        'src/**/*.test.ts',
        'src/test-setup.ts',
        // Generated from Rust by ts-rs (types only).
        'src/lib/bindings/**',
        // Entry point: only mounts <App>; exercised by the Playwright visual tests.
        'src/main.ts',
      ],
      // Policy is line coverage (CLAUDE.md). Branch counts on compiled .svelte
      // output include compiler-generated branches, so they're reported, not enforced.
      thresholds: { lines: 95, statements: 95, functions: 95 },
      reporter: ['text', 'html'],
    },
  },
})
