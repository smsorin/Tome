// Launches the real tracker binary against a throwaway jj copy of the fixture
// graph, for Playwright. Never point this at real notes.
import { spawn, execFileSync } from 'node:child_process'
import { cpSync, mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const root = resolve(import.meta.dirname, '../..')
const port = process.env.TRACKER_E2E_PORT ?? '4748'
const graph = mkdtempSync(join(tmpdir(), 'tracker-e2e-'))
cpSync(join(root, 'tests/fixtures/graph'), graph, { recursive: true })
execFileSync('jj', ['git', 'init', '--colocate', '--quiet'], { cwd: graph })

const server = spawn(join(root, 'target/debug/tracker'), [graph, '--port', port], {
  stdio: 'inherit',
})
const cleanup = () => rmSync(graph, { recursive: true, force: true })
server.on('exit', (code) => {
  cleanup()
  process.exit(code ?? 0)
})
for (const sig of ['SIGINT', 'SIGTERM']) process.on(sig, () => server.kill('SIGTERM'))
