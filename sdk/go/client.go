package plasmate

import (
	"bufio"
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/url"
	"os"
	"os/exec"
	"path/filepath"
	"runtime"
	"strings"
	"sync"
	"unicode/utf8"
)

// SDKVersion is the independently published Go module version. Go releases
// use the submodule tag sdk/go/v<SDKVersion>.
const SDKVersion = "0.1.0"

// ClientOption configures a Client.
type ClientOption func(*Client)

// WithBinary sets the path to the plasmate binary. It overrides automatic engine lookup.
func WithBinary(path string) ClientOption {
	return func(c *Client) { c.binary = path }
}

// Client communicates with the plasmate MCP server over stdio using JSON-RPC 2.0.
type Client struct {
	binary string

	mu          sync.Mutex
	cmd         *exec.Cmd
	stdin       io.WriteCloser
	scanner     *bufio.Scanner
	nextID      int
	initialized bool
}

// The Unix installer can put the engine outside a fresh shell's PATH.
func defaultBinary() string {
	const name = "plasmate"
	if runtime.GOOS == "windows" {
		return name
	}
	if dir := os.Getenv("PLASMATE_INSTALL_DIR"); filepath.IsAbs(dir) {
		return filepath.Join(dir, name)
	}
	if _, err := exec.LookPath(name); !errors.Is(err, exec.ErrNotFound) {
		return name
	}
	var defaultCargoHome string
	home, err := os.UserHomeDir()
	if err == nil && filepath.IsAbs(home) {
		if path, err := exec.LookPath(filepath.Join(home, ".local", "bin", name)); err == nil {
			return path
		}
		defaultCargoHome = filepath.Join(home, ".cargo")
	}
	for _, root := range []string{os.Getenv("CARGO_INSTALL_ROOT"), os.Getenv("CARGO_HOME"), defaultCargoHome} {
		if !filepath.IsAbs(root) {
			continue
		}
		if path, err := exec.LookPath(filepath.Join(root, "bin", name)); err == nil {
			return path
		}
	}
	return name
}

// NewClient creates a new Plasmate client. The subprocess is not started
// until the first API call.
func NewClient(opts ...ClientOption) *Client {
	c := &Client{
		binary: defaultBinary(),
		nextID: 1,
	}
	for _, opt := range opts {
		opt(c)
	}
	return c
}

// PageSession holds the result of opening an interactive page.
type PageSession struct {
	SessionID     string `json:"session_id"`
	Som           Som    `json:"som"`
	CacheRestored bool   `json:"cache_restored"`
}

// SessionStatus describes the active persistent browser sessions.
type SessionStatus struct {
	ActiveSessions     int              `json:"active_sessions"`
	MaxSessions        int              `json:"max_sessions"`
	AvailableSessions  int              `json:"available_sessions"`
	OldestSessionAgeMs uint64           `json:"oldest_session_age_ms"`
	LongestIdleMs      uint64           `json:"longest_idle_ms"`
	Sessions           []SessionSummary `json:"sessions"`
}

// SessionSummary contains capacity and page-state details for one session.
type SessionSummary struct {
	SessionID          string  `json:"session_id"`
	URL                *string `json:"url"`
	Title              *string `json:"title"`
	AgeMs              uint64  `json:"age_ms"`
	IdleMs             uint64  `json:"idle_ms"`
	HasPage            bool    `json:"has_page"`
	HasStructuredData  bool    `json:"has_structured_data"`
	HasEffectiveHTML   bool    `json:"has_effective_html"`
	NodeCount          int     `json:"node_count"`
	HTMLBytes          *int    `json:"html_bytes"`
	EffectiveHTMLBytes *int    `json:"effective_html_bytes"`
	SOMBytes           *int    `json:"som_bytes"`
	ElementCount       *int    `json:"element_count"`
	InteractiveCount   *int    `json:"interactive_count"`
	DisabledCount      *int    `json:"disabled_count"`
	ReadonlyCount      *int    `json:"readonly_count"`
}

// jsonRPCRequest is a JSON-RPC 2.0 request.
type jsonRPCRequest struct {
	JSONRPC string      `json:"jsonrpc"`
	ID      int         `json:"id,omitempty"`
	Method  string      `json:"method"`
	Params  interface{} `json:"params,omitempty"`
}

