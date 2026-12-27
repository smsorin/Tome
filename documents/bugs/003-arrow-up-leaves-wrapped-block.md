# 003: Arrow up leaves a block that has lines above the cursor

- **Found:** 2026-12-27, by the user.
- **Status:** fixed (2026-12-27), with regression tests.
- **Area:** `web/src/components/Editor.svelte`.

## Symptoms
While editing a block, down sometimes goes to the next line in it and sometimes to the next block. After it went to the next line, up doesn't go back, but to the previous block.

## Reproduce
Edit a block whose first line is long enough to be shown as several rows, with another line below it. With the cursor in the first row, press down, then up.

## Root cause
Up left the block when the cursor was on the first line *of the text*, and down when it was on the last. A long line is shown as several rows but is one line of the text, so up left from any of the first line's rows, and down from any of the last line's.

## Fix
The cursor's position on screen is compared with that of the start or end of the text: only from the same row do up and down leave the block (D-066).

## Regression tests
- `web/e2e/edit.spec.ts`: "up and down move by the lines shown, page up and down by blocks". It needs a real browser, as jsdom has no layout.
