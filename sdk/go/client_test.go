package plasmate

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
	"time"
)

func TestPageSessionDecodesCacheRestored(t *testing.T) {
	var session PageSession
	if err := json.Unmarshal([]byte(`{"session_id":"s1","cache_restored":true}`), &session); err != nil {
		t.Fatalf("unmarshal page session: %v", err)
	}
	if !session.CacheRestored {
		t.Fatalf("cache_restored = false, want true")
	}
}

func TestInitializedNotificationOmitsRequestID(t *testing.T) {
	request, err := json.Marshal(jsonRPCRequest{
		JSONRPC: "2.0",
		Method:  "notifications/initialized",
	})
	if err != nil {
		t.Fatalf("marshal initialized notification: %v", err)
	}

	var decoded map[string]json.RawMessage
	if err := json.Unmarshal(request, &decoded); err != nil {
		t.Fatalf("decode initialized notification: %v", err)
	}
	if _, ok := decoded["id"]; ok {
		t.Fatalf("initialized notification unexpectedly included id: %s", request)
	}
}

func TestStartSendsInitializedNotificationWithoutRequestID(t *testing.T) {
	dir := t.TempDir()
	marker := filepath.Join(dir, "initialized.json")
	shellMarker := "'" + strings.ReplaceAll(marker, "'", "'\\''") + "'"
	script := fmt.Sprintf(`#!/bin/sh
while IFS= read -r request; do
	printf '%%s\n' "$request" >> %s
  case "$request" in
    *'"method":"initialize"'*)
      printf '%%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
  esac
done
`, shellMarker)
	fixture := filepath.Join(dir, "mcp-init-notification.sh")
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	if err := client.ensureStarted(); err != nil {
		t.Fatalf("ensureStarted: %v", err)
	}
	var requestLog []byte
	var err error
	for attempt := 0; attempt < 100; attempt++ {
		requestLog, err = os.ReadFile(marker)
		if err == nil && strings.Contains(string(requestLog), "notifications/initialized") {
			break
		}
		time.Sleep(10 * time.Millisecond)
	}
	client.Close()

	requestLog, err = os.ReadFile(marker)
	if err != nil {
		t.Fatalf("read initialized notification: %v", err)
	}
	lines := strings.Split(strings.TrimSpace(string(requestLog)), "\n")
	if len(lines) < 2 {
		t.Fatalf("request log = %q, want initialize and initialized notification", requestLog)
	}
	request := []byte(lines[len(lines)-1])
	var decoded map[string]json.RawMessage
	if err := json.Unmarshal(request, &decoded); err != nil {
		t.Fatalf("decode initialized notification: %v", err)
	}
	if _, ok := decoded["id"]; ok {
		t.Fatalf("initialized notification unexpectedly included id: %s", request)
	}
}

func TestOpenPagePayloadDecodesFlatSOM(t *testing.T) {
	raw := []byte(`{"session_id":"s1","title":"Example","url":"https://example.com","som_version":"1.0","regions":[{"id":"main","role":"main","elements":[]}],"meta":{"html_bytes":42,"som_bytes":84,"element_count":1,"interactive_count":0}}`)
	session, err := decodePageSession(raw)
	if err != nil {
		t.Fatalf("unmarshal open_page payload: %v", err)
	}
	if session.SessionID != "s1" || session.Som.Title != "Example" {
		t.Fatalf("decoded session = %#v, want session and flat SOM", session)
	}
	if len(session.Som.Regions) != 1 || session.Som.Meta.HTMLBytes != 42 {
		t.Fatalf("decoded SOM = %#v, want flat regions and metadata", session.Som)
	}
}

func TestOpenPagePayloadDecodesFlatSOMWithoutRegions(t *testing.T) {
	raw := []byte(`{"session_id":"s1","som_version":"1.0","meta":{"html_bytes":42}}`)
	session, err := decodePageSession(raw)
	if err != nil {
		t.Fatalf("unmarshal open_page payload: %v", err)
	}
	if session.Som.SOMVersion != "1.0" || session.Som.Meta.HTMLBytes != 42 {
		t.Fatalf("decoded SOM = %#v, want flat version and metadata", session.Som)
	}
}