// jsonRPCResponse is a JSON-RPC 2.0 response.
type jsonRPCResponse struct {
	JSONRPC string          `json:"jsonrpc"`
	ID      *int            `json:"id"`
	Result  json.RawMessage `json:"result,omitempty"`
	Error   *jsonRPCError   `json:"error,omitempty"`
}

type jsonRPCError struct {
	Code    int    `json:"code"`
	Message string `json:"message"`
}

type toolResult struct {
	Content           []toolContent         `json:"content"`
	IsError           bool                  `json:"isError"`
	StructuredContent *structuredToolResult `json:"structuredContent,omitempty"`
}

type toolContent struct {
	Type string `json:"type"`
	Text string `json:"text"`
}

type structuredToolResult struct {
	Result  json.RawMessage `json:"result"`
	Error   json.RawMessage `json:"error,omitempty"`
	Message json.RawMessage `json:"message,omitempty"`
}

const maxToolErrorChars = 200

func boundedToolError(text string) string {
	if text == "" {
		return "unknown error"
	}
	runes := []rune(text)
	if len(runes) <= maxToolErrorChars {
		return text
	}
	return string(runes[:maxToolErrorChars-1]) + "…"
}

func structuredToolErrorText(raw json.RawMessage) string {
	if len(raw) == 0 {
		return ""
	}
	var message string
	if json.Unmarshal(raw, &message) == nil && message != "" {
		return message
	}
	var details struct {
		Message string `json:"message"`
		Detail  string `json:"detail"`
	}
	if json.Unmarshal(raw, &details) == nil {
		if details.Message != "" {
			return details.Message
		}
		if details.Detail != "" {
			return details.Detail
		}
	}
	var compact bytes.Buffer
	if json.Compact(&compact, raw) == nil && compact.Len() > 0 && compact.String() != "null" {
		return compact.String()
	}
	return ""
}

func toolErrorMessage(content []toolContent, structured *structuredToolResult) string {
	for _, item := range content {
		if item.Text != "" {
			return boundedToolError(item.Text)
		}
	}
	if structured != nil {
		if message := structuredToolErrorText(structured.Error); message != "" {
			return boundedToolError(message)
		}
		if message := structuredToolErrorText(structured.Message); message != "" {
			return boundedToolError(message)
		}
		if message := structuredToolErrorText(structured.Result); message != "" {
			return boundedToolError(message)
		}
	}
	return "unknown error"
}

func (c *Client) ensureStarted() error {
	if c.initialized {
		return nil
	}
	return c.start()
}

func (c *Client) start() error {
	// A failed initialization tears down the subprocess. Restart request IDs
	// with the new MCP session so retries can match the server's responses.
	c.nextID = 1
	c.cmd = exec.Command(c.binary, "mcp")
	var err error
	c.stdin, err = c.cmd.StdinPipe()
	if err != nil {
		return fmt.Errorf("plasmate: stdin pipe: %w", err)
	}
	stdout, err := c.cmd.StdoutPipe()
	if err != nil {
		return fmt.Errorf("plasmate: stdout pipe: %w", err)
	}
	c.scanner = bufio.NewScanner(stdout)
	c.scanner.Buffer(make([]byte, 0, 1024*1024), 10*1024*1024)

	if err := c.cmd.Start(); err != nil {
		return fmt.Errorf("plasmate: start: %w", err)
	}

	// Initialize MCP session.
	_, err = c.rpc("initialize", map[string]interface{}{
		"protocolVersion": "2024-11-05",
		"capabilities":    map[string]interface{}{},
		"clientInfo": map[string]interface{}{
			"name":    "plasmate-go-sdk",
			"version": SDKVersion,
		},
	})
	if err != nil {
		c.stopProcess()
		return fmt.Errorf("plasmate: initialize: %w", err)
	}

	// Send initialized notification.
	if err := c.send(jsonRPCRequest{
		JSONRPC: "2.0",
		Method:  "notifications/initialized",
	}); err != nil {
		c.stopProcess()
		return fmt.Errorf("plasmate: initialized notification: %w", err)
	}
	c.nextID++

	c.initialized = true
	return nil
}

// Close shuts down the plasmate subprocess.
func (c *Client) Close() error {
	c.mu.Lock()
	defer c.mu.Unlock()

	c.initialized = false
	c.stopProcess()
	return nil
}

