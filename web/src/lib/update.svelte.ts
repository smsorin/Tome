// A new version of the app is installed and waits for a reload. Set by the
// service worker registration in main.ts. Never reloads on its own, so an
// update can't interrupt typing.

export const update = $state({ ready: false, apply: () => {} })