func TestOpenPagePayloadMergesSparseFlatSOMWithNestedSOM(t *testing.T) {
	raw := []byte(`{"session_id":"s1","som":{"title":"Nested","regions":[{"id":"main","role":"main","elements":[]}]},"meta":{"html_bytes":42}}`)
	session, err := decodePageSession(raw)
	if err != nil {
		t.Fatalf("unmarshal open_page payload: %v", err)
	}
	if session.Som.Title != "Nested" || len(session.Som.Regions) != 1 || session.Som.Meta.HTMLBytes != 42 {
		t.Fatalf("decoded SOM = %#v, want nested fields plus flat metadata", session.Som)
	}
}

func TestInitializeFailureCleansUpSubprocess(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-init-failure.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"fixture initialization failed"}}'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	_, err := client.FetchPage("https://example.com")
	if err == nil || !strings.Contains(err.Error(), "fixture initialization failed") {
		t.Fatalf("FetchPage error = %v, want initialization failure", err)
	}
	if client.cmd != nil || client.stdin != nil || client.scanner != nil || client.initialized {
		t.Fatalf("client retained failed subprocess state: cmd=%v stdin=%v scanner=%v initialized=%v", client.cmd, client.stdin != nil, client.scanner != nil, client.initialized)
	}
	_, err = client.FetchPage("https://example.com")
	if err == nil || !strings.Contains(err.Error(), "fixture initialization failed") {
		t.Fatalf("retry FetchPage error = %v, want initialization failure after restarting the client", err)
	}
}

func TestNavigateToPayloadDecodesFlatSOM(t *testing.T) {
	raw := []byte(`{"session_id":"s1","title":"Next","url":"https://example.com/next","cache_restored":true,"regions":[{"id":"main","role":"main","elements":[]}]}`)
	session, err := decodePageSession(raw)
	if err != nil {
		t.Fatalf("unmarshal navigate_to payload: %v", err)
	}
	if session.SessionID != "s1" || session.Som.Title != "Next" || session.Som.URL != "https://example.com/next" {
		t.Fatalf("decoded session = %#v, want navigation session and flat SOM", session)
	}
	if !session.CacheRestored || len(session.Som.Regions) != 1 {
		t.Fatalf("decoded navigation SOM = %#v, want restored session with one region", session)
	}
}

func TestSessionStatusDecodesInventory(t *testing.T) {
	raw := []byte(`{"active_sessions":1,"max_sessions":10,"available_sessions":9,"oldest_session_age_ms":42,"longest_idle_ms":7,"sessions":[{"session_id":"s1","url":"https://example.com","title":"Example","age_ms":42,"idle_ms":7,"has_page":true,"has_structured_data":false,"has_effective_html":true,"node_count":3,"html_bytes":120,"effective_html_bytes":100,"som_bytes":80,"element_count":2,"interactive_count":1,"disabled_count":0,"readonly_count":1}]}`)
	status, err := decodeSessionStatus(raw)
	if err != nil {
		t.Fatalf("unmarshal session status: %v", err)
	}
	if status.ActiveSessions != 1 || status.AvailableSessions != 9 || len(status.Sessions) != 1 {
		t.Fatalf("decoded status = %#v, want one active session with nine slots available", status)
	}
	session := status.Sessions[0]
	if session.SessionID != "s1" || session.URL == nil || *session.URL != "https://example.com" || session.NodeCount != 3 {
		t.Fatalf("decoded session summary = %#v, want page details", session)
	}
	if session.DisabledCount == nil || *session.DisabledCount != 0 || session.ReadonlyCount == nil || *session.ReadonlyCount != 1 {
		t.Fatalf("decoded blocked counts = disabled=%v readonly=%v, want 0/1", session.DisabledCount, session.ReadonlyCount)
	}
}

func TestFetchPageArgumentsIncludeSelector(t *testing.T) {
	budget := 512
	javascript := false
	selector := "interactive"

	got := fetchPageArguments("fixture", FetchPageOptions{
		Budget:     &budget,
		JavaScript: &javascript,
		Selector:   &selector,
	})
	want := map[string]interface{}{
		"url":        "fixture",
		"budget":     512,
		"javascript": false,
		"selector":   "interactive",
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("fetchPage arguments = %#v, want %#v", got, want)
	}
}