// stopProcess releases the current subprocess and its pipes. The caller must
// hold c.mu when the client is shared; start uses it while initialization is
// still in progress so a failed retry cannot leave an orphaned process.
func (c *Client) stopProcess() {
	if c.stdin != nil {
		c.stdin.Close()
	}
	if c.cmd != nil && c.cmd.Process != nil {
		c.cmd.Process.Kill()
		c.cmd.Wait()
	}
	c.stdin = nil
	c.scanner = nil
	c.cmd = nil
}

func (c *Client) send(req jsonRPCRequest) error {
	data, err := json.Marshal(req)
	if err != nil {
		return err
	}
	data = append(data, '\n')
	_, err = c.stdin.Write(data)
	return err
}

func (c *Client) readResponse(expectedID int) (*jsonRPCResponse, error) {
	for c.scanner.Scan() {
		line := c.scanner.Text()
		if line == "" {
			continue
		}
		resp, ok := extractJSONRPCResponse(line)
		if !ok {
			continue // skip non-JSON lines
		}
		if resp.ID == nil || *resp.ID != expectedID {
			continue // skip notifications and responses for other requests
		}
		return resp, nil
	}
	if err := c.scanner.Err(); err != nil {
		return nil, fmt.Errorf("plasmate: read: %w", err)
	}
	return nil, errors.New("plasmate: process closed unexpectedly")
}

// extractJSONRPCResponse accepts both clean JSON-RPC lines and responses
// embedded in a log prefix/suffix. The latter keeps the stdio client tolerant
// of diagnostics written to the same stream by wrappers around plasmate.
func extractJSONRPCResponse(line string) (*jsonRPCResponse, bool) {
	var response jsonRPCResponse
	if json.Unmarshal([]byte(line), &response) == nil && response.JSONRPC == "2.0" {
		return &response, true
	}

	trimmed := strings.TrimSpace(line)
	var last *jsonRPCResponse
	lastEnd := int64(-1)
	for offset, character := range trimmed {
		if character != '{' {
			continue
		}
		decoder := json.NewDecoder(strings.NewReader(trimmed[offset:]))
		var candidate jsonRPCResponse
		if err := decoder.Decode(&candidate); err != nil || candidate.JSONRPC != "2.0" {
			continue
		}
		end := int64(offset) + decoder.InputOffset()
		if end >= lastEnd {
			candidateCopy := candidate
			last = &candidateCopy
			lastEnd = end
		}
	}
	return last, last != nil
}

func (c *Client) rpc(method string, params interface{}) (json.RawMessage, error) {
	id := c.nextID
	c.nextID++

	req := jsonRPCRequest{
		JSONRPC: "2.0",
		ID:      id,
		Method:  method,
		Params:  params,
	}
	if err := c.send(req); err != nil {
		return nil, err
	}

	resp, err := c.readResponse(id)
	if err != nil {
		return nil, err
	}
	if resp.Error != nil {
		return nil, fmt.Errorf("plasmate: rpc %s: %s", method, resp.Error.Message)
	}
	return resp.Result, nil
}

func (c *Client) callTool(name string, args map[string]interface{}) (json.RawMessage, error) {
	c.mu.Lock()
	defer c.mu.Unlock()

	if err := c.ensureStarted(); err != nil {
		return nil, err
	}

	raw, err := c.rpc("tools/call", map[string]interface{}{
		"name":      name,
		"arguments": args,
	})
	if err != nil {
		return nil, err
	}

	var result toolResult
	if err := json.Unmarshal(raw, &result); err != nil {
		return nil, fmt.Errorf("plasmate: unmarshal tool result: %w", err)
	}
	if result.IsError {
		return nil, errors.New(toolErrorMessage(result.Content, result.StructuredContent))
	}
	// structuredContent is the canonical machine-readable result when a
	// server provides both it and a human-readable content block.
	if result.StructuredContent != nil && len(result.StructuredContent.Result) > 0 {
		return result.StructuredContent.Result, nil
	}
	var texts []string
	for _, item := range result.Content {
		if item.Type == "text" && item.Text != "" {
			texts = append(texts, item.Text)
		}
	}
	if len(texts) > 0 {
		return json.RawMessage(strings.Join(texts, "\n")), nil
	}
	return nil, nil
}

// FetchPage fetches a page and returns its Semantic Object Model.
func (c *Client) FetchPage(url string) (*Som, error) {
	normalized, err := normalizedURL(url)
	if err != nil {
		return nil, err
	}
	raw, err := c.callTool("fetch_page", map[string]interface{}{"url": normalized})
	if err != nil {
		return nil, err
	}
	return Parse(raw)
}

