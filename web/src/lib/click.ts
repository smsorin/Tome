/** Starts editing on a click, unless it was on a link or ended a text selection. */
export function clickToEdit(event: MouseEvent, edit: () => void) {
  if ((event.target as Element).closest('a')) return
  if (window.getSelection()?.toString()) return
  edit()
}
