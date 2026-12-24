// Renders the app icons (public/icons/*.png) from the SVG logo with the
// bundled Chromium. Run by hand after changing the logo: `node scripts/icons.mjs`.
import { writeFileSync } from 'node:fs'
import { chromium } from '@playwright/test'

const lines = '<path d="M9 10h14M9 16h14M9 22h9" stroke="#fff" stroke-width="3" stroke-linecap="round"/>'
// Rounded, like the favicon, for browsers that show icons as they are.
const rounded = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32"><rect width="32" height="32" rx="6" fill="#3b6ea5"/>${lines}</svg>`
// Full-bleed, with the lines inside the safe zone, for launchers that crop
// the icon to their own shape (maskable, iOS).
const square = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="-6 -6 44 44"><rect x="-6" y="-6" width="44" height="44" fill="#3b6ea5"/>${lines}</svg>`

const icons = [
  ['icon-192.png', rounded, 192],
  ['icon-512.png', rounded, 512],
  ['maskable-512.png', square, 512],
  ['apple-touch-icon.png', square, 180],
]

const browser = await chromium.launch()
for (const [name, svg, size] of icons) {
  const page = await browser.newPage({ viewport: { width: size, height: size } })
  await page.setContent(`<style>*{margin:0}svg{display:block;width:${size}px;height:${size}px}</style>${svg}`)
  writeFileSync(new URL(`../public/icons/${name}`, import.meta.url), await page.screenshot({ omitBackground: true }))
  await page.close()
}
await browser.close()