func TestFetchPageArgumentsOmitNilSelector(t *testing.T) {
	got := fetchPageArguments("fixture", FetchPageOptions{})
	if _, ok := got["selector"]; ok {
		t.Fatalf("fetchPage arguments unexpectedly included nil selector: %#v", got)
	}
}

func TestFetchPageRejectsNegativeBudget(t *testing.T) {
	budget := -1
	client := NewClient(WithBinary("missing-plasmate-binary"))
	defer client.Close()

	som, err := client.FetchPageWithOptions("https://example.com", FetchPageOptions{Budget: &budget})
	if err == nil || err.Error() != "plasmate: budget must be non-negative" {
		t.Fatalf("FetchPageWithOptions error = %v, want negative budget validation", err)
	}
	if som != nil {
		t.Fatalf("FetchPageWithOptions SOM = %#v, want nil on validation error", som)
	}
}

func TestValidateSelectorUsesUTF8ByteLimit(t *testing.T) {
	valid := strings.Repeat("é", MaxSelectorBytes/2)
	if err := validateSelector(&valid); err != nil {
		t.Fatalf("validateSelector(%d bytes) = %v, want nil", len(valid), err)
	}

	tooLong := valid + "é"
	if err := validateSelector(&tooLong); err == nil || err.Error() != "plasmate: selector exceeds 256 bytes (got 258)" {
		t.Fatalf("validateSelector(%d bytes) = %v, want byte-limit error", len(tooLong), err)
	}
}

func TestValidateURLMatchesMCPBoundary(t *testing.T) {
	tests := []struct {
		name string
		url  string
		want string
	}{
		{name: "empty", url: " ", want: "plasmate: url must not be empty"},
		{name: "invalid UTF-8", url: string([]byte{'h', 't', 't', 'p', 's', ':', '/', '/', 'e', 'x', 'a', 'm', 'p', 'l', 'e', '.', 'c', 'o', 'm', '/', 0xff}), want: "plasmate: url must be valid UTF-8"},
		{name: "relative", url: "/docs", want: "plasmate: url must be an absolute HTTP(S) URL"},
		{name: "credentials", url: "https://user:pass@example.com", want: "plasmate: url must not include embedded credentials"},
		{name: "oversized", url: "https://example.com/" + strings.Repeat("x", MaxURLBytes), want: "plasmate: url exceeds 4096 bytes (got 4116)"},
	}

	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			if err := validateURL(test.url); err == nil || err.Error() != test.want {
				t.Fatalf("validateURL(%q) = %v, want %q", test.url, err, test.want)
			}
		})
	}
}

func TestNormalizedURLTrimsWhitespaceBeforeMCPCall(t *testing.T) {
	normalized, err := normalizedURL(" \thttps://example.com/docs\n ")
	if err != nil {
		t.Fatalf("normalizedURL returned error: %v", err)
	}
	if normalized != "https://example.com/docs" {
		t.Fatalf("normalizedURL = %q, want trimmed absolute URL", normalized)
	}
}

func TestNormalizedURLAcceptsCaseInsensitiveHTTPSchemes(t *testing.T) {
	for _, raw := range []string{"HTTP://example.com/docs", "HTTPS://example.com/docs"} {
		t.Run(raw, func(t *testing.T) {
			normalized, err := normalizedURL(raw)
			if err != nil {
				t.Fatalf("normalizedURL(%q) returned error: %v", raw, err)
			}
			if normalized != raw {
				t.Fatalf("normalizedURL(%q) = %q, want original spelling", raw, normalized)
			}
		})
	}
}

func TestNormalizedNavigationURLAllowsRelativeReferences(t *testing.T) {
	for _, raw := range []string{"/docs", "?tab=api", "#examples", "//example.com/docs", "https://example.com/docs", "HTTPS://example.com/docs"} {
		t.Run(raw, func(t *testing.T) {
			normalized, err := normalizedNavigationURL(" \t" + raw + "\n ")
			if err != nil {
				t.Fatalf("normalizedNavigationURL(%q) returned error: %v", raw, err)
			}
			if normalized != raw {
				t.Fatalf("normalizedNavigationURL(%q) = %q, want %q", raw, normalized, raw)
			}
		})
	}
}

