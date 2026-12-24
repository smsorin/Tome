// Launches the real tracker binary against a throwaway jj copy of the fixture
// graph, for Playwright. Never point this at real notes.
import { spawn, execFileSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, readdirSync, rmSync, utimesSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '../..')
const port = process.env.TRACKER_E2E_PORT ?? '4748'
// A fixed graph directory if the tests need to find it (TRACKER_E2E_GRAPH).
const fixed = process.env.TRACKER_E2E_GRAPH
if (fixed) {
  rmSync(fixed, { recursive: true, force: true })
  mkdirSync(fixed, { recursive: true })
}
const graph = fixed ?? mkdtempSync(join(tmpdir(), 'tracker-e2e-'))
const extraArgs = (process.env.TRACKER_E2E_ARGS ?? '').split(' ').filter(Boolean)
cpSync(join(root, 'tests/fixtures/graph'), graph, { recursive: true })
// Fixed modification times, for the "Recent" page order: everything on
// 1 December, except two pages edited later.
const edited = { 'pages/Write report.md': '2026-12-22T12:00:00Z', 'pages/Fix bike.md': '2026-12-23T09:00:00Z' }
for (const dir of ['pages', 'journals']) {
  for (const name of readdirSync(join(graph, dir))) {
    const time = new Date(edited[`${dir}/${name}`] ?? '2026-12-01T12:00:00Z')
    utimesSync(join(graph, dir, name), time, time)
  }
}
execFileSync('jj', ['git', 'init', '--colocate', '--quiet'], { cwd: graph })

// "Today" is pinned to the same date as the browser clock in e2e/fixtures.ts.
const server = spawn(join(root, 'target/debug/tracker'), [graph, '--port', port, '--today', '2026-12-24', ...extraArgs], {
  stdio: 'inherit',
})
const cleanup = () => rmSync(graph, { recursive: true, force: true })
server.on('exit', (code) => {
  cleanup()
  process.exit(code ?? 0)
})
for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => server.kill('SIGTERM'))
