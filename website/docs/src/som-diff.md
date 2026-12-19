# SOM Diff

Compare two SOM snapshots and get a structured report of what changed. Useful for competitive monitoring, deploy regression testing, content tracking, and compliance auditing.

## Quick Start

[Install Plasmate](install), then run these commands in an empty directory.
They compile two versions of a store page locally. The second version is
missing the link to the cart. Both snapshots use the same page URL for
element IDs. The compiler reads HTML from stdin without visiting the URL.

```bash
printf '%s\n' '<main><h1>Store</h1><a href="/cart">View cart</a></main>' |
  plasmate compile --url https://example.com/ > old.json
printf '%s\n' '<main><h1>Store</h1></main>' |
  plasmate compile --url https://example.com/ > new.json
plasmate diff old.json new.json --format summary
```

Expect `1 removed`. Compare `old.json` with itself to check the baseline.

```bash
plasmate diff old.json old.json --format summary
```

This prints `no changes`. To check your own deployment, replace the two
HTML snippets with saved versions of the same page.

## Output Formats

### JSON (default)

```bash
plasmate diff old.json new.json
```

Look for `summary.elements_removed` to get the count. To identify the
missing link, inspect the affected region's `element_changes` array.
With [jq](https://jqlang.org/), extract the label and destination together.

```bash
plasmate diff old.json new.json |
  jq -r '.regions[].element_changes[]? | select(.change_type == "removed" and .role == "link") | [.text, .attrs.href] | @tsv'
```

The result is `View cart` and `/cart` separated by a tab.

### Human-readable text

```bash
plasmate diff old.json new.json --format text
```

Find the line marked `[-]` under `r_main`. It identifies the removed link
by its element ID and the text “View cart”.

### One-line summary

For a deployment check, use the summary to see how many elements changed.

```bash
plasmate diff old.json new.json --format summary
```

```
1 removed
```

## Options

| Flag | Description |
|---|---|
| `--format json` | Full structured JSON (default) |
| `--format text` | Human-readable diff |
| `--format summary` | One-line change summary |
| `--ignore-meta` | Skip SomMeta changes (html_bytes, som_bytes, element counts) |
| `--output file` | Write to file instead of stdout |

## What It Detects

### Element-level changes

| Change | Detected | Example |
|---|---|---|
| Text modified | Yes | Price changed from $49.99 to $59.99 |
| Element added | Yes | New "Free Trial" button appeared |
| Element removed | Yes | "Sale" banner was removed |
| Role changed | Yes | Link became a button |
| Attributes changed | Yes | href updated, new data attributes |
| Actions changed | Yes | Element gained "type" action |
| Hints changed | Yes | "primary" hint added |
| Nested children | Yes | List items added/removed within a section |

### Region-level changes

| Change | Detected |
|---|---|
| Region added | Yes |
| Region removed | Yes |
| Region role changed | Yes |
| Region label changed | Yes |

### Page-level changes

| Change | Detected |
|---|---|
| Title changed | Yes |
| URL changed | Yes |
| Language changed | Yes |
| Element count delta | Yes |
| Interactive count delta | Yes |

### Semantic detection

| Signal | How |
|---|---|
| Price signals | Price-like patterns in modified text on matching element IDs |
| Content changes | Text modifications in `main` regions |
| Structural changes | Added/removed regions or elements |

## Use Cases

### Competitive price monitoring

Try a single plan with a price increase. Compile both snapshots in the
same directory as the Quick Start and use `jq` to inspect the changed lines.

```bash
printf '%s\n' '<main><p>Plan $49.99</p></main>' | plasmate compile > before.json
printf '%s\n' '<main><p>Plan $59.99</p></main>' | plasmate compile > after.json
plasmate diff before.json after.json | jq -r '
  .regions[].element_changes[]? |
  if .text_change then
    ["before", .text_change.old], ["after", .text_change.new]
  elif .change_type == "removed" then ["before", .text]
  elif .change_type == "added" then ["after", .text]
  else empty end |
  select(.[1] | startswith("Plan $")) | @tsv'
```

Look for `before` with `Plan $49.99` and `after` with `Plan $59.99`.
Use `before.json` for both inputs to verify that an unchanged page prints
nothing.

The paragraph text contributes to its element ID. Changing the price can
produce a removal and an addition, which leaves `summary.has_price_changes`
false. The query checks both forms of change for top-level elements in
existing regions. For a page with several plans, use a distinct prefix for
each plan so you can tell which price changed.

### Deploy regression testing

Save this as `check-removals.sh` beside the Quick Start snapshots. It uses
`jq` to check for removed elements or entire regions. A missing or invalid
snapshot also fails the check, so a failed capture cannot pass as a clean deploy.

```bash
#!/usr/bin/env bash
set -eu
report=$(plasmate diff "$1" "$2")
printf '%s\n' "$report" | jq -e '
  .summary |
  if .elements_removed == 0 and .regions_removed == 0 then
    "No removals"
  else
    error("Check removals: \(.elements_removed) elements, \(.regions_removed) regions")
  end'
```

Run the control first, then simulate the broken deployment.

```bash
bash check-removals.sh old.json old.json
bash check-removals.sh old.json new.json
```

The first command succeeds. The second exits with a nonzero status because
the cart link disappeared. In CI, pass the baseline and candidate snapshots
as the first and second arguments.

### Terms of service tracking

```bash
# Weekly cron
plasmate fetch https://service.com/terms > /var/data/tos-$(date +%Y%m%d).json
PREV=$(ls -t /var/data/tos-*.json | sed -n '2p')
if [ -n "$PREV" ]; then
  plasmate diff "$PREV" /var/data/tos-$(date +%Y%m%d).json --format text
fi
```

## Algorithm

The diff uses O(n) HashMap lookups by stable element ID. Element IDs in SOM are SHA-256 derived from the element's origin, role, accessible name, and DOM path, so the same element on the same page always has the same ID across snapshots.

This means the diff correctly handles:
- Elements that moved between regions (tracked by ID, not position)
- Pages that reorder content (same IDs, different positions)
- Minor markup changes that do not affect semantic content

## Programmatic Usage (Rust)

Use the two Quick Start files to check that your Rust code sees the same
missing cart link as the CLI. With Git and Rust 1.88 or newer installed,
run these commands from the directory containing `old.json` and `new.json`.

```bash
git clone --depth 1 https://github.com/plasmate-labs/plasmate.git
cargo run --locked --manifest-path plasmate/Cargo.toml --example som_diff
```

The first build downloads dependencies including V8. Expect `1 removed`.
Cargo runs the example in your current directory, so the snapshots can
stay outside the clone.

Here is the complete example from `examples/som_diff.rs`.

```rust
use plasmate::som::diff::{diff_soms, render_summary};
use plasmate::som::types::Som;
use std::fs::File;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let old: Som = serde_json::from_reader(File::open("old.json")?)?;
    let new: Som = serde_json::from_reader(File::open("new.json")?)?;
    let diff = diff_soms(&old, &new, false);
    println!("{}", render_summary(&diff.summary));
    Ok(())
}
```

To use the result in a deployment check, read `diff.summary.elements_removed`
and `diff.summary.regions_removed` directly. The example propagates file and
JSON errors so a failed capture exits with a nonzero status.

## jq Recipes

```bash
# Count changes by type
plasmate diff old.json new.json | jq '.summary'

# List additions directly inside changed regions
plasmate diff old.json new.json | jq '[.regions[].element_changes[]? | select(.change_type == "added") | {id, role, text}]'

# Check if anything changed (exit code)
plasmate diff old.json new.json | jq -e '.summary.total_changes > 0' > /dev/null
```