func TestNormalizedNavigationURLRejectsUnsupportedAbsoluteReferences(t *testing.T) {
	for _, raw := range []string{"javascript:alert(1)", "https://user:pass@example.com", "//", "///docs"} {
		t.Run(raw, func(t *testing.T) {
			if _, err := normalizedNavigationURL(raw); err == nil {
				t.Fatalf("normalizedNavigationURL(%q) = nil error, want rejection", raw)
			}
		})
	}
}

func TestNormalizedNavigationURLRejectsSchemeRelativeCredentials(t *testing.T) {
	if _, err := normalizedNavigationURL("//user:pass@example.com/docs"); err == nil || err.Error() != "plasmate: url must not include embedded credentials" {
		t.Fatalf("normalizedNavigationURL scheme-relative credentials error = %v, want credential rejection", err)
	}
}

func TestFetchPageRejectsInvalidURLBeforeStartingClient(t *testing.T) {
	client := NewClient(WithBinary("missing-plasmate-binary"))
	defer client.Close()

	som, err := client.FetchPage("not-a-url")
	if err == nil || err.Error() != "plasmate: url must be an absolute HTTP(S) URL" {
		t.Fatalf("FetchPage error = %v, want URL validation", err)
	}
	if som != nil {
		t.Fatalf("FetchPage SOM = %#v, want nil on validation error", som)
	}
	if client.cmd != nil {
		t.Fatal("FetchPage started the MCP client before validating the URL")
	}
}

func TestValidateSelectorRejectsInvalidUTF8BeforeStartingClient(t *testing.T) {
	selector := string([]byte{'m', 'a', 'i', 'n', 0xff})
	client := NewClient(WithBinary("missing-plasmate-binary"))
	defer client.Close()

	som, err := client.FetchPageWithOptions("https://example.com", FetchPageOptions{Selector: &selector})
	if err == nil || err.Error() != "plasmate: selector must be valid UTF-8" {
		t.Fatalf("FetchPageWithOptions error = %v, want invalid UTF-8 validation", err)
	}
	if som != nil {
		t.Fatalf("FetchPageWithOptions SOM = %#v, want nil on validation error", som)
	}
}

func TestFetchPageRejectsOversizedSelectorBeforeStartingClient(t *testing.T) {
	selector := strings.Repeat("x", MaxSelectorBytes+1)
	client := NewClient(WithBinary("missing-plasmate-binary"))
	defer client.Close()

	som, err := client.FetchPageWithOptions("https://example.com", FetchPageOptions{Selector: &selector})
	if err == nil || err.Error() != "plasmate: selector exceeds 256 bytes (got 257)" {
		t.Fatalf("FetchPageWithOptions error = %v, want selector validation", err)
	}
	if som != nil {
		t.Fatalf("FetchPageWithOptions SOM = %#v, want nil on validation error", som)
	}
}

func TestOpenPageArgumentsIncludeOptions(t *testing.T) {
	selector := "main"
	trace := true

	got := openPageArguments("fixture", OpenPageOptions{
		Selector: &selector,
		Trace:    &trace,
	})
	want := map[string]interface{}{
		"url":      "fixture",
		"selector": "main",
		"trace":    true,
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("open_page arguments = %#v, want %#v", got, want)
	}
}

func TestOpenPageArgumentsOmitNilOptions(t *testing.T) {
	got := openPageArguments("fixture", OpenPageOptions{})
	if len(got) != 1 || got["url"] != "fixture" {
		t.Fatalf("open_page arguments = %#v, want only fixture URL", got)
	}
}

func TestNavigateToArgumentsIncludeSelector(t *testing.T) {
	selector := "main"
	trace := true

	got := navigateToArguments("s1", "/next", NavigateToOptions{Selector: &selector, Trace: &trace})
	want := map[string]interface{}{
		"session_id": "s1",
		"url":        "/next",
		"selector":   "main",
		"trace":      true,
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("navigate_to arguments = %#v, want %#v", got, want)
	}
}

func TestNavigateToArgumentsIncludeFalseTrace(t *testing.T) {
	trace := false

	got := navigateToArguments("s1", "/next", NavigateToOptions{Trace: &trace})
	if value, ok := got["trace"]; !ok || value != false {
		t.Fatalf("navigate_to arguments trace = %#v, want explicit false: %#v", got["trace"], got)
	}
}