// FetchPageOptions holds optional parameters for FetchPageWithOptions.
type FetchPageOptions struct {
	Budget     *int    // Maximum output tokens
	JavaScript *bool   // Enable JS execution
	Selector   *string // Optional SOM region, role, action, or element-id filter
}

// MaxURLBytes is the maximum UTF-8 encoded URL size accepted by MCP.
const MaxURLBytes = 4096

// MaxSelectorBytes is the maximum UTF-8 encoded selector size accepted by MCP.
const MaxSelectorBytes = 256

func validateURL(raw string) error {
	_, err := normalizedURL(raw)
	return err
}

func normalizedURL(raw string) (string, error) {
	normalized := strings.TrimSpace(raw)
	if normalized == "" {
		return "", errors.New("plasmate: url must not be empty")
	}
	if !utf8.ValidString(normalized) {
		return "", errors.New("plasmate: url must be valid UTF-8")
	}
	if len(normalized) > MaxURLBytes {
		return "", fmt.Errorf("plasmate: url exceeds %d bytes (got %d)", MaxURLBytes, len(normalized))
	}
	parsed, err := url.Parse(normalized)
	if err != nil || parsed.Host == "" || !isHTTPScheme(parsed.Scheme) {
		return "", errors.New("plasmate: url must be an absolute HTTP(S) URL")
	}
	if parsed.User != nil {
		return "", errors.New("plasmate: url must not include embedded credentials")
	}
	return normalized, nil
}

// normalizedNavigationURL accepts the URL references supported by
// navigate_to. Absolute references still require an HTTP(S) origin, while
// relative paths, queries, and fragments are resolved by the MCP server
// against the session's current page.
func normalizedNavigationURL(raw string) (string, error) {
	normalized := strings.TrimSpace(raw)
	if normalized == "" {
		return "", errors.New("plasmate: url must not be empty")
	}
	if !utf8.ValidString(normalized) {
		return "", errors.New("plasmate: url must be valid UTF-8")
	}
	if len(normalized) > MaxURLBytes {
		return "", fmt.Errorf("plasmate: url exceeds %d bytes (got %d)", MaxURLBytes, len(normalized))
	}
	parsed, err := url.Parse(normalized)
	if err != nil {
		return "", errors.New("plasmate: url must be a valid URL reference")
	}
	if parsed.IsAbs() {
		if !isHTTPScheme(parsed.Scheme) {
			return "", errors.New("plasmate: url must be an absolute HTTP(S) URL or a relative reference")
		}
		if parsed.Host == "" {
			return "", errors.New("plasmate: url must be an absolute HTTP(S) URL or a relative reference")
		}
		if parsed.User != nil {
			return "", errors.New("plasmate: url must not include embedded credentials")
		}
	} else if strings.HasPrefix(normalized, "//") {
		// Scheme-relative references are valid navigation targets only when
		// they provide an authority for the server to resolve. Keep the
		// credential check explicit so this alternate authority form cannot
		// bypass the URL credential boundary.
		if parsed.Host == "" {
			return "", errors.New("plasmate: url must be an absolute HTTP(S) URL or a relative reference")
		}
		if parsed.User != nil {
			return "", errors.New("plasmate: url must not include embedded credentials")
		}
	} else if parsed.Host != "" && parsed.User != nil {
		return "", errors.New("plasmate: url must not include embedded credentials")
	}
	return normalized, nil
}

func isHTTPScheme(scheme string) bool {
	return strings.EqualFold(scheme, "http") || strings.EqualFold(scheme, "https")
}

func validateSelector(selector *string) error {
	if selector == nil {
		return nil
	}
	if !utf8.ValidString(*selector) {
		return errors.New("plasmate: selector must be valid UTF-8")
	}
	if len(*selector) > MaxSelectorBytes {
		return fmt.Errorf("plasmate: selector exceeds %d bytes (got %d)", MaxSelectorBytes, len(*selector))
	}
	return nil
}

func fetchPageArguments(url string, opts FetchPageOptions) map[string]interface{} {
	args := map[string]interface{}{"url": url}
	if opts.Budget != nil {
		args["budget"] = *opts.Budget
	}
	if opts.JavaScript != nil {
		args["javascript"] = *opts.JavaScript
	}
	if opts.Selector != nil {
		args["selector"] = *opts.Selector
	}
	return args
}

