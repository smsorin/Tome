import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

// Dev: `npm run dev` serves the UI with hot reload and proxies the API to the
// Rust server (`make dev-server`, port 4747). Release: `npm run build` writes
// dist/, which the tracker binary embeds.
export default defineConfig({
  plugins: [svelte()],
  server: {
    proxy: {
      '/api': 'http://127.0.0.1:4747',
    },
  },
  build: {
    outDir: 'dist',
    emptyOutDir: true,
  },
})
