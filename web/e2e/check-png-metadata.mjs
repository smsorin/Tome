// Guards the screenshot baselines against metadata (timestamps, text, colour
// profiles, ...) so that a changed file in version control always means
// changed pixels. Only the chunks needed to describe the image are allowed.
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'

const ALLOWED = new Set(['IHDR', 'PLTE', 'tRNS', 'IDAT', 'IEND'])
const root = join(import.meta.dirname, '__screenshots__')

function* pngs(dir) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name)
    if (entry.isDirectory()) yield* pngs(path)
    else if (entry.name.endsWith('.png')) yield path
  }
}

let bad = 0
for (const file of pngs(root)) {
  const data = readFileSync(file)
  for (let i = 8; i < data.length; ) {
    const length = data.readUInt32BE(i)
    const type = data.toString('latin1', i + 4, i + 8)
    if (!ALLOWED.has(type)) {
      console.error(`${file}: unexpected PNG chunk ${type}`)
      bad++
    }
    i += 12 + length
  }
}
if (bad) process.exit(1)
