# 002: The Tasks page misses the edit just made

- **Found:** 2026-12-25, while looking into a task the user didn't find on the Tasks page. (What the user had opened was probably the empty start page, see D-047.)
- **Status:** fixed (2026-12-25), with regression tests.
- **Area:** `web/src/components/TasksPage.svelte`, `web/src/lib/api.ts`.

## Symptoms
Make a page a task and go straight to Tasks: it isn't listed until the page is reloaded or opened again. The same goes for a changed deadline, or a task just marked done.

## Root cause
Leaving a page saves it, but the Tasks page asks for its list at the same moment. The save takes longer (jj runs first), so the list is from before it, and it was only loaded once.

## Fix
`lib/changes.svelte.ts` counts the changes the server has made for this tab. The Tasks page loads its list again when the count goes up, and ignores answers to older requests.

## Regression tests
- `web/src/components/TasksPage.test.ts`: "lists a task whose save finishes after the page was opened" and the two after it.
- `web/e2e/edit.spec.ts`: "a page just made a task is on the tasks page".
