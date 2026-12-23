package plasmate

import (
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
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

func TestCompileFile(t *testing.T) {
	binary, err := exec.LookPath("plasmate")
	if err != nil {
		t.Skip("native plasmate required")
	}
	path := filepath.Join(t.TempDir(), "saved page.html")
	if err := os.WriteFile(path, []byte(`<title>Saved</title><main><a href="/docs">Docs</a></main>`), 0600); err != nil {
		t.Fatal(err)
	}
	c := NewClient(WithBinary(binary))
	const url = "https://demo.invalid/docs/"
	som, err := c.CompileFile(path, url)
	if err != nil {
		t.Fatal(err)
	}
	if som.Title != "Saved" || som.URL != url || len(FindByTag(som, "link")) != 1 {
		t.Fatalf("unexpected document: %+v", som)
	}
	if c.cmd != nil {
		t.Fatal("offline compile started MCP")
	}
	if _, err := c.CompileFile(path+".missing", url); err == nil {
		t.Fatal("expected missing file error")
	}
}

func TestCompileHTMLHomeInstall(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("Unix installer layout")
	}
	binary, err := exec.LookPath("plasmate")
	if err != nil {
		t.Skip("native plasmate required")
	}
	home := t.TempDir()
	dir := filepath.Join(home, ".local", "bin")
	if err := os.MkdirAll(dir, 0700); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(binary, filepath.Join(dir, "plasmate")); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PLASMATE_INSTALL_DIR", "")
	t.Setenv("HOME", home)
	t.Setenv("PATH", t.TempDir())
	if got := NewClient(WithBinary("custom")).binary; got != "custom" {
		t.Fatalf("expected explicit binary, got %q", got)
	}
	som, err := NewClient().CompileHTML("<title>Demo</title>", "https://demo.invalid/")
	if err != nil {
		t.Fatal(err)
	}
	if som.Title != "Demo" {
		t.Fatalf("unexpected title %q", som.Title)
	}
	t.Setenv("PATH", filepath.Dir(binary))
	if got := NewClient().binary; got != "plasmate" {
		t.Fatalf("expected PATH lookup, got %q", got)
	}
}

func TestCompileHTMLInstallDir(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("Unix installer layout")
	}
	binary, err := exec.LookPath("plasmate")
	if err != nil {
		t.Skip("native plasmate required")
	}
	dir := filepath.Join(t.TempDir(), "custom install")
	if err := os.Mkdir(dir, 0700); err != nil {
		t.Fatal(err)
	}
	engine := filepath.Join(dir, "plasmate")
	if err := os.Symlink(binary, engine); err != nil {
		t.Fatal(err)
	}
	t.Setenv("PLASMATE_INSTALL_DIR", dir)
	t.Setenv("HOME", t.TempDir())
	t.Setenv("PATH", t.TempDir())
	som, err := NewClient().CompileHTML("<title>Custom</title>", "https://demo.invalid/")
	if err != nil {
		t.Fatal(err)
	}
	if som.Title != "Custom" {
		t.Fatalf("unexpected title %q", som.Title)
	}
	t.Setenv("PATH", filepath.Dir(binary))
	if got := NewClient().binary; got != engine {
		t.Fatalf("expected installer path, got %q", got)
	}
	if got := NewClient(WithBinary("custom")).binary; got != "custom" {
		t.Fatalf("expected explicit binary, got %q", got)
	}
	t.Setenv("PLASMATE_INSTALL_DIR", "relative")
	if got := NewClient().binary; got != "plasmate" {
		t.Fatalf("expected PATH lookup, got %q", got)
	}
}

func TestCompileHTMLCargoInstall(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("Unix engine lookup")
	}
	binary, err := exec.LookPath("plasmate")
	if err != nil {
		t.Skip("native plasmate required")
	}
	home := t.TempDir()
	t.Setenv("HOME", home)
	t.Setenv("PATH", t.TempDir())
	t.Setenv("PLASMATE_INSTALL_DIR", "")
	t.Setenv("CARGO_HOME", "")
	t.Setenv("CARGO_INSTALL_ROOT", "")

	for _, tc := range []struct{ env, dir string }{
		{"", ".cargo"},
		{"CARGO_HOME", "cargo home"},
		{"CARGO_INSTALL_ROOT", "install root"},
	} {
		root := filepath.Join(home, tc.dir)
		if tc.env != "" {
			t.Setenv(tc.env, root)
		}
		engine := filepath.Join(root, "bin", "plasmate")
		if err := os.MkdirAll(filepath.Dir(engine), 0700); err != nil {
			t.Fatal(err)
		}
		if err := os.Symlink(binary, engine); err != nil {
			t.Fatal(err)
		}
		client := NewClient()
		if client.binary != engine {
			t.Fatalf("expected %q, got %q", engine, client.binary)
		}
		som, err := client.CompileHTML("<title>Demo</title>", "https://demo.invalid/")
		if err != nil {
			t.Fatal(err)
		}
		if som.Title != "Demo" {
			t.Fatalf("unexpected title %q", som.Title)
		}

		if tc.env == "" {
			t.Run("ProjectCargoHome", func(t *testing.T) {
				t.Setenv("CARGO_HOME", t.TempDir())
				som, err := NewClient().CompileHTML("<title>Demo</title>", "https://demo.invalid/")
				if err != nil {
					t.Fatal(err)
				}
				if som.Title != "Demo" {
					t.Fatalf("unexpected title %q", som.Title)
				}
			})
		}
	}
}