func TestNavigateToArgumentsOmitNilOptions(t *testing.T) {
	got := navigateToArguments("s1", "/next", NavigateToOptions{})
	want := map[string]interface{}{
		"session_id": "s1",
		"url":        "/next",
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("navigate_to arguments = %#v, want %#v", got, want)
	}
}

func TestTypeTextArgumentsIncludeAppend(t *testing.T) {
	appendText := true

	got := typeTextArguments("s1", "e5", " world", TypeTextOptions{Append: &appendText})
	want := map[string]interface{}{
		"session_id": "s1",
		"element_id": "e5",
		"text":       " world",
		"append":     true,
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("type_text arguments = %#v, want %#v", got, want)
	}
}

func TestTypeTextArgumentsOmitNilAppend(t *testing.T) {
	got := typeTextArguments("s1", "e5", "hello", TypeTextOptions{})
	want := map[string]interface{}{
		"session_id": "s1",
		"element_id": "e5",
		"text":       "hello",
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("type_text arguments = %#v, want %#v", got, want)
	}
}

func TestClearArguments(t *testing.T) {
	got := clearArguments("s1", "e5")
	want := map[string]interface{}{
		"session_id": "s1",
		"element_id": "e5",
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("clear arguments = %#v, want %#v", got, want)
	}
}

func TestSelectOptionArguments(t *testing.T) {
	got := selectOptionArguments("s1", "e5", "premium")
	want := map[string]interface{}{
		"session_id": "s1",
		"element_id": "e5",
		"value":      "premium",
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("select_option arguments = %#v, want %#v", got, want)
	}
}

func TestToggleArguments(t *testing.T) {
	got := toggleArguments("s1", "e5")
	want := map[string]interface{}{
		"session_id": "s1",
		"element_id": "e5",
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("toggle arguments = %#v, want %#v", got, want)
	}
}

func TestScrollArgumentsIncludeOptions(t *testing.T) {
	pixels := 640
	elementID := "e5"

	got := scrollArguments("s1", ScrollOptions{
		Direction: "bottom",
		Pixels:    &pixels,
		ElementID: &elementID,
	})
	want := map[string]interface{}{
		"session_id": "s1",
		"direction":  "bottom",
		"pixels":     640,
		"element_id": "e5",
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("scroll arguments = %#v, want %#v", got, want)
	}
}

func TestScrollArgumentsOmitDefaults(t *testing.T) {
	got := scrollArguments("s1", ScrollOptions{})
	want := map[string]interface{}{"session_id": "s1"}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("scroll arguments = %#v, want %#v", got, want)
	}
}

func TestScrollDirectionConstants(t *testing.T) {
	want := map[string]string{
		"down":   ScrollDown,
		"up":     ScrollUp,
		"top":    ScrollTop,
		"bottom": ScrollBottom,
		"home":   ScrollHome,
		"end":    ScrollEnd,
	}

	for name, got := range want {
		if got != name {
			t.Errorf("scroll direction %q = %q, want %q", name, got, name)
		}
	}
}

func TestNormalizeScrollOptionsMatchesMCP(t *testing.T) {
	pixels := 640
	got, err := normalizeScrollOptions(ScrollOptions{Direction: " HOME ", Pixels: &pixels})
	if err != nil {
		t.Fatalf("normalizeScrollOptions returned error: %v", err)
	}
	if got.Direction != ScrollTop || got.Pixels == nil || *got.Pixels != pixels {
		t.Fatalf("normalized scroll options = %#v, want top and %d pixels", got, pixels)
	}
}

func TestNormalizeScrollOptionsRejectsInvalidValues(t *testing.T) {
	negative := -1
	tests := []struct {
		name string
		opts ScrollOptions
		want string
	}{
		{name: "direction", opts: ScrollOptions{Direction: "dwon"}, want: "plasmate: direction must be one of down, up, top, bottom, home, or end"},
		{name: "pixels", opts: ScrollOptions{Pixels: &negative}, want: "plasmate: pixels must be nonnegative"},
	}
	for _, test := range tests {
		t.Run(test.name, func(t *testing.T) {
			if _, err := normalizeScrollOptions(test.opts); err == nil || err.Error() != test.want {
				t.Fatalf("normalizeScrollOptions(%#v) = %v, want %q", test.opts, err, test.want)
			}
		})
	}
}

