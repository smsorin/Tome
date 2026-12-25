// Counts the changes the server has made for this tab (saves, tasks marked done
// or reopened). A view of data from all pages reads `count` in the effect that
// loads it, to load it again: leaving a page saves it, and the next view
// usually asks for its data before that save has arrived.
export const changes = $state({ count: 0 })

// Counts the times the app was shown again or got its connection back (D-049):
// what's on screen may be old by then, so the open view loads its data again.
export const refresh = $state({ count: 0 })
