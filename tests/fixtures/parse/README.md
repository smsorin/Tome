# Parser conformance fixtures

Each `<name>.md` has an expected `<name>.json`: the outline (page properties, blocks with depth/parent/line/text/properties) and the page references found in each block. **Both** the Rust parser (`crates/graph`) and the TypeScript parser/renderer (`web/src/lib`) are tested against every pair, so they can't drift apart. Add a pair here whenever parsing behaviour changes.