func TestScrollRejectsInvalidOptionsBeforeStartingClient(t *testing.T) {
	client := NewClient(WithBinary("missing-plasmate-binary"))
	defer client.Close()

	_, err := client.ScrollWithOptions("s1", ScrollOptions{Direction: "sideways"})
	if err == nil || err.Error() != "plasmate: direction must be one of down, up, top, bottom, home, or end" {
		t.Fatalf("ScrollWithOptions error = %v, want local validation", err)
	}
	if client.cmd != nil {
		t.Fatal("ScrollWithOptions started the MCP client before validating options")
	}
}

func TestScrollIntoViewArguments(t *testing.T) {
	elementID := "e9"
	got := scrollArguments("s1", ScrollOptions{ElementID: &elementID})
	want := map[string]interface{}{
		"session_id": "s1",
		"element_id": "e9",
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("scroll into view arguments = %#v, want %#v", got, want)
	}
}

func TestExtractTextArgumentsIncludeOptions(t *testing.T) {
	maxChars := 1200
	javascript := false
	selector := "main"

	got := extractTextArguments("fixture", ExtractTextOptions{
		MaxChars:   &maxChars,
		JavaScript: &javascript,
		Selector:   &selector,
	})
	want := map[string]interface{}{
		"url":        "fixture",
		"max_chars":  1200,
		"javascript": false,
		"selector":   "main",
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("extract_text arguments = %#v, want %#v", got, want)
	}
}

func TestExtractTextArgumentsOmitNilOptions(t *testing.T) {
	got := extractTextArguments("fixture", ExtractTextOptions{})
	if len(got) != 1 || got["url"] != "fixture" {
		t.Fatalf("extract_text arguments = %#v, want only fixture URL", got)
	}
}

func TestExtractTextRejectsNegativeMaxChars(t *testing.T) {
	maxChars := -1
	client := NewClient(WithBinary("missing-plasmate-binary"))
	defer client.Close()

	text, err := client.ExtractTextWithOptions("https://example.com", ExtractTextOptions{MaxChars: &maxChars})
	if err == nil || err.Error() != "plasmate: max_chars must be non-negative" {
		t.Fatalf("ExtractTextWithOptions error = %v, want negative max_chars validation", err)
	}
	if text != "" {
		t.Fatalf("ExtractTextWithOptions text = %q, want empty result on validation error", text)
	}
}

func TestExtractLinksArgumentsIncludeOptions(t *testing.T) {
	javascript := false
	maxLinks := 3
	selector := "main"

	got := extractLinksArguments("fixture", ExtractLinksOptions{
		JavaScript: &javascript,
		MaxLinks:   &maxLinks,
		Selector:   &selector,
	})
	want := map[string]interface{}{
		"url":        "fixture",
		"javascript": false,
		"max_links":  3,
		"selector":   "main",
	}

	if !reflect.DeepEqual(got, want) {
		t.Fatalf("extract_links arguments = %#v, want %#v", got, want)
	}
}

func TestExtractLinksArgumentsOmitNilOptions(t *testing.T) {
	got := extractLinksArguments("fixture", ExtractLinksOptions{})
	if len(got) != 1 || got["url"] != "fixture" {
		t.Fatalf("extract_links arguments = %#v, want only fixture URL", got)
	}
}

func TestExtractLinksRejectsNegativeMaxLinks(t *testing.T) {
	maxLinks := -1
	client := NewClient(WithBinary("missing-plasmate-binary"))
	defer client.Close()

	links, err := client.ExtractLinksWithOptions("https://example.com", ExtractLinksOptions{MaxLinks: &maxLinks})
	if err == nil || err.Error() != "plasmate: max_links must be non-negative" {
		t.Fatalf("ExtractLinksWithOptions error = %v, want negative max_links validation", err)
	}
	if links != nil {
		t.Fatalf("ExtractLinksWithOptions links = %#v, want nil on validation error", links)
	}
}

