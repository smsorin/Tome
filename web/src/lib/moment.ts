// Moments on the settings page, in the browser's time zone.

const two = (n: number) => String(n).padStart(2, '0')

/** `10:05:09`, with the date before it if it isn't today. `seconds`: Unix time. */
export function clock(seconds: number, now = new Date()): string {
  const t = new Date(seconds * 1000)
  const time = `${two(t.getHours())}:${two(t.getMinutes())}:${two(t.getSeconds())}`
  if (t.toDateString() === now.toDateString()) return time
  return `${t.getFullYear()}-${two(t.getMonth() + 1)}-${two(t.getDate())} ${time}`
}

/** `in 5 minutes`, `2 hours ago`, `just now`. */
export function relative(seconds: number, now = new Date()): string {
  const away = seconds - now.getTime() / 1000
  const minutes = Math.round(Math.abs(away) / 60)
  if (minutes < 1) return away > 0 ? 'in a moment' : 'just now'
  const [n, unit] =
    minutes < 60 ? [minutes, 'minute'] : minutes < 48 * 60 ? [Math.round(minutes / 60), 'hour'] : [Math.round(minutes / 1440), 'day']
  const text = `${n} ${unit}${n === 1 ? '' : 's'}`
  return away > 0 ? `in ${text}` : `${text} ago`
}
