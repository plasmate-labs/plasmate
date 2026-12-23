# Plasmate Go SDK

Go SDK for the [Plasmate](https://plasmate.app) agent-native headless browser.

## Install

Use Go 1.21 or later. For a new project, run these commands in an empty
directory. In an existing Go module, skip the first line.

```bash
go mod init example.com/plasmate-demo
go get github.com/plasmate-labs/plasmate/sdk/go@v0.0.0-20261223020556-5c816f19825e
```

Keep `go.mod` and `go.sum` to reproduce the build.

To fetch pages or compile HTML, [install the native engine](https://plasmate.app/docs/install).
On macOS and Linux, `NewClient()` uses an absolute `PLASMATE_INSTALL_DIR`
if exported. Otherwise it looks for `plasmate` on PATH, then in
`$HOME/.local/bin`, then in Cargo’s install directory. The SDK checks
`$CARGO_INSTALL_ROOT/bin` first, followed by `$CARGO_HOME/bin` (default
`$HOME/.cargo/bin`). Use absolute paths for custom Cargo directories.

If your project sets `CARGO_HOME` but you installed Plasmate in
`$HOME/.cargo/bin`, run `export PLASMATE_INSTALL_DIR="$HOME/.cargo/bin"`
in the same shell before using the pinned SDK.

For a custom install, export the directory before running your Go program.

```bash
export PLASMATE_INSTALL_DIR="$HOME/tools/plasmate/bin"
```

On Windows, put the engine on PATH. On any platform, use
`plasmate.WithBinary` to override lookup with the executable's full path.

```go
client := plasmate.NewClient(plasmate.WithBinary("/path/to/plasmate"))
defer client.Close()
```

## Compile HTML offline

Run this in the module directory where you installed the SDK. The example
writes its Go source to a temporary directory so it leaves your project
files untouched.

```bash
demo=$(mktemp -d)
cat > "$demo/main.go" <<'GO'
package main

import (
    "fmt"
    "log"

    plasmate "github.com/plasmate-labs/plasmate/sdk/go"
)

func main() {
    client := plasmate.NewClient()
    html := `<title>Demo</title><main><a href="/plans">Plans</a></main>`
    som, err := client.CompileHTML(html, "https://demo.invalid/")
    if err != nil {
        log.Fatal(err)
    }
    fmt.Println(som.Title, len(plasmate.FindByTag(som, "link")), "link")
}
GO
go run "$demo/main.go"
```

Expect `Demo 1 link`. The compiler reads the HTML from stdin and uses the
URL for stable IDs. It never visits the URL or opens an MCP session.

### Compile a saved page

If you already have a UTF-8 HTML file, replace the `html :=` and
`client.CompileHTML` lines above with this line and run the program from
the directory containing `saved page.html`.

```go
som, err := client.CompileFile("saved page.html", "https://demo.invalid/")
```

The native compiler reads the file directly. Use the original page URL for
stable IDs even when working offline.

## Extract links from local HTML

To print link destinations on macOS or Linux, pipe the compiler’s SOM
output to the [Go links example](examples/links/main.go). The compiler command checks
`PLASMATE_INSTALL_DIR` (default `$HOME/.local/bin`), then PATH, then
Cargo’s bin directory. The PATH change applies only to `plasmate compile`.

```sh
printf '%s' '<main><a href="/plans">Plans</a></main>' |
  PATH="${PLASMATE_INSTALL_DIR:-$HOME/.local/bin}:$PATH:${CARGO_INSTALL_ROOT:+$CARGO_INSTALL_ROOT/bin:}${CARGO_HOME:+$CARGO_HOME/bin:}$HOME/.cargo/bin" plasmate compile |
  go run github.com/plasmate-labs/plasmate/sdk/go/examples/links@v0.0.0-20261217150016-16a288fcfd77
```

Expect `/plans`. To read a saved page, remove the `printf` command and
the first pipe, then replace `plasmate compile` with
`plasmate compile --file "my page.html"`.

## Quick Start

Save the following program as `main.go`. Run `go build .` to verify the SDK
installation, then `go run .` to fetch Example Domain and inspect its SOM.

```go
package main

import (
    "fmt"
    "log"

    plasmate "github.com/plasmate-labs/plasmate/sdk/go"
)

func main() {
    client := plasmate.NewClient()
    defer client.Close()

    // One-shot: fetch a page as SOM
    som, err := client.FetchPage("https://example.com")
    if err != nil {
        log.Fatal(err)
    }
    fmt.Println(som.Title, len(som.Regions), "regions")

    // Scope a read when the agent only needs one page region or action surface.
    selector := "interactive"
    scoped, err := client.FetchPageWithOptions("https://example.com", plasmate.FetchPageOptions{
        Selector: &selector,
    })
    if err != nil {
        log.Fatal(err)
    }
    fmt.Println("Scoped regions:", len(scoped.Regions))

    // Scope plain-text reads and optionally cap their size.
    maxChars := 1200
    javascript := false
    text, err := client.ExtractTextWithOptions("https://example.com", plasmate.ExtractTextOptions{
        MaxChars:   &maxChars,
        JavaScript: &javascript,
        Selector:   &selector,
    })
    if err != nil {
        log.Fatal(err)
    }
    fmt.Println(text)

    links, err := client.ExtractLinksWithOptions("https://example.com", plasmate.ExtractLinksOptions{
        JavaScript: &javascript,
        Selector:   &selector,
    })
    if err != nil {
        log.Fatal(err)
    }
    fmt.Printf("Found %d links\n", len(links))

    // Query helpers
    pageLinks := plasmate.FindByTag(som, "link")
    fmt.Printf("Found %d links\n", len(pageLinks))

    main := plasmate.FindByRegionID(som, "r_main")
    if main != nil {
        fmt.Println("Main region:", main.Role)
    }

    interactive := plasmate.FindInteractive(som)
    fmt.Printf("Found %d interactive elements\n", len(interactive))

    plan := plasmate.GetActionPlan(som)
    fmt.Printf("Found %d action targets\n", len(plan))
    for _, item := range plan {
        fmt.Println(item.ID, item.CacheKey)
        if !item.Enabled {
            fmt.Printf("Skipping %s: %s\n", item.ID, *item.BlockedReason)
        }
    }

    index := plasmate.GetActionPlanIndex(som, true)
    fmt.Printf("Enabled buttons: %d\n", len(index.ByRole["button"]))
    fmt.Printf("Enabled click targets: %d\n", len(index.ByAction["click"]))

    planSelect := plasmate.FindActionTargetByLabel(som, "Plan")
    if planSelect != nil {
        fmt.Println("Plan target:", planSelect.ID)
    }

    fmt.Printf("~%d tokens\n", plasmate.TokenEstimate(som))
}
```

## Interactive Sessions

```go
selector := "main"
trace := true
session, err := client.OpenPageWithOptions("https://news.ycombinator.com", plasmate.OpenPageOptions{
    Selector: &selector,
    Trace:    &trace,
})
if err != nil {
    log.Fatal(err)
}
defer client.ClosePage(session.SessionID)

// Click an element
updated, err := client.Click(session.SessionID, "e5")
if err != nil {
    log.Fatal(err)
}
fmt.Println("Page after click:", updated.Title)

// Type into a form control
updated, err = client.TypeText(session.SessionID, "e6", "plasmate")
if err != nil {
    log.Fatal(err)
}

// Clear the same form control when its current value should be removed
updated, err = client.Clear(session.SessionID, "e6")
if err != nil {
    log.Fatal(err)
}

// Select an option by value or visible label
updated, err = client.SelectOption(session.SessionID, "e7", "premium")
if err != nil {
	log.Fatal(err)
}

// Toggle a checkbox or switch
updated, err = client.Toggle(session.SessionID, "e8")
if err != nil {
	log.Fatal(err)
}

// Scroll down by the server's default amount
updated, err = client.Scroll(session.SessionID)
if err != nil {
	log.Fatal(err)
}

// Or jump to a specific page edge / element
pixels := 640
target := "e9"
updated, err = client.ScrollWithOptions(session.SessionID, plasmate.ScrollOptions{
	Direction: "bottom",
	Pixels:    &pixels,
	ElementID: &target,
})
if err != nil {
	log.Fatal(err)
}

// Reuse the session for another page. Relative paths, queries, and fragments
// resolve against the session's current page.
next, err := client.NavigateToWithOptions(session.SessionID, "https://example.com/next", plasmate.NavigateToOptions{
	Selector: &selector,
	Trace:    &trace,
})
if err != nil {
    log.Fatal(err)
}
fmt.Println("Navigated to:", next.Som.URL)

// Leave Trace nil to preserve the session's current tracing mode. A false
// pointer is forwarded explicitly; it does not discard an existing trace.

// Evaluate JavaScript
title, err := client.Evaluate(session.SessionID, "document.title")
if err != nil {
    log.Fatal(err)
}
fmt.Println("Title:", title)
```

## SOM Parsing

Parse SOM JSON directly without the client:

```go
som, err := plasmate.Parse(jsonBytes)
if err != nil {
    log.Fatal(err)
}

// Find elements
el := plasmate.FindByID(som, "e3")
navs := plasmate.FindByRole(som, "navigation")
// Common region aliases such as "content-info" also map to canonical roles.
footers := plasmate.FindByRole(som, "content-info")
buttons := plasmate.FindByTag(som, "button")
currentPage := plasmate.FindByCurrent(som, "page")
results := plasmate.FindByText(som, "sign in")
clickable := plasmate.FindByAction(som, "click")
required := plasmate.FindByHint(som, "required")
plan := plasmate.GetActionPlan(som)
index := plasmate.GetActionPlanIndex(som, true)
buttons := plasmate.FindActionTargetsByRole(som, "button", true)
clicks := plasmate.FindActionTargetsByAction(som, "click", true)
matches := plasmate.FindActionTargetsByLabel(som, "billing", false, true)
currentActions := plasmate.FindActionTargetsByCurrent(som, "page", true)
all := plasmate.FlatElements(som)
```

## API Reference

### Client

| Method | Description |
|--------|-------------|
| `NewClient(opts...)` | Create client (spawns `plasmate mcp` on first call) |
| `FetchPage(url)` | Fetch page as SOM |
| `FetchPageWithOptions(url, opts)` | Fetch with budget, JS, or an optional SOM selector |
| `ExtractText(url)` | Fetch page as plain text |
| `ExtractTextWithOptions(url, opts)` | Fetch plain text with max-character, JavaScript, and SOM selector options |
| `ExtractLinks(url)` | Fetch deduplicated outbound links |
| `ExtractLinksWithOptions(url, opts)` | Fetch links with JavaScript, maximum-count, and SOM selector options |
| `OpenPage(url)` | Open interactive session |
| `OpenPageWithOptions(url, opts)` | Open interactive session with an optional SOM selector or bounded action tracing |
| `NavigateTo(sessionID, url)` | Navigate an existing session with an absolute or relative URL reference and return its updated SOM |
| `NavigateToWithOptions(sessionID, url, opts)` | Navigate with an absolute or relative URL reference, optional SOM selector, or trace opt-in |
| `SessionStatus()` | Inspect session capacity and per-session page-state details |
| `Evaluate(sessionID, expr)` | Run JS in page context |
| `Click(sessionID, elementID)` | Click element, get updated SOM |
| `TypeText(sessionID, elementID, text)` | Type into a form control, get updated SOM |
| `TypeTextWithOptions(sessionID, elementID, text, opts)` | Type with append behavior, get updated SOM |
| `Clear(sessionID, elementID)` | Clear a text input or textarea, get updated SOM |
| `SelectOption(sessionID, elementID, value)` | Select a dropdown option or native radio, get updated SOM |
| `Toggle(sessionID, elementID)` | Toggle a checkbox or switch, get updated SOM |
| `Scroll(sessionID)` | Scroll down by the server default, get updated SOM |
| `ScrollWithOptions(sessionID, opts)` | Scroll by direction/pixels or bring an element into view |
| `ScrollToTop(sessionID)` | Jump to the top of the current page |
| `ScrollToBottom(sessionID)` | Jump to the bottom of the current page |
| `ScrollIntoView(sessionID, elementID)` | Bring a SOM element into view |
| `ClosePage(sessionID)` | Close session |
| `Close()` | Shut down subprocess |

Selectors are limited to `plasmate.MaxSelectorBytes` UTF-8 bytes. The
selector-bearing methods reject longer values before starting the MCP client.
URL-bearing methods likewise reject empty, invalid UTF-8, non-HTTP(S),
credential-bearing, or overlong URLs before starting the MCP client, and trim
accepted surrounding whitespace before sending them; the byte limit is exposed
as `plasmate.MaxURLBytes`.

### Query Helpers

| Function | Description |
|----------|-------------|
| `Parse(data)` | Parse SOM JSON bytes |
| `FindByRole(som, role)` | Find regions by role |
| `FindByRegionLabel(som, label, exact...)` | Find regions by accessible label (substring by default; optional exact match) |
| `FindByRegionAction(som, action, exact...)` | Find form regions by action URL (substring by default; optional exact match) |
| `FindByID(som, id)` | Find element by ID |
| `FindByTag(som, tag)` | Find elements by role/tag |
| `FindByCurrent(som, token)` | Find elements by `aria-current`; pass an empty token for any meaningful value |
| `FindActionTargetsByCurrent(som, token, enabledOnly...)` | Find compact action targets by `aria-current`; pass an empty token for any meaningful value |
| `FindByTestID(som, testID)` | Find elements by compiled test-id attribute with case and whitespace normalization, including nested and shadow-root elements |
| `FindByAccessKey(som, key)` | Find elements by access key, ignoring surrounding whitespace and letter case |
| `FindActionTargetsByAccessKey(som, key, enabledOnly...)` | Find compact action targets by access-key token, optionally excluding disabled targets |
| `FindActionTargetByAccessKey(som, key, enabledOnly...)` | Resolve the first compact action target containing an access-key token, optionally excluding disabled targets |
| `FindByHref(som, href, exact...)` | Find elements by href (trimmed substring by default; optional exact match) |
| `FindInteractive(som)` | Find elements with actions |
| `FindByLabel(som, label, exact...)` | Find elements by accessible label (substring by default; optional exact match) |
| `FindByPlaceholder(som, placeholder, exact...)` | Find elements by placeholder text (substring by default; optional exact match) |
| `FindByTitle(som, title, exact...)` | Find elements by title text (substring by default; optional exact match) |
| `FindByText(som, text)` | Case-insensitive text search |
| `FindByAction(som, action)` | Find elements exposing an action |
| `FindByHint(som, hint)` | Find elements tagged with a semantic hint |
| `GetActionPlan(som)` | Return compact action targets with cache keys, availability, link target/rel/download cues, form submission context, submitter override cues, text-entry/input-affordance cues, popover/command relationship cues, ARIA live-region cues, ARIA owns/flowto/details relationships, ARIA widget affordances, range constraints, orientation/sort/value state, and set-position cues for agents |
| `GetActionPlanIndex(som, enabledOnly...)` | Index compact targets by replay ids, access-key tokens, and exact href, and group them by role/action |
| `GetActionPlanCacheKey(item)` | Return a deterministic key for caching or comparing an action target |
| `FindActionTarget(som, value, by...)` | Resolve a replay id by SOM id, cache key, HTML id, test id, access-key token, exact href, exact label, or auto lookup |
| `FindActionTargetByLabel(som, label)` | Resolve the first compact target with an exact accessible label |
| `FindActionTargetByHTMLID(som, htmlID, enabledOnly...)` | Resolve the first compact target with an HTML id, optionally excluding disabled targets |
| `FindActionTargetsByHTMLID(som, htmlID, enabledOnly...)` | Return compact targets sharing an HTML id, optionally limited to enabled targets |
| `FindActionTargetByTestID(som, testID, enabledOnly...)` | Resolve the first compact target with a test-id attribute, optionally excluding disabled targets |
| `FindActionTargetsByTestID(som, testID, enabledOnly...)` | Return compact targets sharing a test-id attribute, optionally limited to enabled targets |
| `FindActionTargetsByHref(som, href, exact, enabledOnly...)` | Find compact action targets by href (substring by default; optional exact match and enabled-only filtering) |
| `FindActionTargetByHref(som, href, enabledOnly...)` | Resolve the first compact action target with an exact href match, optionally excluding disabled targets |
| `FindActionTargetsByLabel(som, label, exact, enabledOnly...)` | Return compact targets whose label matches exactly or by substring |
| `FindActionTargetsByRole(som, role, enabledOnly...)` | Return compact action targets for one SOM role or heading-level alias such as `h2`/`heading-2` |
| `FindActionTargetsByAction(som, action, enabledOnly...)` | Return compact action targets exposing one action |
| `FlatElements(som)` | Flatten all elements, including shadow roots |
| `TokenEstimate(som)` | Estimate token count |

The Go types include current SOM actionability fields such as
`attrs.description`, `attrs.name`, `attrs.accept`, `attrs.capture`,
`attrs.multiple`, `attrs.autocomplete`, `attrs.inputmode`,
`attrs.enterkeyhint`, `attrs.autocapitalize`, `attrs.dirname`,
`attrs.spellcheck`, `attrs.form`, `attrs.list`, `attrs.popovertarget`,
`attrs.popovertargetaction`, `attrs.commandfor`, `attrs.command`,
`attrs.button_type`, `attrs.formaction`, `attrs.formmethod`,
`attrs.formenctype`, `attrs.formtarget`, `attrs.formnovalidate`, `attrs.accesskey`,
`attrs.aria`, iframe attrs, form validation constraints, and `shadow` roots so
Go agents receive the same
contract as the Python and Node parser packages. Action-plan items include
`Enabled`, `BlockedReason`, `PopoverTarget`, `CommandFor`, `KeyShortcuts`, and
`RoleDescription`, `Owns`, `FlowTo`, `Details`, `Multiline`, and
`MultiSelectable` so agents can skip
known-unavailable controls and understand popover, command, keyboard,
custom-role, ARIA relationship, and widget affordance cues before acting.
They also include deterministic `CacheKey` values plus `Autocomplete`,
`AutoCapitalize`, `DirName`, `Spellcheck`, `AriaPlaceholder`, `MinLength`,
`MaxLength`, `Pattern`, and `Invalid` cues for local action-plan caches,
prompt dedupe, and trace correlation.
`GetActionPlanIndex` also includes `ByRole` and `ByAction` buckets so Go
workers can scope a replay plan to, for example, enabled click targets or all
text inputs without scanning the full SOM.