func TestExtractLinksDecodesNewlineDelimitedToolText(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-extract-links.sh")
	if err := os.WriteFile(fixture, []byte(`#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
	      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"https://example.test/a\nhttps://example.test/b\n"}]}}'
      ;;
  esac
done
`), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	links, err := client.ExtractLinks("https://example.com")
	if err != nil {
		t.Fatalf("ExtractLinks error = %v, want newline-delimited tool text decoded", err)
	}
	want := []string{"https://example.test/a", "https://example.test/b"}
	if !reflect.DeepEqual(links, want) {
		t.Fatalf("ExtractLinks = %#v, want %#v", links, want)
	}
}

func TestExtractLinksNormalizesStructuredDuplicates(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-extract-links-duplicates.sh")
	if err := os.WriteFile(fixture, []byte(`#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[],"structuredContent":{"result":[" https://example.test/a ","https://example.test/b","https://example.test/a"," "]}}}'
      ;;
  esac
done
`), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	links, err := client.ExtractLinks("https://example.com")
	if err != nil {
		t.Fatalf("ExtractLinks error = %v, want normalized structured links", err)
	}
	want := []string{"https://example.test/a", "https://example.test/b"}
	if !reflect.DeepEqual(links, want) {
		t.Fatalf("ExtractLinks = %#v, want %#v", links, want)
	}
}

func TestExtractLinksDecodesNullAsEmptySlice(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-extract-links-null.sh")
	if err := os.WriteFile(fixture, []byte(`#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"null"}]}}'
      ;;
  esac
done
`), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	links, err := client.ExtractLinks("https://example.com")
	if err != nil {
		t.Fatalf("ExtractLinks error = %v, want null decoded as empty slice", err)
	}
	if links == nil || len(links) != 0 {
		t.Fatalf("ExtractLinks = %#v, want non-nil empty slice", links)
	}
}

func TestExtractLinksDecodesWhitespaceAsNonNilEmptySlice(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-extract-links-whitespace.sh")
	if err := os.WriteFile(fixture, []byte(`#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":" \n\t"}]}}'
      ;;
  esac
done
`), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	links, err := client.ExtractLinks("https://example.com")
	if err != nil {
		t.Fatalf("ExtractLinks error = %v, want whitespace-only output decoded", err)
	}
	if links == nil || len(links) != 0 {
		t.Fatalf("ExtractLinks = %#v, want non-nil empty slice", links)
	}
}

func TestEmptyToolErrorKeepsBoundedMessage(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	if err := os.WriteFile(fixture, []byte(`#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":""}],"isError":true}}'
      ;;
  esac
done
`), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	_, err := client.FetchPage("https://example.com")
	if err == nil || err.Error() != "unknown error" {
		t.Fatalf("FetchPage error = %v, want bounded unknown error", err)
	}
}

func TestToolErrorUsesFirstNonEmptyContentText(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	if err := os.WriteFile(fixture, []byte(`#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"image","text":""},{"type":"text","text":"diagnostic from second block"}],"isError":true}}'
      ;;
  esac
done
`), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	_, err := client.FetchPage("https://example.com")
	if err == nil || err.Error() != "diagnostic from second block" {
		t.Fatalf("FetchPage error = %v, want later text diagnostic", err)
	}
}

func TestToolErrorUsesStructuredDiagnosticWhenContentIsEmpty(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[],"isError":true,"structuredContent":{"error":"structured diagnostic"}}}'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	_, err := client.FetchPage("https://example.com")
	if err == nil || err.Error() != "structured diagnostic" {
		t.Fatalf("FetchPage error = %v, want structured diagnostic", err)
	}
}

func TestToolErrorPreservesUnlabelledStructuredDiagnostic(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[],"isError":true,"structuredContent":{"error":{"code":"navigation_failed","retryable":true}}}}'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	_, err := client.FetchPage("https://example.com")
	if err == nil || err.Error() != `{"code":"navigation_failed","retryable":true}` {
		t.Fatalf("FetchPage error = %v, want compact structured diagnostic", err)
	}
}

func TestToolErrorDecodesStructuredMessageObject(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[],"isError":true,"structuredContent":{"message":{"detail":"object diagnostic"}}}}'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	_, err := client.FetchPage("https://example.com")
	if err == nil || err.Error() != "object diagnostic" {
		t.Fatalf("FetchPage error = %v, want object diagnostic", err)
	}
}