// FetchPageWithOptions fetches a page with additional options.
func (c *Client) FetchPageWithOptions(url string, opts FetchPageOptions) (*Som, error) {
	normalized, err := normalizedURL(url)
	if err != nil {
		return nil, err
	}
	if opts.Budget != nil && *opts.Budget < 0 {
		return nil, errors.New("plasmate: budget must be non-negative")
	}
	if err := validateSelector(opts.Selector); err != nil {
		return nil, err
	}
	args := fetchPageArguments(normalized, opts)
	raw, err := c.callTool("fetch_page", args)
	if err != nil {
		return nil, err
	}
	return Parse(raw)
}

// OpenPage opens a page in a persistent browser session.
func (c *Client) OpenPage(url string) (*PageSession, error) {
	return c.OpenPageWithOptions(url, OpenPageOptions{})
}

// OpenPageOptions holds optional parameters for OpenPageWithOptions.
type OpenPageOptions struct {
	Selector *string // Optional SOM region, role, action, or element-id filter
	Trace    *bool   // Opt in to bounded, privacy-safe in-memory action tracing
}

func openPageArguments(url string, opts OpenPageOptions) map[string]interface{} {
	args := map[string]interface{}{"url": url}
	if opts.Selector != nil {
		args["selector"] = *opts.Selector
	}
	if opts.Trace != nil {
		args["trace"] = *opts.Trace
	}
	return args
}

// OpenPageWithOptions opens a page in a persistent browser session with
// optional initial SOM filtering and action tracing.
func (c *Client) OpenPageWithOptions(url string, opts OpenPageOptions) (*PageSession, error) {
	normalized, err := normalizedURL(url)
	if err != nil {
		return nil, err
	}
	if err := validateSelector(opts.Selector); err != nil {
		return nil, err
	}
	raw, err := c.callTool("open_page", openPageArguments(normalized, opts))
	if err != nil {
		return nil, err
	}
	session, err := decodePageSession(raw)
	if err != nil {
		return nil, err
	}
	return session, nil
}

// NavigateTo navigates an existing browser session to a new URL and returns
// the updated page SOM.
func (c *Client) NavigateTo(sessionID string, url string) (*PageSession, error) {
	return c.NavigateToWithOptions(sessionID, url, NavigateToOptions{})
}

// NavigateToOptions holds optional parameters for NavigateToWithOptions.
type NavigateToOptions struct {
	Selector *string // Optional SOM region, role, action, or element-id filter
	// Trace opts in to bounded, privacy-safe in-memory action tracing. Leave nil
	// to preserve the session's current tracing mode; false is forwarded as-is.
	Trace *bool
}

func navigateToArguments(sessionID string, url string, opts NavigateToOptions) map[string]interface{} {
	args := map[string]interface{}{
		"session_id": sessionID,
		"url":        url,
	}
	if opts.Selector != nil {
		args["selector"] = *opts.Selector
	}
	if opts.Trace != nil {
		args["trace"] = *opts.Trace
	}
	return args
}

// NavigateToWithOptions navigates an existing browser session with optional
// response filtering and returns the updated page SOM.
func (c *Client) NavigateToWithOptions(sessionID string, url string, opts NavigateToOptions) (*PageSession, error) {
	normalized, err := normalizedNavigationURL(url)
	if err != nil {
		return nil, err
	}
	if err := validateSelector(opts.Selector); err != nil {
		return nil, err
	}
	raw, err := c.callTool("navigate_to", navigateToArguments(sessionID, normalized, opts))
	if err != nil {
		return nil, err
	}
	return decodePageSession(raw)
}

// SessionStatus returns capacity and page-state details for persistent browser sessions.
func (c *Client) SessionStatus() (*SessionStatus, error) {
	raw, err := c.callTool("session_status", map[string]interface{}{})
	if err != nil {
		return nil, err
	}
	return decodeSessionStatus(raw)
}

func decodeSessionStatus(raw []byte) (*SessionStatus, error) {
	var status SessionStatus
	if err := json.Unmarshal(raw, &status); err != nil {
		return nil, fmt.Errorf("plasmate: unmarshal session status: %w", err)
	}
	return &status, nil
}

