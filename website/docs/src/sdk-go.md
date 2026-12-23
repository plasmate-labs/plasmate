# Go SDK

The official Go SDK for Plasmate, with typed structs and SOM query functions.

## Try the SDK before creating a project

With Go 1.21 or later and the [native engine](https://plasmate.app/docs/install)
installed, run this in an empty directory. Go downloads the pinned example
without creating a `go.mod` file. On macOS and Linux, the SDK can find
`plasmate` in `$HOME/.local/bin` or `$HOME/.cargo/bin` even when neither
directory is on PATH.

If your project sets `CARGO_HOME` but you installed Plasmate in
`$HOME/.cargo/bin`, run `export PLASMATE_INSTALL_DIR="$HOME/.cargo/bin"`
in the same shell before using the pinned SDK.

```sh
printf '%s' '<title>Demo</title><main><a href="/plans">Plans</a></main>' | go run github.com/plasmate-labs/plasmate/sdk/go/examples/compile@v0.0.0-20261223020556-5c816f19825e
```

The SDK compiles the HTML locally. Expect two lines:

```text
Title: Demo
Links: 1
```

To print link destinations on macOS or Linux, pipe the compiler’s SOM
output to the Go links example. The compiler command checks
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

## Installation

With Go 1.21 or later, start in an empty directory. If your project already
has a `go.mod` file, skip the first command.

```sh
go mod init example.com/plasmate-demo
go get github.com/plasmate-labs/plasmate/sdk/go@v0.0.0-20261223020556-5c816f19825e
```

Keep `go.mod` and `go.sum` so subsequent builds use the same SDK version.

## Quick Start

[Install the native engine](https://plasmate.app/docs/install), then save this
program as `main.go` in the module directory. It compiles a local page
without making a network request.

On macOS and Linux, this SDK checks an absolute `PLASMATE_INSTALL_DIR`
if exported, then uses PATH when no directory is configured. If PATH
lookup fails, it checks `$HOME/.local/bin`, then `$CARGO_INSTALL_ROOT/bin`
if configured, then `$CARGO_HOME/bin` (default `$HOME/.cargo/bin`). Use
absolute paths for custom Cargo directories. On Windows, put the engine on PATH.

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

    html := `<title>Demo</title><main><a href="/plans">Plans</a></main>`
    som, err := client.CompileHTML(html, "https://demo.invalid/")
    if err != nil {
        log.Fatal(err)
    }

    fmt.Println(som.Title, len(plasmate.FindByTag(som, "link")), "link")
}
```

Run the program from the module directory.

```sh
go run .
```

Expect `Demo 1 link`. To fetch a live page, replace the `html :=` and
`client.CompileHTML` lines with the following line and run `go run .` again.

```go
som, err := client.FetchPage("https://example.com")
```

## Extract a link from local HTML

From the module directory, save a sample page for the Go SDK to compile.
The SDK uses the same engine lookup as the quick start.

```sh
mkdir -p links
printf '%s' '<main><a href="/plans">Plans</a></main>' > links/page.html
```

Save this as `links/main.go`. It compiles the file locally and prints each
link destination. The URL supplies the document identity for stable IDs.

```go
package main

import (
    "fmt"
    "log"
    "os"

    plasmate "github.com/plasmate-labs/plasmate/sdk/go"
)

func main() {
    if len(os.Args) != 2 {
        log.Fatal("usage: go run ./links <file.html>")
    }
    client := plasmate.NewClient()
    defer client.Close()

    som, err := client.CompileFile(os.Args[1], "https://demo.invalid/")
    if err != nil {
        log.Fatal(err)
    }
    for _, link := range plasmate.FindByTag(som, "link") {
        if link.Attrs != nil && link.Attrs.Href != nil {
            fmt.Println(*link.Attrs.Href)
        }
    }
}
```

Run the program from the module directory.

```sh
go run ./links links/page.html
```

The sample prints `/plans`. To inspect your own saved page, pass its path
in quotes, for example `go run ./links "my page.html"`.

## Go Structs

### `Som`

```go
type Som struct {
    SOMVersion     string          `json:"som_version"`
    URL            string          `json:"url"`
    Title          string          `json:"title"`
    Lang           string          `json:"lang"`
    Regions        []Region        `json:"regions"`
    Meta           SomMeta         `json:"meta"`
    StructuredData *StructuredData `json:"structured_data,omitempty"`
}
```

### `Region`

```go
type Region struct {
    ID       string    `json:"id"`
    Role     string    `json:"role"`     // navigation, main, aside, header, footer, form, dialog, content
    Label    *string   `json:"label,omitempty"`
    Action   *string   `json:"action,omitempty"`
    Method   *string   `json:"method,omitempty"`
    Elements []Element `json:"elements"`
}
```

### `Element`

```go
type Element struct {
    ID       string        `json:"id"`
    Role     string        `json:"role"`     // link, button, text_input, textarea, select, checkbox, radio, heading, image, list, table, paragraph, section, separator
    Text     *string       `json:"text,omitempty"`
    Label    *string       `json:"label,omitempty"`
    Actions  []string      `json:"actions,omitempty"`
    Attrs    *ElementAttrs `json:"attrs,omitempty"`
    Children []Element     `json:"children,omitempty"`
    Hints    []string      `json:"hints,omitempty"`
}
```

### `SomMeta`

```go
type SomMeta struct {
    HTMLBytes        int `json:"html_bytes"`
    SOMBytes         int `json:"som_bytes"`
    ElementCount     int `json:"element_count"`
    InteractiveCount int `json:"interactive_count"`
}
```

## Query Functions

### `Parse(data)`

Parse raw JSON bytes into a `Som` struct.

```go
som, err := plasmate.Parse(jsonBytes)
```

### `FindByRole(som, role)`

Find all regions matching a given role.

```go
navRegions := plasmate.FindByRole(som, "navigation")
footerRegions := plasmate.FindByRole(som, "content-info")
```

### `FindByID(som, id)`

Find a single element by its stable ID. Returns `nil` if not found.

```go
el := plasmate.FindByID(som, "login-btn")
if el != nil {
    fmt.Println(*el.Text)
}
```

### `FindByTag(som, tag)`

Find elements matching a tag/role string.

```go
links := plasmate.FindByTag(som, "link")
```

### `FindInteractive(som)`

Return all interactive elements.

```go
interactive := plasmate.FindInteractive(som)
fmt.Printf("%d interactive elements\n", len(interactive))
```

### `GetActionPlanIndex(som, enabledOnly...)`

Return compact action targets indexed by replay ids and grouped by role/action.
Use this before prompt construction or replay validation when you only need a
menu of enabled buttons, links, inputs, or one action type.

```go
index := plasmate.GetActionPlanIndex(som, true)

buttons := index.ByRole["button"]
clickTargets := index.ByAction["click"]
planSelect := index.ByLabel["Plan"]
```

### `FindActionTargetsByRole(som, role, enabledOnly...)`

Return compact action targets for one SOM role without scanning the full plan.

```go
buttons := plasmate.FindActionTargetsByRole(som, "button", true)
```

### `FindActionTargetsByAction(som, action, enabledOnly...)`

Return compact action targets exposing one action.

```go
clicks := plasmate.FindActionTargetsByAction(som, "click", true)
```

### `FindActionTargetByLabel(som, label)`

Resolve the first compact action target with an exact accessible label. Treat
labels as human-facing recovery hints; store SOM ids, cache keys, HTML ids, or
test ids for unattended replay.

```go
target := plasmate.FindActionTargetByLabel(som, "Plan")
```

### `FindByText(som, text)`

Find elements whose text content contains the given string (case-insensitive).

```go
matches := plasmate.FindByText(som, "Sign in")
```

### `FlatElements(som)`

Flatten all elements across all regions into a single slice.

```go
all := plasmate.FlatElements(som)
```

### `TokenEstimate(som)`

Estimate the LLM token count for the SOM (heuristic: SOMBytes / 4).

```go
tokens := plasmate.TokenEstimate(som)
fmt.Printf("~%d tokens\n", tokens)
```

## Client Usage

### Creating a Client

```go
// Default options
client := plasmate.NewClient()

// Custom binary path
client := plasmate.NewClient(plasmate.WithBinary("/usr/local/bin/plasmate"))
```

### Stateless Methods

```go
// Fetch a page and return SOM
som, err := client.FetchPage("https://example.com")

// Fetch with options
budget := 8000
javascript := true
som, err := client.FetchPageWithOptions("https://example.com", plasmate.FetchPageOptions{
    Budget:     &budget,
    JavaScript: &javascript,
})

// Extract plain text
text, err := client.ExtractText("https://example.com")
```

### Stateful Sessions

```go
// Open a persistent page session
session, err := client.OpenPage("https://example.com")
// session.SessionID, session.Som

// Execute JavaScript
result, err := client.Evaluate(session.SessionID, "document.title")

// Click an element and get updated SOM
updatedSom, err := client.Click(session.SessionID, "login-btn")

// Close the session
err = client.ClosePage(session.SessionID)
```

### Cleanup

```go
err := client.Close()
```

The client is thread-safe with internal mutex protection. It communicates with the `plasmate mcp` subprocess over JSON-RPC 2.0 on stdio.
