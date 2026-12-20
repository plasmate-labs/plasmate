package plasmate

import (
	"fmt"
	"os/exec"
	"strings"
	"unicode/utf8"
)

// CompileHTML converts UTF-8 HTML to a SOM using the local native compiler.
// pageURL supplies the HTTP(S) document identity for stable IDs. The compiler
// does not fetch the URL or start an MCP session.
func (c *Client) CompileHTML(html, pageURL string) (*Som, error) {
	documentURL, err := normalizedURL(pageURL)
	if err != nil {
		return nil, err
	}
	if !utf8.ValidString(html) {
		return nil, fmt.Errorf("plasmate: HTML must be valid UTF-8")
	}
	cmd := exec.Command(c.binary, "compile", "--url", documentURL)
	cmd.Stdin = strings.NewReader(html)
	data, err := cmd.Output()
	if err != nil {
		return nil, fmt.Errorf("plasmate: compile HTML: %w", err)
	}
	som, err := Parse(data)
	if err != nil {
		return nil, fmt.Errorf("plasmate: decode compiled SOM: %w", err)
	}
	return som, nil
}