func decodePageSession(raw []byte) (*PageSession, error) {
	var payload struct {
		PageSession
		// The MCP response currently exposes SOM fields alongside session_id.
		// Keep accepting a nested som for compatibility with older clients.
		SOMVersion     string          `json:"som_version"`
		URL            string          `json:"url"`
		Title          string          `json:"title"`
		Lang           string          `json:"lang"`
		Regions        []Region        `json:"regions"`
		Meta           SomMeta         `json:"meta"`
		StructuredData *StructuredData `json:"structured_data,omitempty"`
	}
	if err := json.Unmarshal(raw, &payload); err != nil {
		return nil, fmt.Errorf("plasmate: unmarshal session: %w", err)
	}
	flatSOM := payload.Regions != nil || payload.Meta != (SomMeta{}) ||
		payload.SOMVersion != "" || payload.URL != "" || payload.Title != "" ||
		payload.Lang != "" || payload.StructuredData != nil
	if flatSOM {
		som := payload.PageSession.Som
		if payload.SOMVersion != "" {
			som.SOMVersion = payload.SOMVersion
		}
		if payload.URL != "" {
			som.URL = payload.URL
		}
		if payload.Title != "" {
			som.Title = payload.Title
		}
		if payload.Lang != "" {
			som.Lang = payload.Lang
		}
		if payload.Regions != nil {
			som.Regions = payload.Regions
		}
		if payload.Meta != (SomMeta{}) {
			som.Meta = payload.Meta
		}
		if payload.StructuredData != nil {
			som.StructuredData = payload.StructuredData
		}
		payload.PageSession.Som = som
	}
	return &payload.PageSession, nil
}

// Evaluate executes JavaScript in the page context and returns the result as a string.
func (c *Client) Evaluate(sessionID string, expression string) (string, error) {
	raw, err := c.callTool("evaluate", map[string]interface{}{
		"session_id": sessionID,
		"expression": expression,
	})
	if err != nil {
		return "", err
	}
	if raw == nil {
		return "", nil
	}
	// Try to return as string; if it's a JSON string, unquote it.
	var s string
	if err := json.Unmarshal(raw, &s); err == nil {
		return s, nil
	}
	return string(raw), nil
}

// Click clicks an element by its SOM element ID and returns the updated SOM.
func (c *Client) Click(sessionID string, elementID string) (*Som, error) {
	raw, err := c.callTool("click", map[string]interface{}{
		"session_id": sessionID,
		"element_id": elementID,
	})
	if err != nil {
		return nil, err
	}
	return Parse(raw)
}

// TypeText types text into a form control and returns the updated page SOM.
func (c *Client) TypeText(sessionID string, elementID string, text string) (*Som, error) {
	return c.TypeTextWithOptions(sessionID, elementID, text, TypeTextOptions{})
}

// TypeTextOptions holds optional parameters for TypeTextWithOptions.
type TypeTextOptions struct {
	Append *bool // Append to the existing value instead of replacing it
}

func typeTextArguments(sessionID string, elementID string, text string, opts TypeTextOptions) map[string]interface{} {
	args := map[string]interface{}{
		"session_id": sessionID,
		"element_id": elementID,
		"text":       text,
	}
	if opts.Append != nil {
		args["append"] = *opts.Append
	}
	return args
}

// TypeTextWithOptions types text into a form control with optional append
// behavior and returns the updated page SOM.
func (c *Client) TypeTextWithOptions(sessionID string, elementID string, text string, opts TypeTextOptions) (*Som, error) {
	raw, err := c.callTool("type_text", typeTextArguments(sessionID, elementID, text, opts))
	if err != nil {
		return nil, err
	}
	return Parse(raw)
}

// Clear clears a text input or textarea and returns the updated page SOM.
func (c *Client) Clear(sessionID string, elementID string) (*Som, error) {
	raw, err := c.callTool("clear", clearArguments(sessionID, elementID))
	if err != nil {
		return nil, err
	}
	return Parse(raw)
}

func clearArguments(sessionID string, elementID string) map[string]interface{} {
	return map[string]interface{}{
		"session_id": sessionID,
		"element_id": elementID,
	}
}

// SelectOption selects an option in a dropdown or native radio group and
// returns the updated page SOM.
func (c *Client) SelectOption(sessionID string, elementID string, value string) (*Som, error) {
	raw, err := c.callTool("select_option", selectOptionArguments(sessionID, elementID, value))
	if err != nil {
		return nil, err
	}
	return Parse(raw)
}