func TestToolErrorUsesStructuredResultWhenContentIsEmpty(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[],"isError":true,"structuredContent":{"result":"modern structured diagnostic"}}}'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	_, err := client.FetchPage("https://example.com")
	if err == nil || err.Error() != "modern structured diagnostic" {
		t.Fatalf("FetchPage error = %v, want modern structured diagnostic", err)
	}
}

func TestToolErrorDiagnosticIsBounded(t *testing.T) {
	diagnostic := strings.Repeat("x", 5000)
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := fmt.Sprintf(`#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"%s"}],"isError":true}}'
      ;;
  esac
done
`, diagnostic)
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	_, err := client.FetchPage("https://example.com")
	if err == nil {
		t.Fatal("FetchPage returned nil error for a failed tool result")
	}
	got := []rune(err.Error())
	if len(got) != 200 || got[len(got)-1] != '…' {
		t.Fatalf("FetchPage error length/marker = %d/%q, want 200/ellipsis", len(got), got[len(got)-1])
	}
}

func TestRPCIgnoresMismatchedResponses(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":99,"result":{"protocolVersion":"wrong"}}'
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":98,"result":{"content":[]}}'
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"expected tool failure"}],"isError":true}}'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	_, err := client.FetchPage("https://example.com")
	if err == nil || err.Error() != "expected tool failure" {
		t.Fatalf("FetchPage error = %v, want mismatched responses ignored", err)
	}
}

func TestRPCAcceptsResponseEmbeddedInDiagnosticLine(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' 'INFO wrapper: {"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' 'INFO wrapper: {"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"{\"title\":\"Embedded page\",\"regions\":[]}"}]}} trailing diagnostic'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	som, err := client.FetchPage("https://example.com")
	if err != nil {
		t.Fatalf("FetchPage error = %v, want embedded JSON-RPC response decoded", err)
	}
	if som.Title != "Embedded page" {
		t.Fatalf("FetchPage title = %q, want embedded page", som.Title)
	}
}

func TestStructuredToolResultFallback(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[],"structuredContent":{"result":{"title":"Structured page","regions":[]}}}}'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	som, err := client.FetchPage("https://example.com")
	if err != nil {
		t.Fatalf("FetchPage error = %v, want structured result decoded", err)
	}
	if som.Title != "Structured page" {
		t.Fatalf("FetchPage title = %q, want structured page", som.Title)
	}
}

func TestStructuredToolResultPreferredOverText(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"human-readable summary"}],"structuredContent":{"result":{"title":"Canonical page","regions":[]}}}}'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	som, err := client.FetchPage("https://example.com")
	if err != nil {
		t.Fatalf("FetchPage error = %v, want structured result decoded", err)
	}
	if som.Title != "Canonical page" {
		t.Fatalf("FetchPage title = %q, want canonical structured page", som.Title)
	}
}

func TestToolResultUsesFirstNonEmptyContentText(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"image","text":""},{"type":"text","text":"{\"title\":\"Later block\",\"regions\":[]}"}]}}'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	som, err := client.FetchPage("https://example.com")
	if err != nil {
		t.Fatalf("FetchPage error = %v, want later text block decoded", err)
	}
	if som.Title != "Later block" {
		t.Fatalf("FetchPage title = %q, want later block", som.Title)
	}
}

func TestToolResultConcatenatesTextContentBlocks(t *testing.T) {
	dir := t.TempDir()
	fixture := filepath.Join(dir, "mcp-fixture.sh")
	script := `#!/bin/sh
while IFS= read -r request; do
  case "$request" in
    *'"method":"initialize"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05"}}'
      ;;
    *'"method":"tools/call"'*)
      printf '%s\n' '{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"first block"},{"type":"text","text":"second block"}]}}'
      ;;
  esac
done
`
	if err := os.WriteFile(fixture, []byte(script), 0o700); err != nil {
		t.Fatalf("write fixture: %v", err)
	}

	client := NewClient(WithBinary(fixture))
	defer client.Close()
	text, err := client.ExtractText("https://example.com")
	if err != nil {
		t.Fatalf("ExtractText error = %v, want all text blocks decoded", err)
	}
	if text != "first block\nsecond block" {
		t.Fatalf("ExtractText = %q, want concatenated text blocks", text)
	}
}
