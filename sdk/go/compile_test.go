package plasmate

import (
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

func TestCompileHTML(t *testing.T) {
	binary, err := exec.LookPath("plasmate")
	if err != nil {
		t.Skip("native plasmate required")
	}
	c := NewClient(WithBinary(binary))
	const url = "https://demo.invalid/"
	som, err := c.CompileHTML("<title>Demo</title><main><a href=\"/plans\">Plans</a></main>", url)
	if err != nil {
		t.Fatal(err)
	}
	links := FindByTag(som, "link")
	if som.URL != url || som.Title != "Demo" || len(links) != 1 || links[0].Attrs == nil || links[0].Attrs.Href == nil || *links[0].Attrs.Href != "/plans" {
		t.Fatalf("unexpected document: %+v", som)
	}
	if c.cmd != nil {
		t.Fatal("offline compile started MCP")
	}
}

func TestCompileHTMLMissingEngine(t *testing.T) {
	c := NewClient(WithBinary(filepath.Join(t.TempDir(), "missing")))
	if _, err := c.CompileHTML("<main>Demo</main>", "https://demo.invalid/"); err == nil {
		t.Fatal("expected missing engine error")
	}
}

func TestCompileHTMLRejectsInvalidInput(t *testing.T) {
	c := NewClient(WithBinary(filepath.Join(t.TempDir(), "missing")))
	for _, tc := range []struct{ html, url, want string }{
		{"<main>Demo</main>", "/relative", "absolute HTTP(S) URL"},
		{"\xff", "https://demo.invalid/", "valid UTF-8"},
	} {
		if _, err := c.CompileHTML(tc.html, tc.url); err == nil || !strings.Contains(err.Error(), tc.want) {
			t.Errorf("expected %q before launching compiler, got %v", tc.want, err)
		}
	}
}