func selectOptionArguments(sessionID string, elementID string, value string) map[string]interface{} {
	return map[string]interface{}{
		"session_id": sessionID,
		"element_id": elementID,
		"value":      value,
	}
}

// Toggle toggles a checkbox or switch and returns the updated page SOM.
func (c *Client) Toggle(sessionID string, elementID string) (*Som, error) {
	raw, err := c.callTool("toggle", toggleArguments(sessionID, elementID))
	if err != nil {
		return nil, err
	}
	return Parse(raw)
}

func toggleArguments(sessionID string, elementID string) map[string]interface{} {
	return map[string]interface{}{
		"session_id": sessionID,
		"element_id": elementID,
	}
}

// ScrollOptions holds optional parameters for ScrollWithOptions.
type ScrollOptions struct {
	Direction string  // down, up, top, bottom, home, or end
	Pixels    *int    // Number of pixels for up/down; defaults to 300
	ElementID *string // Optional SOM element to scroll into view
}

// Scroll direction constants accepted by ScrollWithOptions.
const (
	ScrollDown   = "down"
	ScrollUp     = "up"
	ScrollTop    = "top"
	ScrollBottom = "bottom"
	ScrollHome   = "home"
	ScrollEnd    = "end"
)

func scrollArguments(sessionID string, opts ScrollOptions) map[string]interface{} {
	args := map[string]interface{}{"session_id": sessionID}
	if opts.Direction != "" {
		args["direction"] = opts.Direction
	}
	if opts.Pixels != nil {
		args["pixels"] = *opts.Pixels
	}
	if opts.ElementID != nil {
		args["element_id"] = *opts.ElementID
	}
	return args
}

func normalizeScrollOptions(opts ScrollOptions) (ScrollOptions, error) {
	direction := strings.ToLower(strings.TrimSpace(opts.Direction))
	switch direction {
	case "":
		// Preserve the server default when no direction is provided.
	case "down", "up", "top", "bottom":
	case "home":
		direction = ScrollTop
	case "end":
		direction = ScrollBottom
	default:
		return ScrollOptions{}, errors.New("plasmate: direction must be one of down, up, top, bottom, home, or end")
	}
	if opts.Pixels != nil && *opts.Pixels < 0 {
		return ScrollOptions{}, errors.New("plasmate: pixels must be nonnegative")
	}
	opts.Direction = direction
	return opts, nil
}

// Scroll scrolls the current page down by the server's default amount and
// returns the updated page SOM.
func (c *Client) Scroll(sessionID string) (*Som, error) {
	return c.ScrollWithOptions(sessionID, ScrollOptions{})
}

// ScrollWithOptions scrolls the current page or a SOM element into view and
// returns the updated page SOM.
func (c *Client) ScrollWithOptions(sessionID string, opts ScrollOptions) (*Som, error) {
	normalized, err := normalizeScrollOptions(opts)
	if err != nil {
		return nil, err
	}
	raw, err := c.callTool("scroll", scrollArguments(sessionID, normalized))
	if err != nil {
		return nil, err
	}
	return Parse(raw)
}

// ScrollToTop jumps to the top of the current page.
func (c *Client) ScrollToTop(sessionID string) (*Som, error) {
	return c.ScrollWithOptions(sessionID, ScrollOptions{Direction: ScrollTop})
}

// ScrollToBottom jumps to the bottom of the current page.
func (c *Client) ScrollToBottom(sessionID string) (*Som, error) {
	return c.ScrollWithOptions(sessionID, ScrollOptions{Direction: ScrollBottom})
}

// ScrollIntoView brings a SOM element into view and returns the updated page SOM.
func (c *Client) ScrollIntoView(sessionID string, elementID string) (*Som, error) {
	return c.ScrollWithOptions(sessionID, ScrollOptions{ElementID: &elementID})
}

// ClosePage closes a browser session and frees resources.
func (c *Client) ClosePage(sessionID string) error {
	_, err := c.callTool("close_page", map[string]interface{}{
		"session_id": sessionID,
	})
	return err
}

// ExtractTextOptions holds optional parameters for ExtractTextWithOptions.
type ExtractTextOptions struct {
	MaxChars   *int    // Maximum characters to return
	JavaScript *bool   // Enable JavaScript execution (defaults to true)
	Selector   *string // Optional SOM region, role, action, or element-id filter
}

