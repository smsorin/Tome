import { svelte } from '@sveltejs/vite-plugin-svelte'
import { svelteTesting } from '@testing-library/svelte/vite'
import { defineConfig } from 'vitest/config'

// Dev: `npm run dev` serves the UI with hot reload and proxies the API to the
// Rust server (`make dev-server`, port 4747). Release: `npm run build` writes
// dist/, which the tracker binary embeds.
export default defineConfig({
  plugins: [svelte(), svelteTesting()],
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