func extractTextArguments(url string, opts ExtractTextOptions) map[string]interface{} {
	args := map[string]interface{}{"url": url}
	if opts.MaxChars != nil {
		args["max_chars"] = *opts.MaxChars
	}
	if opts.JavaScript != nil {
		args["javascript"] = *opts.JavaScript
	}
	if opts.Selector != nil {
		args["selector"] = *opts.Selector
	}
	return args
}

// ExtractText fetches a page and returns clean, readable text.
func (c *Client) ExtractText(url string) (string, error) {
	return c.ExtractTextWithOptions(url, ExtractTextOptions{})
}

// ExtractTextWithOptions fetches a page and returns clean, readable text with
// optional character and SOM selector limits.
func (c *Client) ExtractTextWithOptions(url string, opts ExtractTextOptions) (string, error) {
	normalized, err := normalizedURL(url)
	if err != nil {
		return "", err
	}
	if opts.MaxChars != nil && *opts.MaxChars < 0 {
		return "", errors.New("plasmate: max_chars must be non-negative")
	}
	if err := validateSelector(opts.Selector); err != nil {
		return "", err
	}
	raw, err := c.callTool("extract_text", extractTextArguments(normalized, opts))
	if err != nil {
		return "", err
	}
	if raw == nil {
		return "", nil
	}
	var s string
	if err := json.Unmarshal(raw, &s); err == nil {
		return s, nil
	}
	return string(raw), nil
}

// ExtractLinksOptions holds optional parameters for ExtractLinksWithOptions.
type ExtractLinksOptions struct {
	JavaScript *bool   // Enable JavaScript execution (defaults to true)
	MaxLinks   *int    // Maximum number of URLs to return
	Selector   *string // Optional SOM region, role, action, or element-id filter
}

func extractLinksArguments(url string, opts ExtractLinksOptions) map[string]interface{} {
	args := map[string]interface{}{"url": url}
	if opts.JavaScript != nil {
		args["javascript"] = *opts.JavaScript
	}
	if opts.MaxLinks != nil {
		args["max_links"] = *opts.MaxLinks
	}
	if opts.Selector != nil {
		args["selector"] = *opts.Selector
	}
	return args
}

// ExtractLinks fetches a page and returns deduplicated outbound URLs.
func (c *Client) ExtractLinks(url string) ([]string, error) {
	return c.ExtractLinksWithOptions(url, ExtractLinksOptions{})
}

// ExtractLinksWithOptions fetches links with optional JavaScript and SOM
// selector and result-count limits.
func (c *Client) ExtractLinksWithOptions(url string, opts ExtractLinksOptions) ([]string, error) {
	normalized, err := normalizedURL(url)
	if err != nil {
		return nil, err
	}
	if opts.MaxLinks != nil && *opts.MaxLinks < 0 {
		return nil, errors.New("plasmate: max_links must be non-negative")
	}
	if err := validateSelector(opts.Selector); err != nil {
		return nil, err
	}
	raw, err := c.callTool("extract_links", extractLinksArguments(normalized, opts))
	if err != nil {
		return nil, err
	}
	if raw == nil {
		return []string{}, nil
	}
	var links []string
	if err := json.Unmarshal(raw, &links); err == nil {
		return normalizeExtractedLinks(links), nil
	}

	// The MCP tool's canonical response is plain text containing one URL per
	// line. Keep accepting a JSON string or array for compatibility with older
	// fixtures and integrations that modeled the response as structured JSON.
	var deliveredText string
	if err := json.Unmarshal(raw, &deliveredText); err != nil {
		deliveredText = string(raw)
	}
	if deliveredText == "" {
		return []string{}, nil
	}
	lines := strings.Split(deliveredText, "\n")
	links = make([]string, 0, len(lines))
	for _, line := range lines {
		links = append(links, line)
	}
	return normalizeExtractedLinks(links), nil
}

// normalizeExtractedLinks keeps the SDK's deduplicated-link contract stable
// across structured and newline-delimited MCP responses.
func normalizeExtractedLinks(links []string) []string {
	if len(links) == 0 {
		return []string{}
	}
	seen := make(map[string]struct{}, len(links))
	result := make([]string, 0, len(links))
	for _, link := range links {
		link = strings.TrimSpace(link)
		if link == "" {
			continue
		}
		if _, ok := seen[link]; ok {
			continue
		}
		seen[link] = struct{}{}
		result = append(result, link)
	}
	return result
}
