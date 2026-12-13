package plasmate

import (
	"encoding/json"
	"os"
	"reflect"
	"strings"
	"testing"
)

var testSOM = `{
  "som_version": "1.0",
  "url": "https://example.com",
  "title": "Example Page",
  "lang": "en",
  "regions": [
    {
      "id": "r_navigation",
      "role": "navigation",
      "label": "Main nav",
      "elements": [
        {
          "id": "e1",
          "role": "link",
          "text": "Home",
          "actions": ["click"],
          "attrs": {"href": "/"}
        },
        {
          "id": "e2",
          "role": "link",
          "text": "About Us",
          "actions": ["click"],
          "attrs": {"href": "/about"}
        }
      ]
    },
    {
      "id": "r_main",
      "role": "main",
      "elements": [
        {
          "id": "e3",
          "role": "heading",
          "text": "Welcome",
          "attrs": {"level": 1}
        },
        {
          "id": "e4",
          "role": "paragraph",
          "text": "Hello world, this is a test page."
        },
        {
          "id": "e5",
          "role": "text_input",
          "label": "Search",
          "actions": ["click", "type", "clear"],
          "attrs": {"input_type": "text", "placeholder": "Search...", "aria_disabled": true}
        },
        {
          "id": "e6",
          "role": "button",
          "text": "Submit",
          "actions": ["click"]
        },
        {
          "id": "e7",
          "role": "image",
          "attrs": {"src": "/hero.png", "srcset": "/hero.png 1x, /hero@2x.png 2x", "sizes": "(max-width: 600px) 100vw, 50vw", "alt": "Hero image"}
        },
        {
          "id": "e9",
          "role": "section",
          "text": "Search widget",
          "shadow": {
            "mode": "open",
            "elements": [
              {
                "id": "e10",
                "role": "button",
                "html_id": "open-filters",
                "label": "Open filters",
                "actions": ["click"],
                "hints": ["primary"],
                "attrs": {
                  "name": "filters",
                  "description": "Shows advanced search filters",
                  "aria": {"expanded": false}
                }
              }
            ]
          }
        }
      ]
    },
    {
      "id": "r_footer",
      "role": "footer",
      "elements": [
        {
          "id": "e8",
          "role": "paragraph",
          "text": "Copyright 2025"
        }
      ]
    }
  ],
  "meta": {
    "html_bytes": 4096,
    "som_bytes": 1200,
    "element_count": 10,
    "interactive_count": 5
  },
  "structured_data": {
    "open_graph": {"og:title": "Example Page"},
    "meta": {"description": "A test page"}
  }
}`

func mustParse(t *testing.T) *Som {
	t.Helper()
	som, err := Parse([]byte(testSOM))
	if err != nil {
		t.Fatalf("Parse failed: %v", err)
	}
	return som
}

func TestParse(t *testing.T) {
	som := mustParse(t)

	if som.SOMVersion != "1.0" {
		t.Errorf("SOMVersion = %q, want %q", som.SOMVersion, "1.0")
	}
	if som.URL != "https://example.com" {
		t.Errorf("URL = %q, want %q", som.URL, "https://example.com")
	}
	if som.Title != "Example Page" {
		t.Errorf("Title = %q, want %q", som.Title, "Example Page")
	}
	if som.Lang != "en" {
		t.Errorf("Lang = %q, want %q", som.Lang, "en")
	}
	if len(som.Regions) != 3 {
		t.Fatalf("len(Regions) = %d, want 3", len(som.Regions))
	}
	if som.Meta.HTMLBytes != 4096 {
		t.Errorf("Meta.HTMLBytes = %d, want 4096", som.Meta.HTMLBytes)
	}
	if som.Meta.SOMBytes != 1200 {
		t.Errorf("Meta.SOMBytes = %d, want 1200", som.Meta.SOMBytes)
	}
	if som.Meta.ElementCount != 10 {
		t.Errorf("Meta.ElementCount = %d, want 10", som.Meta.ElementCount)
	}
	if som.Meta.InteractiveCount != 5 {
		t.Errorf("Meta.InteractiveCount = %d, want 5", som.Meta.InteractiveCount)
	}
}

func TestParseGroupAttrs(t *testing.T) {
	payload := `{
	  "som_version": "1.0",
	  "url": "https://example.com",
	  "title": "Groups",
	  "lang": "en",
	  "regions": [{
	    "id": "r_form",
	    "role": "form",
	    "elements": [{
	      "id": "e_group",
	      "role": "group",
	      "label": "Contact preference",
	      "attrs": {"legend": "Contact preference", "disabled": true}
	    }]
	  }],
	  "meta": {"html_bytes": 100, "som_bytes": 80, "element_count": 1, "interactive_count": 0}
	}`

	som, err := Parse([]byte(payload))
	if err != nil {
		t.Fatalf("ParseSom group payload: %v", err)
	}
	group := som.Regions[0].Elements[0]
	if group.Role != "group" {
		t.Fatalf("Role = %q, want group", group.Role)
	}
	if group.Attrs == nil || group.Attrs.Legend == nil || *group.Attrs.Legend != "Contact preference" {
		t.Fatalf("Legend = %v, want Contact preference", group.Attrs)
	}
	if group.Attrs.Disabled == nil || !*group.Attrs.Disabled {
		t.Fatalf("Disabled = %v, want true", group.Attrs.Disabled)
	}
}

func TestParseStructuredData(t *testing.T) {
	som := mustParse(t)

	if som.StructuredData == nil {
		t.Fatal("StructuredData is nil")
	}
	if som.StructuredData.OpenGraph["og:title"] != "Example Page" {
		t.Errorf("OpenGraph og:title = %q, want %q", som.StructuredData.OpenGraph["og:title"], "Example Page")
	}
	if som.StructuredData.Meta["description"] != "A test page" {
		t.Errorf("Meta description = %q, want %q", som.StructuredData.Meta["description"], "A test page")
	}
}

func TestParseRegionFields(t *testing.T) {
	som := mustParse(t)

	nav := som.Regions[0]
	if nav.ID != "r_navigation" {
		t.Errorf("Region ID = %q, want %q", nav.ID, "r_navigation")
	}
	if nav.Role != "navigation" {
		t.Errorf("Region Role = %q, want %q", nav.Role, "navigation")
	}
	if nav.Label == nil || *nav.Label != "Main nav" {
		t.Errorf("Region Label = %v, want %q", nav.Label, "Main nav")
	}
	if len(nav.Elements) != 2 {
		t.Fatalf("len(Elements) = %d, want 2", len(nav.Elements))
	}
}

func TestParseElementAttrs(t *testing.T) {
	som := mustParse(t)

	// Check heading level
	heading := som.Regions[1].Elements[0]
	if heading.Attrs == nil || heading.Attrs.Level == nil || *heading.Attrs.Level != 1 {
		t.Errorf("heading level = %v, want 1", heading.Attrs)
	}

	// Check link href
	link := som.Regions[0].Elements[0]
	if link.Attrs == nil || link.Attrs.Href == nil || *link.Attrs.Href != "/" {
		t.Errorf("link href = %v, want /", link.Attrs)
	}

	image := som.Regions[1].Elements[4]
	if image.Attrs == nil || image.Attrs.Srcset == nil || *image.Attrs.Srcset != "/hero.png 1x, /hero@2x.png 2x" {
		t.Errorf("image srcset = %v, want %q", image.Attrs, "/hero.png 1x, /hero@2x.png 2x")
	}
	if image.Attrs == nil || image.Attrs.Sizes == nil || *image.Attrs.Sizes != "(max-width: 600px) 100vw, 50vw" {
		t.Errorf("image sizes = %v, want %q", image.Attrs, "(max-width: 600px) 100vw, 50vw")
	}

	// Check input attrs
	input := som.Regions[1].Elements[2]
	if input.Attrs == nil {
		t.Fatal("input attrs nil")
	}
	if input.Attrs.InputType == nil || *input.Attrs.InputType != "text" {
		t.Errorf("input_type = %v, want text", input.Attrs.InputType)
	}
	if input.Attrs.Placeholder == nil || *input.Attrs.Placeholder != "Search..." {
		t.Errorf("placeholder = %v, want Search...", input.Attrs.Placeholder)
	}
	if input.Attrs.AriaDisabled == nil || !*input.Attrs.AriaDisabled {
		t.Errorf("aria_disabled = %v, want true", input.Attrs.AriaDisabled)
	}

	// Check recently added actionability attrs.
	shadowButton := FindByID(som, "e10")
	if shadowButton == nil {
		t.Fatal("shadow button not found")
	}
	if shadowButton.Attrs == nil {
		t.Fatal("shadow button attrs nil")
	}
	if shadowButton.Attrs.Name == nil || *shadowButton.Attrs.Name != "filters" {
		t.Errorf("name = %v, want filters", shadowButton.Attrs.Name)
	}
	if shadowButton.Attrs.Description == nil || *shadowButton.Attrs.Description != "Shows advanced search filters" {
		t.Errorf("description = %v, want Shows advanced search filters", shadowButton.Attrs.Description)
	}
	if shadowButton.Attrs.Aria == nil || shadowButton.Attrs.Aria.Expanded == nil || *shadowButton.Attrs.Aria.Expanded {
		t.Errorf("aria.expanded = %v, want false", shadowButton.Attrs.Aria)
	}
	if shadowButton.HTMLID == nil || *shadowButton.HTMLID != "open-filters" {
		t.Errorf("HTMLID = %v, want open-filters", shadowButton.HTMLID)
	}
}

func TestParseInvalidJSON(t *testing.T) {
	_, err := Parse([]byte(`{invalid`))
	if err == nil {
		t.Error("expected error for invalid JSON")
	}
}

func TestParseNumericRangeConstraints(t *testing.T) {
	var som Som
	raw := []byte(`{"som_version":"1.0","regions":[{"id":"main","role":"main","elements":[{"id":"range","role":"text_input","attrs":{"input_type":"range","min":0.5,"max":100.5,"step":2.5}}]}]}`)
	if err := json.Unmarshal(raw, &som); err != nil {
		t.Fatalf("unmarshal numeric range constraints: %v", err)
	}

	attrs := som.Regions[0].Elements[0].Attrs
	if attrs == nil {
		t.Fatal("range attrs = nil")
	}
	if attrs.Min != 0.5 || attrs.Max != 100.5 || attrs.Step != 2.5 {
		t.Fatalf("range attrs = %#v, want numeric min/max/step", attrs)
	}
}

func TestFindByRole(t *testing.T) {
	som := mustParse(t)

	navs := FindByRole(som, "navigation")
	if len(navs) != 1 {
		t.Fatalf("FindByRole(navigation) = %d, want 1", len(navs))
	}
	if navs[0].ID != "r_navigation" {
		t.Errorf("ID = %q, want r_navigation", navs[0].ID)
	}

	empty := FindByRole(som, "dialog")
	if len(empty) != 0 {
		t.Errorf("FindByRole(dialog) = %d, want 0", len(empty))
	}
}

func TestFindByRoleMatchesStoredRolesCaseInsensitively(t *testing.T) {
	som := &Som{Regions: []Region{{ID: "R_MAIN", Role: "  MAIN  ", Elements: []Element{
		{ID: "E_BUTTON", Role: "  BUTTON  "},
	}}}}

	if got := FindByRole(som, "main"); len(got) != 1 || got[0].ID != "R_MAIN" {
		t.Fatalf("FindByRole(main) = %#v, want R_MAIN", got)
	}
	if got := FindByTag(som, "button"); len(got) != 1 || got[0].ID != "E_BUTTON" {
		t.Fatalf("FindByTag(button) = %#v, want E_BUTTON", got)
	}
}

func TestCurrentSelectorsMatchElementsAndActionTargets(t *testing.T) {
	page := "page"
	falseValue := "false"
	spacedStep := " step "
	som := &Som{Regions: []Region{{
		ID:   "r_current",
		Role: "main",
		Elements: []Element{
			{ID: "page", Role: "link", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{Current: page}}},
			{ID: "step", Role: "link", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{Current: spacedStep}}},
			{ID: "false", Role: "link", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{Current: falseValue}}},
			{ID: "empty", Role: "link", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{Current: "  "}}},
			{ID: "missing", Role: "link"},
			{ID: "boolean", Role: "link", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{Current: true}}},
		},
	}}}

	for _, alias := range []string{"current", "current-item", "current-items", "aria-current"} {
		if got := FindByTag(som, alias); len(got) != 3 || got[0].ID != "page" || got[1].ID != "step" || got[2].ID != "boolean" {
			t.Errorf("FindByTag(%q) = %#v, want page, step, boolean", alias, got)
		}
		if got := FindActionTargetsByRole(som, alias); len(got) != 3 || got[0].ID != "page" || got[1].ID != "step" || got[2].ID != "boolean" {
			t.Errorf("FindActionTargetsByRole(%q) = %#v, want page, step, boolean", alias, got)
		}
	}
	for _, alias := range []string{
		"current:page",
		"current=page",
		"current : page",
		"current = page",
		"aria-current:page",
		"aria-current=page",
		"aria-current : page",
		"aria-current = page",
	} {
		if got := FindByTag(som, alias); len(got) != 1 || got[0].ID != "page" {
			t.Errorf("FindByTag(%q) = %#v, want page", alias, got)
		}
		if got := FindActionTargetsByRole(som, alias); len(got) != 1 || got[0].ID != "page" {
			t.Errorf("FindActionTargetsByRole(%q) = %#v, want page", alias, got)
		}
	}
	for _, alias := range []string{"selector=current:page", "selector=current=page", "selector:current:page", "selector:current=page"} {
		if got := FindByTag(som, alias); len(got) != 1 || got[0].ID != "page" {
			t.Errorf("FindByTag(%q) = %#v, want page", alias, got)
		}
		if got := FindActionTargetsByRole(som, alias); len(got) != 1 || got[0].ID != "page" {
			t.Errorf("FindActionTargetsByRole(%q) = %#v, want page", alias, got)
		}
	}
	if got := FindByTag(som, "current:missing"); len(got) != 0 {
		t.Errorf("FindByTag(current:missing) = %#v, want empty", got)
	}
	if got := FindByTag(som, "current:false"); len(got) != 2 || got[0].ID != "false" || got[1].ID != "empty" {
		t.Errorf("FindByTag(current:false) = %#v, want false, empty", got)
	}
	if got := FindActionTargetsByRole(som, "current:false"); len(got) != 2 || got[0].ID != "false" || got[1].ID != "empty" {
		t.Errorf("FindActionTargetsByRole(current:false) = %#v, want false, empty", got)
	}
}

func TestFindActionTargetsByRoleNormalizesStoredRoles(t *testing.T) {
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "spaced", Role: "  BUTTON  ", Actions: []string{"click"}},
	}}}}

	got := FindActionTargetsByRole(som, "button")
	if len(got) != 1 || got[0].ID != "spaced" || got[0].Role != "BUTTON" {
		t.Fatalf("FindActionTargetsByRole(button) = %#v, want trimmed case-preserving role", got)
	}
}

func TestFindByCurrentConvenienceHelper(t *testing.T) {
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "page", Role: "link", Attrs: &ElementAttrs{Aria: &AriaState{Current: "page"}}},
		{ID: "step", Role: "link", Attrs: &ElementAttrs{Aria: &AriaState{Current: "step"}}},
		{ID: "false", Role: "link", Attrs: &ElementAttrs{Aria: &AriaState{Current: "false"}}},
	}}}}

	if got := FindByCurrent(som, ""); len(got) != 2 {
		t.Fatalf("FindByCurrent(\"\") = %#v, want all meaningful current values", got)
	}
	if got := FindByCurrent(som, " page "); len(got) != 1 || got[0].ID != "page" {
		t.Fatalf("FindByCurrent(\" page \") = %#v, want page", got)
	}
	if got := FindByCurrent(som, "false"); len(got) != 1 || got[0].ID != "false" {
		t.Fatalf("FindByCurrent(\"false\") = %#v, want false", got)
	}
}

func TestFindByAccessKeyMatchesNestedAndShadowElements(t *testing.T) {
	mainKey := " S save "
	shadowKey := "x"
	nestedKey := "s"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "main", Attrs: &ElementAttrs{AccessKey: &mainKey}, Children: []Element{
			{ID: "nested", Attrs: &ElementAttrs{AccessKey: &nestedKey}},
		}},
		{ID: "shadow-host", Shadow: &SomShadowRoot{Elements: []Element{
			{ID: "shadow", Attrs: &ElementAttrs{AccessKey: &shadowKey}},
		}}},
	}}}}

	if got := FindByAccessKey(som, " s "); len(got) != 2 || got[0].ID != "main" || got[1].ID != "nested" {
		t.Fatalf("FindByAccessKey(s) = %#v, want main and nested", got)
	}
	if got := FindByAccessKey(som, "X"); len(got) != 1 || got[0].ID != "shadow" {
		t.Fatalf("FindByAccessKey(x) = %#v, want shadow", got)
	}
	if got := FindByAccessKey(som, "av"); len(got) != 0 {
		t.Fatalf("FindByAccessKey(av) = %#v, want no substring match", got)
	}
	if got := FindByAccessKey(som, " "); got != nil {
		t.Fatalf("FindByAccessKey(whitespace) = %#v, want nil", got)
	}
}

func TestFindActionTargetsByAccessKeyHonorsTokensAndEnabledOnly(t *testing.T) {
	shortcut := " S save "
	disabledShortcut := "s"
	disabled := true
	actions := []string{"click"}
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "enabled", Role: "button", Actions: actions, Attrs: &ElementAttrs{AccessKey: &shortcut}},
		{ID: "disabled", Role: "button", Actions: actions, Attrs: &ElementAttrs{AccessKey: &disabledShortcut, Disabled: &disabled}},
	}}}}

	if got := FindActionTargetsByAccessKey(som, " s "); len(got) != 2 || got[0].ID != "enabled" || got[1].ID != "disabled" {
		t.Fatalf("FindActionTargetsByAccessKey(s) = %#v, want enabled and disabled", got)
	}
	if got := FindActionTargetsByAccessKey(som, "s", true); len(got) != 1 || got[0].ID != "enabled" {
		t.Fatalf("FindActionTargetsByAccessKey(s, true) = %#v, want enabled", got)
	}
	if got := FindActionTargetsByAccessKey(som, "save"); len(got) != 1 || got[0].ID != "enabled" {
		t.Fatalf("FindActionTargetsByAccessKey(save) = %#v, want enabled", got)
	}
}

func TestFindActionTargetByAccessKeyReturnsFirstMatch(t *testing.T) {
	shortcut := "s"
	disabled := true
	actions := []string{"click"}
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "enabled", Role: "button", Actions: actions, Attrs: &ElementAttrs{AccessKey: &shortcut}},
		{ID: "disabled", Role: "button", Actions: actions, Attrs: &ElementAttrs{AccessKey: &shortcut, Disabled: &disabled}},
	}}}}

	if got := FindActionTargetByAccessKey(som, " S "); got == nil || got.ID != "enabled" {
		t.Fatalf("FindActionTargetByAccessKey(s) = %#v, want enabled", got)
	}
	disabledOnly := &Som{Regions: []Region{{Elements: []Element{
		{ID: "disabled", Role: "button", Actions: actions, Attrs: &ElementAttrs{AccessKey: &shortcut, Disabled: &disabled}},
	}}}}
	if got := FindActionTargetByAccessKey(disabledOnly, "s", true); got != nil {
		t.Fatalf("FindActionTargetByAccessKey(disabled-only, true) = %#v, want nil", got)
	}
	if got := FindActionTargetByAccessKey(som, "missing"); got != nil {
		t.Fatalf("FindActionTargetByAccessKey(missing) = %#v, want nil", got)
	}
}

func TestFindByRegionLabel(t *testing.T) {
	mainLabel := "Primary content"
	navLabel := "Site navigation"
	som := &Som{Regions: []Region{
		{ID: "r_main", Role: "main", Label: &mainLabel},
		{ID: "r_nav", Role: "navigation", Label: &navLabel},
		{ID: "r_footer", Role: "footer"},
	}}

	if got := FindByRegionLabel(som, "primary"); len(got) != 1 || got[0].ID != "r_main" {
		t.Fatalf("FindByRegionLabel(substring) = %#v, want r_main", got)
	}
	if got := FindByRegionLabel(som, "SITE NAVIGATION", true); len(got) != 1 || got[0].ID != "r_nav" {
		t.Fatalf("FindByRegionLabel(exact) = %#v, want r_nav", got)
	}
	if got := FindByRegionLabel(som, "navigation", true); len(got) != 0 {
		t.Fatalf("FindByRegionLabel(exact partial) = %#v, want no match", got)
	}
}

func TestFindByRegionAction(t *testing.T) {
	mainAction := "https://example.com/search"
	profileAction := "/profile"
	som := &Som{Regions: []Region{
		{ID: "r_search", Role: "form", Action: &mainAction},
		{ID: "r_profile", Role: "form", Action: &profileAction},
		{ID: "r_footer", Role: "footer"},
	}}

	if got := FindByRegionAction(som, "SEARCH"); len(got) != 1 || got[0].ID != "r_search" {
		t.Fatalf("FindByRegionAction(substring) = %#v, want r_search", got)
	}
	if got := FindByRegionAction(som, " /profile ", true); len(got) != 1 || got[0].ID != "r_profile" {
		t.Fatalf("FindByRegionAction(exact) = %#v, want r_profile", got)
	}
	if got := FindByRegionAction(som, "profile", true); len(got) != 0 {
		t.Fatalf("FindByRegionAction(exact partial) = %#v, want no match", got)
	}
}

func TestFindActionTargetsByCurrentConvenienceHelper(t *testing.T) {
	disabled := true
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "page", Role: "link", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{Current: "page"}}},
		{ID: "step", Role: "link", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{Current: "step"}}},
		{ID: "disabled", Role: "link", Actions: []string{"click"}, Attrs: &ElementAttrs{Disabled: &disabled, Aria: &AriaState{Current: "page"}}},
	}}}}

	if got := FindActionTargetsByCurrent(som, ""); len(got) != 3 {
		t.Fatalf("FindActionTargetsByCurrent(\"\") = %#v, want all current targets", got)
	}
	if got := FindActionTargetsByCurrent(som, " page ", true); len(got) != 1 || got[0].ID != "page" {
		t.Fatalf("FindActionTargetsByCurrent(\" page \", true) = %#v, want page", got)
	}
}

func TestQueryHelpersHandleNilSOM(t *testing.T) {
	if got := FindByRole(nil, "main"); got != nil {
		t.Fatalf("FindByRole(nil) = %#v, want nil", got)
	}
	if got := FindByRegionID(nil, "main"); got != nil {
		t.Fatalf("FindByRegionID(nil) = %#v, want nil", got)
	}
	if got := FindByID(nil, "e1"); got != nil {
		t.Fatalf("FindByID(nil) = %#v, want nil", got)
	}
	if got := FindByHTMLID(nil, "e1"); got != nil {
		t.Fatalf("FindByHTMLID(nil) = %#v, want nil", got)
	}
	if got := FindByTag(nil, "button"); got != nil {
		t.Fatalf("FindByTag(nil) = %#v, want nil", got)
	}
	if got := FindInteractive(nil); got != nil {
		t.Fatalf("FindInteractive(nil) = %#v, want nil", got)
	}
	if got := FindByText(nil, "text"); got != nil {
		t.Fatalf("FindByText(nil) = %#v, want nil", got)
	}
	if got := FindByLabel(nil, "label"); got != nil {
		t.Fatalf("FindByLabel(nil) = %#v, want nil", got)
	}
	if got := FindByAction(nil, "click"); got != nil {
		t.Fatalf("FindByAction(nil) = %#v, want nil", got)
	}
	if got := FindByHint(nil, "primary"); got != nil {
		t.Fatalf("FindByHint(nil) = %#v, want nil", got)
	}
	if got := FlatElements(nil); got != nil {
		t.Fatalf("FlatElements(nil) = %#v, want nil", got)
	}
	if got := GetActionPlan(nil); got == nil || len(got) != 0 {
		t.Fatalf("GetActionPlan(nil) = %#v, want empty non-nil slice", got)
	}
	if got := GetActionPlanIndex(nil); len(got.ByID) != 0 || len(got.ByRole) != 0 || len(got.ByAction) != 0 {
		t.Fatalf("GetActionPlanIndex(nil) = %#v, want empty index", got)
	}
}

func TestFindByID(t *testing.T) {
	som := mustParse(t)

	el := FindByID(som, "e5")
	if el == nil {
		t.Fatal("FindByID(e5) returned nil")
	}
	if el.Role != "text_input" {
		t.Errorf("Role = %q, want text_input", el.Role)
	}

	if FindByID(som, "e999") != nil {
		t.Error("FindByID(e999) should return nil")
	}

	shadowEl := FindByID(som, "e10")
	if shadowEl == nil {
		t.Fatal("FindByID(e10) should traverse shadow roots")
	}
	if shadowEl.Label == nil || *shadowEl.Label != "Open filters" {
		t.Errorf("Label = %v, want Open filters", shadowEl.Label)
	}
}

func TestFindByRegionID(t *testing.T) {
	som := mustParse(t)

	region := FindByRegionID(som, "r_main")
	if region == nil {
		t.Fatal("FindByRegionID(r_main) returned nil")
	}
	if region.Role != "main" {
		t.Errorf("Role = %q, want main", region.Role)
	}
	if FindByRegionID(som, "missing-region") != nil {
		t.Error("FindByRegionID(missing-region) should return nil")
	}
}

func TestFindByHTMLIDReturnsMutableElement(t *testing.T) {
	som := mustParse(t)

	button := FindByHTMLID(som, "open-filters")
	if button == nil {
		t.Fatal("FindByHTMLID(open-filters) returned nil")
	}

	button.Role = "toggle_button"
	if got := FindByID(som, "e10").Role; got != "toggle_button" {
		t.Fatalf("FindByHTMLID returned a copy: FindByID(e10).Role = %q, want toggle_button", got)
	}
}

func TestFindByHTMLID(t *testing.T) {
	som := mustParse(t)

	el := FindByHTMLID(som, "open-filters")
	if el == nil {
		t.Fatal("FindByHTMLID(open-filters) returned nil")
	}
	if el.ID != "e10" {
		t.Errorf("ID = %q, want e10", el.ID)
	}
	if FindByHTMLID(som, "missing-html-id") != nil {
		t.Error("FindByHTMLID(missing-html-id) should return nil")
	}
}

func TestFindByTag(t *testing.T) {
	som := mustParse(t)

	links := FindByTag(som, "link")
	if len(links) != 2 {
		t.Fatalf("FindByTag(link) = %d, want 2", len(links))
	}

	headings := FindByTag(som, "heading")
	if len(headings) != 1 {
		t.Fatalf("FindByTag(heading) = %d, want 1", len(headings))
	}
}

func TestFindByRoleAcceptsCommonRegionAliases(t *testing.T) {
	som := &Som{Regions: []Region{
		{ID: "r_main", Role: "main"},
		{ID: "r_navigation", Role: "navigation"},
		{ID: "r_aside", Role: "aside"},
		{ID: "r_header", Role: "header"},
		{ID: "r_footer", Role: "footer"},
		{ID: "r_content", Role: "content"},
		{ID: "r_dialog", Role: "dialog"},
	}}

	for _, test := range []struct {
		alias string
		role  string
		id    string
	}{
		{alias: " NAV ", role: "navigation", id: "r_navigation"},
		{alias: "role:main", role: "main", id: "r_main"},
		{alias: "role = 'navigation'", role: "navigation", id: "r_navigation"},
		{alias: "role = `navigation`", role: "navigation", id: "r_navigation"},
		{alias: "\"main-content\"", role: "main", id: "r_main"},
		{alias: "aside", role: "aside", id: "r_aside"},
		{alias: "asides", role: "aside", id: "r_aside"},
		{alias: "sidebar", role: "aside", id: "r_aside"},
		{alias: "sidebars", role: "aside", id: "r_aside"},
		{alias: "complementary", role: "aside", id: "r_aside"},
		{alias: "complementaries", role: "aside", id: "r_aside"},
		{alias: "complementary_region", role: "aside", id: "r_aside"},
		{alias: "complementary-regions", role: "aside", id: "r_aside"},
		{alias: "banner", role: "header", id: "r_header"},
		{alias: "contentinfo", role: "footer", id: "r_footer"},
		{alias: "contentinfos", role: "footer", id: "r_footer"},
		{alias: "content-info", role: "footer", id: "r_footer"},
		{alias: "content-infos", role: "footer", id: "r_footer"},
		{alias: "content_info", role: "footer", id: "r_footer"},
		{alias: "content_infos", role: "footer", id: "r_footer"},
		{alias: "article", role: "content", id: "r_content"},
		{alias: "article_region", role: "content", id: "r_content"},
		{alias: "article-regions", role: "content", id: "r_content"},
		{alias: "article regions", role: "content", id: "r_content"},
		{alias: "main-content", role: "main", id: "r_main"},
		{alias: "main contents", role: "main", id: "r_main"},
		{alias: "primary-content", role: "main", id: "r_main"},
		{alias: "primarycontent", role: "main", id: "r_main"},
		{alias: "primarycontents", role: "main", id: "r_main"},
		{alias: "primary regions", role: "main", id: "r_main"},
		{alias: "alertdialog", role: "dialog", id: "r_dialog"},
		{alias: "alert-dialogs", role: "dialog", id: "r_dialog"},
	} {
		got := FindByRole(som, test.alias)
		if len(got) != 1 {
			t.Fatalf("FindByRole(%q) = %d, want 1 (%s)", test.alias, len(got), test.role)
		}
		if got[0].ID != test.id || got[0].Role != test.role {
			t.Errorf("FindByRole(%q) = %#v, want %s/%s", test.alias, got[0], test.id, test.role)
		}
	}
}

func TestFindByTagAcceptsCommonRoleAliases(t *testing.T) {
	som := mustParse(t)

	for _, test := range []struct {
		alias string
		role  string
		want  int
	}{
		{alias: "A", role: "link", want: 2},
		{alias: "anchor", role: "link", want: 2},
		{alias: "anchors", role: "link", want: 2},
		{alias: "hyperlink", role: "link", want: 2},
		{alias: "hyperlinks", role: "link", want: 2},
		{alias: "text-input", role: "text_input", want: 1},
		{alias: "text field", role: "text_input", want: 1},
		{alias: "text fields", role: "text_input", want: 1},
		{alias: "  BUTTONS  ", role: "button", want: 2},
		{alias: "menu item", role: "button", want: 2},
		{alias: "role: text-input", role: "text_input", want: 1},
		{alias: "img", role: "image", want: 1},
		{alias: "headings", role: "heading", want: 1},
		{alias: "blockquote", role: "paragraph", want: 2},
		{alias: "blockquotes", role: "paragraph", want: 2},
		{alias: "quote", role: "paragraph", want: 2},
		{alias: "quotes", role: "paragraph", want: 2},
		{alias: "abbr", role: "paragraph", want: 2},
		{alias: "figcaption", role: "paragraph", want: 2},
		{alias: "emphasis", role: "paragraph", want: 2},
		{alias: "strongs", role: "paragraph", want: 2},
		{alias: "alert", role: "paragraph", want: 2},
		{alias: "alerts", role: "paragraph", want: 2},
		{alias: "status", role: "paragraph", want: 2},
		{alias: "statuses", role: "paragraph", want: 2},
		{alias: "tooltip", role: "paragraph", want: 2},
		{alias: "tooltips", role: "paragraph", want: 2},
		{alias: "query input", role: "text_input", want: 1},
		{alias: "queries", role: "text_input", want: 1},
		{alias: "query-field", role: "text_input", want: 1},
		{alias: "querybox", role: "text_input", want: 1},
		{alias: "queryboxes", role: "text_input", want: 1},
		{alias: "text", role: "text_input", want: 1},
		{alias: "email", role: "text_input", want: 1},
		{alias: "number", role: "text_input", want: 1},
		{alias: "password", role: "text_input", want: 1},
		{alias: "date-time", role: "text_input", want: 1},
		{alias: "datetime-local", role: "text_input", want: 1},
		{alias: "date time local", role: "text_input", want: 1},
		{alias: "month", role: "text_input", want: 1},
		{alias: "color", role: "text_input", want: 1},
		{alias: "file", role: "text_input", want: 1},
		{alias: "slider", role: "text_input", want: 1},
		{alias: "spin buttons", role: "text_input", want: 1},
		{alias: "range", role: "text_input", want: 1},
		{alias: "sections", role: "section", want: 1},
		{alias: "articles", role: "section", want: 1},
		{alias: "content", role: "section", want: 1},
		{alias: "contents", role: "section", want: 1},
		{alias: "region", role: "section", want: 1},
		{alias: "regions", role: "section", want: 1},
		{alias: "content-region", role: "section", want: 1},
		{alias: "content regions", role: "section", want: 1},
	} {
		got := FindByTag(som, test.alias)
		if len(got) != test.want {
			t.Fatalf("FindByTag(%q) = %d, want %d (%s)", test.alias, len(got), test.want, test.role)
		}
		for _, element := range got {
			if element.Role != test.role {
				t.Errorf("FindByTag(%q) returned role %q, want %q", test.alias, element.Role, test.role)
			}
		}
	}

	aliasSOM := &Som{Regions: []Region{{Elements: []Element{
		{ID: "table", Role: "table"},
		{ID: "group", Role: "group"},
		{ID: "details", Role: "details"},
		{ID: "iframe", Role: "iframe"},
		{ID: "list", Role: "list"},
		{ID: "button", Role: "button"},
	}}}}
	for _, test := range []struct {
		alias string
		id    string
	}{
		{alias: "output", id: "group"},
		{alias: "outputs", id: "group"},
		{alias: "data tables", id: "table"},
		{alias: "data-grid", id: "table"},
		{alias: "grid", id: "table"},
		{alias: "table grids", id: "table"},
		{alias: "treegrid", id: "table"},
		{alias: "figure", id: "group"},
		{alias: "figures", id: "group"},
		{alias: "groups", id: "group"},
		{alias: "iframes", id: "iframe"},
		{alias: "lists", id: "list"},
		{alias: "radiogroup", id: "group"},
		{alias: "radiogroups", id: "group"},
		{alias: "detail", id: "details"},
		{alias: "summaries", id: "details"},
		{alias: "tables", id: "table"},
		{alias: "tree items", id: "button"},
	} {
		got := FindByTag(aliasSOM, test.alias)
		if len(got) != 1 || got[0].ID != test.id {
			t.Errorf("FindByTag(%q) = %#v, want %s", test.alias, got, test.id)
		}
	}

	definitionListSOM := &Som{Regions: []Region{{Elements: []Element{{ID: "definition-list", Role: "list"}}}}}
	for _, alias := range []string{"dl", "definition lists"} {
		if got := FindByTag(definitionListSOM, alias); len(got) != 1 || got[0].ID != "definition-list" {
			t.Errorf("FindByTag(%q) = %#v, want definition-list", alias, got)
		}
	}

	textAreaSOM := &Som{Regions: []Region{{Elements: []Element{{ID: "text-area", Role: "textarea"}}}}}
	for _, alias := range []string{"text area", "text areas"} {
		if got := FindByTag(textAreaSOM, alias); len(got) != 1 || got[0].ID != "text-area" {
			t.Errorf("FindByTag(%q) = %#v, want text-area", alias, got)
		}
	}

	textBoxSOM := &Som{Regions: []Region{{Elements: []Element{{ID: "text-box", Role: "text_input"}}}}}
	for _, alias := range []string{"text box", "text boxes"} {
		if got := FindByTag(textBoxSOM, alias); len(got) != 1 || got[0].ID != "text-box" {
			t.Errorf("FindByTag(%q) = %#v, want text-box", alias, got)
		}
	}

	separatorSOM := &Som{Regions: []Region{{Elements: []Element{{ID: "separator", Role: "separator"}}}}}
	for _, alias := range []string{"separator", "separators"} {
		if got := FindByTag(separatorSOM, alias); len(got) != 1 || got[0].ID != "separator" {
			t.Errorf("FindByTag(%q) = %#v, want separator", alias, got)
		}
	}

	progressSOM := &Som{Regions: []Region{{Elements: []Element{{ID: "progress", Role: "group"}}}}}
	for _, alias := range []string{"progress", "progressbar", "progressbars", "progress_bar", "progress-bar", "progress bar"} {
		got := FindByTag(progressSOM, alias)
		if len(got) != 1 || got[0].ID != "progress" {
			t.Errorf("FindByTag(%q) = %#v, want progress", alias, got)
		}
	}

	meterSOM := &Som{Regions: []Region{{Elements: []Element{{ID: "meter", Role: "group"}}}}}
	for _, alias := range []string{"meter", "meters"} {
		got := FindByTag(meterSOM, alias)
		if len(got) != 1 || got[0].ID != "meter" {
			t.Errorf("FindByTag(%q) = %#v, want meter", alias, got)
		}
	}

	selectSOM := &Som{Regions: []Region{{Elements: []Element{{ID: "e_select", Role: "select"}}}}}
	for _, alias := range []string{"combo boxes", "list box", "listbox", "listboxes"} {
		got := FindByTag(selectSOM, alias)
		if len(got) != 1 || got[0].ID != "e_select" {
			t.Errorf("FindByTag(%q) = %#v, want e_select", alias, got)
		}
	}

	roleAliasSOM := &Som{Regions: []Region{{Elements: []Element{
		{ID: "e_button", Role: "button"},
		{ID: "e_checkbox", Role: "checkbox"},
		{ID: "e_group", Role: "group"},
		{ID: "e_radio", Role: "radio"},
	}}}}
	for _, test := range []struct {
		alias string
		id    string
	}{
		{alias: "check box", id: "e_checkbox"},
		{alias: "check boxes", id: "e_checkbox"},
		{alias: "fieldsets", id: "e_group"},
		{alias: "switches", id: "e_checkbox"},
		{alias: "menu items", id: "e_button"},
		{alias: "menuitems", id: "e_button"},
		{alias: "menu item checkboxes", id: "e_checkbox"},
		{alias: "menuitemcheckboxes", id: "e_checkbox"},
		{alias: "menuitem_checkboxes", id: "e_checkbox"},
		{alias: "menu item radios", id: "e_radio"},
		{alias: "menuitemradios", id: "e_radio"},
		{alias: "menuitem_radios", id: "e_radio"},
		{alias: "radio button", id: "e_radio"},
		{alias: "radio buttons", id: "e_radio"},
		{alias: "radiobutton", id: "e_radio"},
		{alias: "radiobuttons", id: "e_radio"},
	} {
		got := FindByTag(roleAliasSOM, test.alias)
		if len(got) != 1 || got[0].ID != test.id {
			t.Errorf("FindByTag(%q) = %#v, want %s", test.alias, got, test.id)
		}
	}
}

func TestFindByTagMatchesNativeOutputSourceTag(t *testing.T) {
	var som Som
	if err := json.Unmarshal([]byte(`{"regions":[{"elements":[
		{"id":"native-output","role":"paragraph","attrs":{"source_tag":"OuTpUt"}},
		{"id":"plain-paragraph","role":"paragraph"}
	]}]}`), &som); err != nil {
		t.Fatalf("unmarshal output fixture: %v", err)
	}

	for _, alias := range []string{"output", "outputs"} {
		got := FindByTag(&som, alias)
		if len(got) != 1 || got[0].ID != "native-output" {
			t.Errorf("FindByTag(%q) = %#v, want native-output only", alias, got)
		}
	}
}

func TestFindByTagMatchesSourceRolesCaseInsensitively(t *testing.T) {
	upperAudio := "AuDiO"
	upperProgress := "PrOgReSsBaR"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "audio", Role: "group", Attrs: &ElementAttrs{SourceRole: &upperAudio}},
		{ID: "progress", Role: "group", Attrs: &ElementAttrs{SourceRole: &upperProgress}},
	}}}}

	for _, test := range []struct {
		alias string
		want  string
	}{
		{alias: "audio", want: "audio"},
		{alias: "progress", want: "progress"},
	} {
		got := FindByTag(som, test.alias)
		if len(got) != 1 || got[0].ID != test.want {
			t.Errorf("FindByTag(%q) = %#v, want %s", test.alias, got, test.want)
		}
	}
}

func TestFindByTagMatchesCanonicalSourceRolesWithMetadata(t *testing.T) {
	sourceTag := "progress"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "progress", Role: "PrOgReSsBaR", Attrs: &ElementAttrs{SourceTag: &sourceTag}},
	}}}}

	got := FindByTag(som, "progress")
	if len(got) != 1 || got[0].ID != "progress" {
		t.Fatalf("FindByTag(progress) = %#v, want canonical progressbar with metadata", got)
	}
}

func TestFindByTagAcceptsMediaAliases(t *testing.T) {
	audio, video, canvas := "audio", "video", "canvas"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "image", Role: "image"},
		{ID: "audio", Role: "group", Attrs: &ElementAttrs{SourceRole: &audio}},
		{ID: "video", Role: "group", Attrs: &ElementAttrs{SourceRole: &video}},
		{ID: "canvas", Role: "group", Attrs: &ElementAttrs{SourceRole: &canvas}},
	}}}}

	for _, test := range []struct {
		alias string
		want  []string
	}{
		{alias: "audio-item", want: []string{"audio"}},
		{alias: "audioitem", want: []string{"audio"}},
		{alias: "audioitems", want: []string{"audio"}},
		{alias: "videos", want: []string{"video"}},
		{alias: "videoitem", want: []string{"video"}},
		{alias: "videoitems", want: []string{"video"}},
		{alias: "canvas_items", want: []string{"canvas"}},
		{alias: "canvasitem", want: []string{"canvas"}},
		{alias: "canvasitems", want: []string{"canvas"}},
		{alias: "media", want: []string{"image", "audio", "video", "canvas"}},
		{alias: "mediaitems", want: []string{"image", "audio", "video", "canvas"}},
	} {
		got := FindByTag(som, test.alias)
		if len(got) != len(test.want) {
			t.Fatalf("FindByTag(%q) = %d, want %d", test.alias, len(got), len(test.want))
		}
		for i, element := range got {
			if element.ID != test.want[i] {
				t.Errorf("FindByTag(%q)[%d] = %q, want %q", test.alias, i, element.ID, test.want[i])
			}
		}
	}
}

func TestFindByTagFiltersSourceSpecificGroups(t *testing.T) {
	progress, meter := "progressbar", "meter"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "progress", Role: "group", Attrs: &ElementAttrs{SourceRole: &progress}},
		{ID: "meter", Role: "group", Attrs: &ElementAttrs{SourceRole: &meter}},
		{ID: "plain-group", Role: "group"},
	}}}}

	for _, test := range []struct {
		alias string
		want  string
	}{
		{alias: "progress", want: "progress"},
		{alias: "progress-bar", want: "progress"},
		{alias: "meters", want: "meter"},
	} {
		got := FindByTag(som, test.alias)
		if len(got) != 1 || got[0].ID != test.want {
			t.Errorf("FindByTag(%q) = %#v, want %s", test.alias, got, test.want)
		}
	}
}

func TestFindByTagMatchesCanonicalSourceRolesWithoutMetadata(t *testing.T) {
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "progress", Role: "progressbar"},
		{ID: "meter", Role: "meter"},
		{ID: "plain-group", Role: "group"},
	}}}}

	if got := FindByTag(som, "progress"); len(got) != 1 || got[0].ID != "progress" {
		t.Fatalf("FindByTag(progress) = %#v, want canonical progressbar", got)
	}
	if got := FindByTag(som, "meter"); len(got) != 1 || got[0].ID != "meter" {
		t.Fatalf("FindByTag(meter) = %#v, want canonical meter", got)
	}
}

func TestFindActionTargetsByRoleAcceptsMediaAliases(t *testing.T) {
	audio, video, canvas := "audio", "video", "canvas"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "image", Role: "image", Actions: []string{"click"}},
		{ID: "audio", Role: "group", Actions: []string{"click"}, Attrs: &ElementAttrs{SourceRole: &audio}},
		{ID: "video", Role: "group", Actions: []string{"click"}, Attrs: &ElementAttrs{SourceRole: &video}},
		{ID: "canvas", Role: "group", Actions: []string{"click"}, Attrs: &ElementAttrs{SourceRole: &canvas}},
	}}}}

	for _, test := range []struct {
		alias string
		want  []string
	}{
		{alias: "audio-item", want: []string{"audio"}},
		{alias: "audioitem", want: []string{"audio"}},
		{alias: "audioitems", want: []string{"audio"}},
		{alias: "canvas_items", want: []string{"canvas"}},
		{alias: "canvasitem", want: []string{"canvas"}},
		{alias: "canvasitems", want: []string{"canvas"}},
		{alias: "media", want: []string{"image", "audio", "video", "canvas"}},
		{alias: "mediaitems", want: []string{"image", "audio", "video", "canvas"}},
	} {
		got := FindActionTargetsByRole(som, test.alias)
		if len(got) != len(test.want) {
			t.Fatalf("FindActionTargetsByRole(%q) = %d, want %d", test.alias, len(got), len(test.want))
		}
		for i, item := range got {
			if item.ID != test.want[i] {
				t.Errorf("FindActionTargetsByRole(%q)[%d] = %q, want %q", test.alias, i, item.ID, test.want[i])
			}
		}
	}
}

func TestFindActionTargetsByRoleAcceptsHeadingLevelAliases(t *testing.T) {
	levelTwo, levelThree := 2, 3
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "heading-2", Role: "heading", Actions: []string{"click"}, Attrs: &ElementAttrs{Level: &levelTwo}},
		{ID: "heading-3", Role: "heading", Actions: []string{"click"}, Attrs: &ElementAttrs{Level: &levelThree}},
	}}}}

	for _, alias := range []string{"h2", "heading2", "h-2", "heading-2", "h 2", "heading 2"} {
		got := FindActionTargetsByRole(som, alias)
		if len(got) != 1 || got[0].ID != "heading-2" {
			t.Errorf("FindActionTargetsByRole(%q) = %#v, want heading-2", alias, got)
		}
	}
	if got := FindActionTargetsByRole(som, "heading7"); len(got) != 0 {
		t.Fatalf("FindActionTargetsByRole(heading7) = %#v, want no matches", got)
	}
}

func TestFindInteractive(t *testing.T) {
	som := mustParse(t)

	interactive := FindInteractive(som)
	if len(interactive) != 5 {
		t.Fatalf("FindInteractive = %d, want 5", len(interactive))
	}

	// Verify all have actions
	for _, el := range interactive {
		if len(el.Actions) == 0 {
			t.Errorf("element %s has no actions", el.ID)
		}
	}
}

func TestFindByText(t *testing.T) {
	som := mustParse(t)

	if results := FindByText(som, ""); len(results) != 0 {
		t.Fatalf("FindByText(empty) = %d, want 0", len(results))
	}

	results := FindByText(som, "hello")
	if len(results) != 1 {
		t.Fatalf("FindByText(hello) = %d, want 1", len(results))
	}
	if results[0].ID != "e4" {
		t.Errorf("ID = %q, want e4", results[0].ID)
	}

	normalizedText := "Hello\nworld, this is a test page."
	som.Regions[1].Elements[1].Text = &normalizedText
	results = FindByText(som, "hello world")
	if len(results) != 1 || results[0].ID != "e4" {
		t.Fatalf("FindByText(normalized whitespace) = %#v, want e4", results)
	}

	invisibleSeparatorText := "Save\u2060\n changes"
	som.Regions[1].Elements[3].Text = &invisibleSeparatorText
	results = FindByText(som, "save changes")
	if len(results) != 1 || results[0].ID != "e6" {
		t.Fatalf("FindByText(invisible separators) = %#v, want e6", results)
	}

	// Case insensitive
	results = FindByText(som, "WELCOME")
	if len(results) != 1 {
		t.Fatalf("FindByText(WELCOME) = %d, want 1", len(results))
	}

	empty := FindByText(som, "nonexistent")
	if len(empty) != 0 {
		t.Errorf("FindByText(nonexistent) = %d, want 0", len(empty))
	}

	results = FindByText(som, "filters")
	if len(results) != 1 {
		t.Fatalf("FindByText(filters) = %d, want 1", len(results))
	}
	if results[0].ID != "e10" {
		t.Errorf("ID = %q, want e10", results[0].ID)
	}
}

func TestFindByTextUserFacingMetadata(t *testing.T) {
	alt := "Product wordmark"
	placeholder := "Search documentation"
	value := "Search documentation"
	valueText := "50 percent complete"
	roleDescription := "progress indicator"
	ariaLabel := "Open settings"
	ariaBrailleLabel := "Save action"
	ariaPlaceholder := "Filter results"
	ariaDescription := "Password requirements"
	ariaLabelledBy := "Search products"
	ariaDescribedBy := "Search suggestions"
	ariaErrorMessage := "Password must be at least 12 characters"
	ariaKeyShortcuts := "Control+K"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "e_alt", Attrs: &ElementAttrs{Alt: &alt}},
		{ID: "e_placeholder", Attrs: &ElementAttrs{Placeholder: &placeholder}},
		{ID: "e_value", Attrs: &ElementAttrs{Value: &value}},
		{ID: "e_progress", Attrs: &ElementAttrs{Aria: &AriaState{
			ValueText: &valueText, RoleDescription: &roleDescription,
		}}},
		{ID: "e_aria_label", Attrs: &ElementAttrs{Aria: &AriaState{Label: &ariaLabel}}},
		{ID: "e_aria_braillelabel", Attrs: &ElementAttrs{Aria: &AriaState{BrailleLabel: &ariaBrailleLabel}}},
		{ID: "e_aria_placeholder", Attrs: &ElementAttrs{Aria: &AriaState{Placeholder: &ariaPlaceholder}}},
		{ID: "e_aria_description", Attrs: &ElementAttrs{Aria: &AriaState{Description: &ariaDescription}}},
		{ID: "e_aria_labelledby", Attrs: &ElementAttrs{Aria: &AriaState{LabelledBy: &ariaLabelledBy}}},
		{ID: "e_aria_describedby", Attrs: &ElementAttrs{Aria: &AriaState{DescribedBy: &ariaDescribedBy}}},
		{ID: "e_aria_errormessage", Attrs: &ElementAttrs{Aria: &AriaState{ErrorMessage: &ariaErrorMessage}}},
		{ID: "e_aria_keyshortcuts", Attrs: &ElementAttrs{Aria: &AriaState{KeyShortcuts: &ariaKeyShortcuts}}},
	}}}}

	if results := FindByText(som, "wordmark"); len(results) != 1 || results[0].ID != "e_alt" {
		t.Fatalf("FindByText(wordmark) = %#v, want e_alt", results)
	}
	if results := FindByText(som, "documentation"); len(results) != 2 {
		t.Fatalf("FindByText(documentation) = %d, want 2", len(results))
	}
	if results := FindByText(som, "50 percent"); len(results) != 1 || results[0].ID != "e_progress" {
		t.Fatalf("FindByText(50 percent) = %#v, want e_progress", results)
	}
	if results := FindByText(som, "progress indicator"); len(results) != 1 || results[0].ID != "e_progress" {
		t.Fatalf("FindByText(progress indicator) = %#v, want e_progress", results)
	}
	if results := FindByText(som, "settings"); len(results) != 1 || results[0].ID != "e_aria_label" {
		t.Fatalf("FindByText(settings) = %#v, want e_aria_label", results)
	}
	if results := FindByText(som, "save action"); len(results) != 1 || results[0].ID != "e_aria_braillelabel" {
		t.Fatalf("FindByText(save action) = %#v, want e_aria_braillelabel", results)
	}
	if results := FindByLabel(som, "save action", true); len(results) != 1 || results[0].ID != "e_aria_braillelabel" {
		t.Fatalf("FindByLabel(save action) = %#v, want e_aria_braillelabel", results)
	}
	if results := FindByText(som, "filter results"); len(results) != 1 || results[0].ID != "e_aria_placeholder" {
		t.Fatalf("FindByText(filter results) = %#v, want e_aria_placeholder", results)
	}
	if results := FindByText(som, "password requirements"); len(results) != 1 || results[0].ID != "e_aria_description" {
		t.Fatalf("FindByText(password requirements) = %#v, want e_aria_description", results)
	}
	if results := FindByText(som, "search products"); len(results) != 1 || results[0].ID != "e_aria_labelledby" {
		t.Fatalf("FindByText(search products) = %#v, want e_aria_labelledby", results)
	}
	if results := FindByText(som, "search suggestions"); len(results) != 1 || results[0].ID != "e_aria_describedby" {
		t.Fatalf("FindByText(search suggestions) = %#v, want e_aria_describedby", results)
	}
	if results := FindByText(som, "at least 12 characters"); len(results) != 1 || results[0].ID != "e_aria_errormessage" {
		t.Fatalf("FindByText(at least 12 characters) = %#v, want e_aria_errormessage", results)
	}
	if results := FindByText(som, "control+k"); len(results) != 1 || results[0].ID != "e_aria_keyshortcuts" {
		t.Fatalf("FindByText(control+k) = %#v, want e_aria_keyshortcuts", results)
	}
}

func TestFindByTestIDSearchesNestedAndShadowElements(t *testing.T) {
	rootID := "root-hook"
	nestedID := "nested-hook"
	shadowID := "shadow-hook"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "root", Attrs: &ElementAttrs{TestID: &rootID}, Children: []Element{{
			ID: "nested", Attrs: &ElementAttrs{TestID: &nestedID},
		}}},
		{ID: "host", Shadow: &SomShadowRoot{Elements: []Element{{
			ID: "shadow", Attrs: &ElementAttrs{TestID: &shadowID},
		}}}},
	}}}}

	if got := FindByTestID(som, "nested-hook"); len(got) != 1 || got[0].ID != "nested" {
		t.Fatalf("FindByTestID(nested-hook) = %#v, want nested", got)
	}
	if got := FindByTestID(som, "NESTED-HOOK"); len(got) != 1 || got[0].ID != "nested" {
		t.Fatalf("FindByTestID(NESTED-HOOK) = %#v, want nested", got)
	}
	if got := FindByTestID(som, "shadow-hook"); len(got) != 1 || got[0].ID != "shadow" {
		t.Fatalf("FindByTestID(shadow-hook) = %#v, want shadow", got)
	}
	if got := FindByTestID(som, "missing"); len(got) != 0 {
		t.Fatalf("FindByTestID(missing) = %#v, want empty", got)
	}
}

func TestFindByTestIDNormalizesWhitespace(t *testing.T) {
	testID := "  Save\tAction  "
	som := &Som{Regions: []Region{{Elements: []Element{{
		ID: "save", Attrs: &ElementAttrs{TestID: &testID},
	}}}}}

	if got := FindByTestID(som, "save action"); len(got) != 1 || got[0].ID != "save" {
		t.Fatalf("FindByTestID(save action) = %#v, want save", got)
	}
}

func TestFindByLabelMatchesAriaDescription(t *testing.T) {
	description := "Password requirements"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "e_password", Attrs: &ElementAttrs{Aria: &AriaState{Description: &description}}},
	}}}}

	results := FindByLabel(som, "password requirements")
	if len(results) != 1 || results[0].ID != "e_password" {
		t.Fatalf("FindByLabel(password requirements) = %#v, want e_password", results)
	}
}

func TestFindByLabelMatchesAriaValueFallbacks(t *testing.T) {
	valueText := "Monthly plan"
	roleDescription := "Plan option"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "e_value_text", Attrs: &ElementAttrs{Aria: &AriaState{ValueText: &valueText}}},
		{ID: "e_role_description", Attrs: &ElementAttrs{Aria: &AriaState{RoleDescription: &roleDescription}}},
	}}}}

	for _, test := range []struct {
		label string
		want  string
	}{
		{label: "monthly plan", want: "e_value_text"},
		{label: "plan option", want: "e_role_description"},
	} {
		results := FindByLabel(som, test.label)
		if len(results) != 1 || results[0].ID != test.want {
			t.Fatalf("FindByLabel(%q) = %#v, want %s", test.label, results, test.want)
		}
	}
}

func TestFindByLabel(t *testing.T) {
	som := mustParse(t)

	if results := FindByLabel(som, "   "); len(results) != 0 {
		t.Fatalf("FindByLabel(whitespace) = %d, want 0", len(results))
	}
	if results := FindByLabel(som, "  search  "); len(results) != 1 || results[0].ID != "e5" {
		t.Fatalf("FindByLabel(normalized) = %#v, want e5", results)
	}

	results := FindByLabel(som, "search")
	if len(results) != 1 || results[0].ID != "e5" {
		t.Fatalf("FindByLabel(search) = %#v, want e5", results)
	}

	results = FindByLabel(som, "SEARCH", true)
	if len(results) != 1 || results[0].ID != "e5" {
		t.Fatalf("FindByLabel(SEARCH, exact) = %#v, want e5", results)
	}

	results = FindByLabel(som, "Search", true)
	if len(results) != 1 || results[0].ID != "e5" {
		t.Fatalf("FindByLabel(Search, exact) = %#v, want e5", results)
	}
}

func TestFindByPlaceholder(t *testing.T) {
	som := mustParse(t)
	if results := FindByPlaceholder(som, "  search  "); len(results) != 1 || results[0].ID != "e5" {
		t.Fatalf("FindByPlaceholder(normalized) = %#v, want e5", results)
	}
	if results := FindByPlaceholder(som, "SEARCH", true); len(results) != 0 {
		t.Fatalf("FindByPlaceholder(exact) = %#v, want no substring match", results)
	}
	if results := FindByPlaceholder(som, "Search...", true); len(results) != 1 || results[0].ID != "e5" {
		t.Fatalf("FindByPlaceholder(exact) = %#v, want e5", results)
	}
	if results := FindByPlaceholder(nil, "search"); results != nil {
		t.Fatalf("FindByPlaceholder(nil) = %#v, want nil", results)
	}
}

func TestFindByTitle(t *testing.T) {
	title := "  Account settings  "
	shadowTitle := "Help center"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "e_title", Attrs: &ElementAttrs{Title: &title}},
		{ID: "e_shadow_host", Shadow: &SomShadowRoot{Elements: []Element{{
			ID: "e_shadow_title", Attrs: &ElementAttrs{Title: &shadowTitle},
		}}}},
	}}}}

	if results := FindByTitle(som, " account "); len(results) != 1 || results[0].ID != "e_title" {
		t.Fatalf("FindByTitle(substring) = %#v, want e_title", results)
	}
	if results := FindByTitle(som, "HELP CENTER", true); len(results) != 1 || results[0].ID != "e_shadow_title" {
		t.Fatalf("FindByTitle(exact) = %#v, want e_shadow_title", results)
	}
	if results := FindByTitle(nil, "title"); results != nil {
		t.Fatalf("FindByTitle(nil) = %#v, want nil", results)
	}
}

func TestFindByHref(t *testing.T) {
	som := mustParse(t)
	if results := FindByHref(som, "about"); len(results) != 1 || results[0].ID != "e2" {
		t.Fatalf("FindByHref(substring) = %#v, want e2", results)
	}
	if results := FindByHref(som, "/", true); len(results) != 1 || results[0].ID != "e1" {
		t.Fatalf("FindByHref(exact) = %#v, want e1", results)
	}
	if results := FindByHref(som, "about", true); len(results) != 0 {
		t.Fatalf("FindByHref(exact) = %#v, want no partial match", results)
	}
	if results := FindByHref(nil, "/"); results != nil {
		t.Fatalf("FindByHref(nil) = %#v, want nil", results)
	}
}

func TestFindByRoleAcceptsWhitespacePrefix(t *testing.T) {
	som := mustParse(t)

	if results := FindByTag(som, "role button"); len(results) != 2 || results[0].ID != "e6" || results[1].ID != "e10" {
		t.Fatalf("FindByTag(role button) = %#v, want e6 and e10", results)
	}
	if results := FindByRole(som, "role main"); len(results) != 1 || results[0].ID != "r_main" {
		t.Fatalf("FindByRole(role main) = %#v, want r_main", results)
	}
}

func TestFindByLabelCompiledFallbacks(t *testing.T) {
	som := mustParse(t)

	if results := FindByLabel(som, "hero image"); len(results) != 1 || results[0].ID != "e7" {
		t.Fatalf("FindByLabel(alt fallback) = %#v, want e7", results)
	}

	title := "Save changes"
	som.Regions[1].Elements[3].Attrs = &ElementAttrs{Title: &title}
	if results := FindByLabel(som, "save changes", true); len(results) != 1 || results[0].ID != "e6" {
		t.Fatalf("FindByLabel(title fallback) = %#v, want e6", results)
	}

	ariaLabel := "Open settings"
	som.Regions[1].Elements[5].Shadow.Elements[0].Attrs.Aria.Label = &ariaLabel
	if results := FindByLabel(som, "open settings", true); len(results) != 1 || results[0].ID != "e10" {
		t.Fatalf("FindByLabel(aria-label fallback) = %#v, want e10", results)
	}

	text := "Save changes"
	textSom := &Som{Regions: []Region{{Elements: []Element{{
		ID: "e_text_label", Text: &text, Actions: []string{"click"},
	}}}}}
	if results := FindByLabel(textSom, "save changes", true); len(results) != 1 || results[0].ID != "e_text_label" {
		t.Fatalf("FindByLabel(text fallback) = %#v, want e_text_label", results)
	}
}

func TestFindByLabelRelationshipFallbacks(t *testing.T) {
	labelledBy := "Search products"
	describedBy := "Search suggestions"
	som := &Som{
		Regions: []Region{{
			Elements: []Element{
				{ID: "e_labelledby", Attrs: &ElementAttrs{Aria: &AriaState{LabelledBy: &labelledBy}}},
				{ID: "e_describedby", Attrs: &ElementAttrs{Aria: &AriaState{DescribedBy: &describedBy}}},
			},
		}},
	}

	if results := FindByLabel(som, "products"); len(results) != 1 || results[0].ID != "e_labelledby" {
		t.Fatalf("FindByLabel(aria-labelledby fallback) = %#v, want e_labelledby", results)
	}
	if results := FindByLabel(som, "suggestions"); len(results) != 1 || results[0].ID != "e_describedby" {
		t.Fatalf("FindByLabel(aria-describedby fallback) = %#v, want e_describedby", results)
	}
}

func TestFindActionTargetsByLabelNormalizesQueries(t *testing.T) {
	som := mustParse(t)

	exact := FindActionTargetByLabel(som, "  SEARCH  ")
	if exact == nil || exact.ID != "e5" {
		t.Fatalf("FindActionTargetByLabel(normalized) = %#v, want e5", exact)
	}

	partial := FindActionTargetsByLabel(som, "  sea  ", false)
	if len(partial) != 2 || partial[0].ID != "e5" || partial[1].ID != "e10" {
		t.Fatalf("FindActionTargetsByLabel(partial normalized) = %#v, want e5/e10", partial)
	}

	if got := FindActionTargetsByLabel(som, " \n\t", true); len(got) != 0 {
		t.Fatalf("FindActionTargetsByLabel(whitespace) = %#v, want none", got)
	}

	index := GetActionPlanIndex(som)
	indexed := FindActionTargetInIndex(index, "  SEARCH  ", "label")
	if indexed == nil || indexed.ID != "e5" {
		t.Fatalf("FindActionTargetInIndex(normalized label) = %#v, want e5", indexed)
	}
}

func TestFindActionTargetsByLabelCompiledFallbacks(t *testing.T) {
	title := "Save changes"
	placeholder := "Search documentation"
	alt := "Hero image"
	ariaLabel := "Open settings"
	ariaBrailleLabel := "Save action"
	ariaDescription := "Password requirements"
	ariaValueText := "Monthly plan"
	ariaRoleDescription := "Plan option"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "e_title", Role: "button", Actions: []string{"click"}, Attrs: &ElementAttrs{Title: &title}},
		{ID: "e_placeholder", Role: "text_input", Actions: []string{"type"}, Attrs: &ElementAttrs{Placeholder: &placeholder}},
		{ID: "e_alt", Role: "image", Actions: []string{"click"}, Attrs: &ElementAttrs{Alt: &alt}},
		{ID: "e_aria", Role: "button", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{
			Label: &ariaLabel, BrailleLabel: &ariaBrailleLabel, Description: &ariaDescription, ValueText: &ariaValueText, RoleDescription: &ariaRoleDescription,
		}}},
	}}}}

	for _, test := range []struct {
		name  string
		query string
		want  string
	}{
		{name: "title", query: "save changes", want: "e_title"},
		{name: "placeholder", query: "search documentation", want: "e_placeholder"},
		{name: "alt", query: "hero image", want: "e_alt"},
		{name: "aria label", query: "open settings", want: "e_aria"},
		{name: "aria braille label", query: "save action", want: "e_aria"},
		{name: "aria description", query: "password requirements", want: "e_aria"},
		{name: "aria value text", query: "monthly plan", want: "e_aria"},
		{name: "aria role description", query: "plan option", want: "e_aria"},
	} {
		t.Run(test.name, func(t *testing.T) {
			got := FindActionTargetsByLabel(som, test.query, true)
			if len(got) != 1 || got[0].ID != test.want {
				t.Fatalf("FindActionTargetsByLabel(%q) = %#v, want %s", test.query, got, test.want)
			}
		})
	}

	index := GetActionPlanIndex(som)
	for _, test := range []struct {
		query string
		want  string
	}{
		{query: "save changes", want: "e_title"},
		{query: "search documentation", want: "e_placeholder"},
		{query: "hero image", want: "e_alt"},
		{query: "open settings", want: "e_aria"},
		{query: "save action", want: "e_aria"},
		{query: "password requirements", want: "e_aria"},
		{query: "monthly plan", want: "e_aria"},
		{query: "plan option", want: "e_aria"},
	} {
		t.Run("indexed "+test.query, func(t *testing.T) {
			got := FindActionTargetInIndex(index, test.query, "label")
			if got == nil || got.ID != test.want {
				t.Fatalf("FindActionTargetInIndex(%q) = %#v, want %s", test.query, got, test.want)
			}
		})
	}

	plan := GetActionPlan(som)
	if len(plan) != 4 {
		t.Fatalf("GetActionPlan() = %d items, want 4", len(plan))
	}
	if plan[3].AriaDescription == nil || *plan[3].AriaDescription != ariaDescription {
		t.Fatalf("GetActionPlan() ARIA description = %#v, want %q", plan[3].AriaDescription, ariaDescription)
	}
	if plan[3].AriaBrailleLabel == nil || *plan[3].AriaBrailleLabel != ariaBrailleLabel {
		t.Fatalf("GetActionPlan() ARIA braille label = %#v, want %q", plan[3].AriaBrailleLabel, ariaBrailleLabel)
	}
}

func TestGetActionPlanUsesCompiledLabelFallbacks(t *testing.T) {
	title := "Save changes"
	placeholder := "Search documentation"
	alt := "Hero image"
	ariaLabel := "Open settings"
	ariaValueText := "Monthly plan"
	ariaRoleDescription := "Plan option"
	som := &Som{Regions: []Region{{Elements: []Element{
		{ID: "e_title", Role: "button", Actions: []string{"click"}, Attrs: &ElementAttrs{Title: &title}},
		{ID: "e_placeholder", Role: "text_input", Actions: []string{"type"}, Attrs: &ElementAttrs{Placeholder: &placeholder}},
		{ID: "e_alt", Role: "image", Actions: []string{"click"}, Attrs: &ElementAttrs{Alt: &alt}},
		{ID: "e_aria", Role: "button", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{Label: &ariaLabel}}},
		{ID: "e_value_text", Role: "slider", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{ValueText: &ariaValueText}}},
		{ID: "e_role_description", Role: "option", Actions: []string{"click"}, Attrs: &ElementAttrs{Aria: &AriaState{RoleDescription: &ariaRoleDescription}}},
	}}}}

	plan := GetActionPlan(som)
	if len(plan) != 6 {
		t.Fatalf("GetActionPlan() = %d items, want 6", len(plan))
	}
	for i, want := range []string{title, placeholder, alt, ariaLabel, ariaValueText, ariaRoleDescription} {
		if plan[i].Label == nil || *plan[i].Label != want {
			t.Errorf("plan[%d].Label = %v, want %q", i, plan[i].Label, want)
		}
	}
}

func TestFindByTextCompiledListItems(t *testing.T) {
	ordered := false
	som := &Som{
		SOMVersion: "1.0",
		URL:        "https://example.com",
		Title:      "Lists",
		Lang:       "en",
		Regions: []Region{
			{
				ID:   "r_main",
				Role: "main",
				Elements: []Element{
					{
						ID:   "e_list",
						Role: "list",
						Attrs: &ElementAttrs{
							Ordered: &ordered,
							Items: []ListItem{
								{Text: "Install"},
								{Text: "Configure"},
							},
						},
					},
				},
			},
		},
	}

	results := FindByText(som, "install")
	if len(results) != 1 {
		t.Fatalf("FindByText(install) = %d, want 1", len(results))
	}
	if results[0].ID != "e_list" {
		t.Errorf("ID = %q, want e_list", results[0].ID)
	}

	results = FindByText(som, "Configure")
	if len(results) != 1 {
		t.Fatalf("FindByText(Configure) = %d, want 1", len(results))
	}
	if results[0].ID != "e_list" {
		t.Errorf("ID = %q, want e_list", results[0].ID)
	}

	empty := FindByText(som, "nonexistent")
	if len(empty) != 0 {
		t.Errorf("FindByText(nonexistent) = %d, want 0", len(empty))
	}
}

func TestFindByTextCompiledTableCaptions(t *testing.T) {
	caption := "Plans"
	som := &Som{
		SOMVersion: "1.0",
		URL:        "https://example.com",
		Title:      "Tables",
		Lang:       "en",
		Regions: []Region{
			{
				ID:   "r_main",
				Role: "main",
				Elements: []Element{
					{
						ID:   "e_table",
						Role: "table",
						Attrs: &ElementAttrs{
							Caption: &caption,
							Headers: []string{"Plan", "Price"},
							Rows: [][]string{
								{"Starter", "$9"},
								{"Pro", "$29"},
							},
						},
					},
				},
			},
		},
	}

	results := FindByText(som, "plans")
	if len(results) != 1 {
		t.Fatalf("FindByText(plans) = %d, want 1", len(results))
	}
	if results[0].ID != "e_table" {
		t.Errorf("ID = %q, want e_table", results[0].ID)
	}

	results = FindByText(som, "Plans")
	if len(results) != 1 {
		t.Fatalf("FindByText(Plans) = %d, want 1", len(results))
	}
	if results[0].ID != "e_table" {
		t.Errorf("ID = %q, want e_table", results[0].ID)
	}

	empty := FindByText(som, "nonexistent")
	if len(empty) != 0 {
		t.Errorf("FindByText(nonexistent) = %d, want 0", len(empty))
	}
}

func TestFindByTextCompiledTableRows(t *testing.T) {
	som := &Som{
		SOMVersion: "1.0",
		URL:        "https://example.com",
		Title:      "Tables",
		Lang:       "en",
		Regions: []Region{
			{
				ID:   "r_main",
				Role: "main",
				Elements: []Element{
					{
						ID:   "e_table",
						Role: "table",
						Attrs: &ElementAttrs{
							Headers: []string{"Plan", "Price"},
							Rows: [][]string{
								{"Starter", "$9"},
								{"Pro", "$29"},
							},
						},
					},
				},
			},
		},
	}

	results := FindByText(som, "starter")
	if len(results) != 1 {
		t.Fatalf("FindByText(starter) = %d, want 1", len(results))
	}
	if results[0].ID != "e_table" {
		t.Errorf("ID = %q, want e_table", results[0].ID)
	}

	results = FindByText(som, "Price")
	if len(results) != 1 {
		t.Fatalf("FindByText(Price) = %d, want 1", len(results))
	}
	if results[0].ID != "e_table" {
		t.Errorf("ID = %q, want e_table", results[0].ID)
	}

	empty := FindByText(som, "nonexistent")
	if len(empty) != 0 {
		t.Errorf("FindByText(nonexistent) = %d, want 0", len(empty))
	}
}

func TestFindByTextCompiledSelectOptions(t *testing.T) {
	som := &Som{
		SOMVersion: "1.0",
		URL:        "https://example.com/form",
		Title:      "Form Page",
		Lang:       "en",
		Regions: []Region{
			{
				ID:   "r_main",
				Role: "main",
				Elements: []Element{
					{
						ID:   "e_select",
						Role: "select",
						Attrs: &ElementAttrs{
							Options: []SelectOption{
								{Value: "us", Text: "United States"},
								{Value: "ca", Text: "Canada"},
							},
						},
					},
				},
			},
		},
	}

	results := FindByText(som, "united states")
	if len(results) != 1 {
		t.Fatalf("FindByText(united states) = %d, want 1", len(results))
	}
	if results[0].ID != "e_select" {
		t.Errorf("ID = %q, want e_select", results[0].ID)
	}

	results = FindByText(som, "Canada")
	if len(results) != 1 {
		t.Fatalf("FindByText(Canada) = %d, want 1", len(results))
	}
	if results[0].ID != "e_select" {
		t.Errorf("ID = %q, want e_select", results[0].ID)
	}

	empty := FindByText(som, "nonexistent")
	if len(empty) != 0 {
		t.Errorf("FindByText(nonexistent) = %d, want 0", len(empty))
	}
}

func TestFlatElements(t *testing.T) {
	som := mustParse(t)

	flat := FlatElements(som)
	if len(flat) != 10 {
		t.Fatalf("FlatElements = %d, want 10", len(flat))
	}
}

func TestFindByActionAndHint(t *testing.T) {
	som := mustParse(t)

	clickable := FindByAction(som, "click")
	if len(clickable) != 5 {
		t.Fatalf("FindByAction(click) = %d, want 5", len(clickable))
	}
	if got := FindByAction(som, "action:type_text"); len(got) != 1 || got[0].ID != "e5" {
		t.Fatalf("FindByAction(action:type_text) = %#v, want e5", got)
	}

	primary := FindByHint(som, "primary")
	if len(primary) != 1 {
		t.Fatalf("FindByHint(primary) = %d, want 1", len(primary))
	}
	if primary[0].ID != "e10" {
		t.Errorf("ID = %q, want e10", primary[0].ID)
	}

	variants := &Som{Regions: []Region{{Elements: []Element{{
		ID:      "variant",
		Actions: []string{" TYPE-TEXT "},
		Hints:   []string{" Primary "},
	}}}}}
	if got := FindByAction(variants, "action:type_text"); len(got) != 1 || got[0].ID != "variant" {
		t.Fatalf("FindByAction(action:type_text) = %#v, want normalized action match", got)
	}
	if got := FindByHint(variants, "primary"); len(got) != 1 || got[0].ID != "variant" {
		t.Fatalf("FindByHint(primary) = %#v, want normalized hint match", got)
	}
	if got := FindByHint(variants, " "); got != nil {
		t.Fatalf("FindByHint(blank) = %#v, want nil", got)
	}
}

func TestGetActionPlan(t *testing.T) {
	som := mustParse(t)

	plan := GetActionPlan(som)
	if len(plan) != 5 {
		t.Fatalf("GetActionPlan = %d, want 5", len(plan))
	}

	var filters *ActionPlanItem
	for i := range plan {
		if plan[i].ID == "e10" {
			filters = &plan[i]
			break
		}
	}
	if filters == nil {
		t.Fatal("action plan missing shadow-root button")
	}
	if filters.Label == nil || *filters.Label != "Open filters" {
		t.Errorf("Label = %v, want Open filters", filters.Label)
	}
	if filters.HTMLID == nil || *filters.HTMLID != "open-filters" {
		t.Errorf("HTMLID = %v, want open-filters", filters.HTMLID)
	}
	if !filters.Enabled {
		t.Error("Enabled = false, want true")
	}
	if filters.CacheKey == "" {
		t.Error("CacheKey is empty")
	}
	if got := GetActionPlanCacheKey(*filters); got != filters.CacheKey {
		t.Errorf("GetActionPlanCacheKey = %q, want %q", got, filters.CacheKey)
	}
	if filters.Name == nil || *filters.Name != "filters" {
		t.Errorf("Name = %v, want filters", filters.Name)
	}
	if filters.Description == nil || *filters.Description != "Shows advanced search filters" {
		t.Errorf("Description = %v, want Shows advanced search filters", filters.Description)
	}
	if len(filters.Actions) != 1 || filters.Actions[0] != "click" {
		t.Errorf("Actions = %v, want [click]", filters.Actions)
	}
}

func TestGetActionPlanDisabledTarget(t *testing.T) {
	disabled := true
	text := "Archive"
	som := &Som{
		Regions: []Region{
			{
				ID:   "r_form",
				Role: "form",
				Elements: []Element{
					{
						ID:      "locked",
						Role:    "button",
						Text:    &text,
						Actions: []string{"click"},
						Attrs:   &ElementAttrs{Disabled: &disabled},
					},
				},
			},
		},
	}

	plan := GetActionPlan(som)
	if len(plan) != 1 {
		t.Fatalf("GetActionPlan = %d, want 1", len(plan))
	}
	item := plan[0]
	if item.Enabled {
		t.Error("Enabled = true, want false")
	}
	if item.Disabled == nil || !*item.Disabled {
		t.Errorf("Disabled = %v, want true", item.Disabled)
	}
	if item.BlockedReason == nil || *item.BlockedReason != "disabled" {
		t.Errorf("BlockedReason = %v, want disabled", item.BlockedReason)
	}
	if item.CacheKey != "plasmate-action:v1:2de92b9a" {
		t.Errorf("CacheKey = %q, want plasmate-action:v1:2de92b9a", item.CacheKey)
	}
}

func TestGetActionPlanAriaDisabledTarget(t *testing.T) {
	ariaDisabled := true
	text := "Archive"
	som := &Som{
		Regions: []Region{{Elements: []Element{{
			ID:      "aria-locked",
			Role:    "button",
			Text:    &text,
			Actions: []string{"click"},
			Attrs:   &ElementAttrs{AriaDisabled: &ariaDisabled},
		}}}},
	}

	item := GetActionPlan(som)[0]
	if item.AriaDisabled == nil || !*item.AriaDisabled {
		t.Errorf("AriaDisabled = %v, want true", item.AriaDisabled)
	}
	if item.Enabled {
		t.Error("Enabled = true, want false")
	}
	if item.BlockedReason == nil || *item.BlockedReason != "aria-disabled" {
		t.Errorf("BlockedReason = %v, want aria-disabled", item.BlockedReason)
	}
}

func TestGetActionPlanNestedAriaDisabledTarget(t *testing.T) {
	ariaDisabled := true
	text := "Archive"
	som := &Som{
		Regions: []Region{{Elements: []Element{{
			ID:      "aria-state-locked",
			Role:    "button",
			Text:    &text,
			Actions: []string{"click"},
			Attrs:   &ElementAttrs{Aria: &AriaState{Disabled: &ariaDisabled}},
		}}}},
	}

	item := GetActionPlan(som)[0]
	if item.Disabled == nil || !*item.Disabled {
		t.Errorf("Disabled = %v, want true", item.Disabled)
	}
	if item.Enabled {
		t.Error("Enabled = true, want false")
	}
	if item.BlockedReason == nil || *item.BlockedReason != "disabled" {
		t.Errorf("BlockedReason = %v, want disabled", item.BlockedReason)
	}
}

func TestGetActionPlanMatchesSharedAvailabilityManifest(t *testing.T) {
	somBytes, err := os.ReadFile("../../integrations/fixtures/action-availability.som.json")
	if err != nil {
		t.Fatalf("ReadFile SOM fixture failed: %v", err)
	}
	som, err := Parse(somBytes)
	if err != nil {
		t.Fatalf("Parse fixture failed: %v", err)
	}

	expectedBytes, err := os.ReadFile("../../integrations/fixtures/action-availability.expected.json")
	if err != nil {
		t.Fatalf("ReadFile expected fixture failed: %v", err)
	}
	var expected struct {
		ActionTargets []map[string]interface{} `json:"action_targets"`
	}
	if err := json.Unmarshal(expectedBytes, &expected); err != nil {
		t.Fatalf("Unmarshal expected fixture failed: %v", err)
	}

	actualBytes, err := json.Marshal(GetActionPlan(som))
	if err != nil {
		t.Fatalf("Marshal action plan failed: %v", err)
	}
	var actual []map[string]interface{}
	if err := json.Unmarshal(actualBytes, &actual); err != nil {
		t.Fatalf("Unmarshal action plan failed: %v", err)
	}

	if !reflect.DeepEqual(actual, expected.ActionTargets) {
		t.Errorf("GetActionPlan() = %#v, want %#v", actual, expected.ActionTargets)
	}
}

func TestActionPlanLookupHelpers(t *testing.T) {
	somBytes, err := os.ReadFile("../../integrations/fixtures/action-availability.som.json")
	if err != nil {
		t.Fatalf("ReadFile SOM fixture failed: %v", err)
	}
	som, err := Parse(somBytes)
	if err != nil {
		t.Fatalf("Parse fixture failed: %v", err)
	}
	if billing := FindByID(som, "e_billing"); billing == nil || billing.Attrs == nil {
		t.Fatal("FindByID(e_billing) missing fixture link")
	} else {
		disabled := true
		billing.Attrs.Disabled = &disabled
	}

	save := FindActionTargetByID(som, "e_save")
	if save == nil {
		t.Fatal("FindActionTargetByID missing e_save")
	}
	if save.HTMLID == nil || *save.HTMLID != "save-button" {
		t.Fatalf("HTMLID = %v, want save-button", save.HTMLID)
	}
	if save.TestID == nil || *save.TestID != "settings-save" {
		t.Fatalf("TestID = %v, want settings-save", save.TestID)
	}
	if byCache := FindActionTargetByCacheKey(som, save.CacheKey); byCache == nil || byCache.ID != save.ID {
		t.Fatalf("FindActionTargetByCacheKey = %#v, want %s", byCache, save.ID)
	}
	if byHTML := FindActionTargetByHTMLID(som, "save-button"); byHTML == nil || byHTML.ID != save.ID {
		t.Fatalf("FindActionTargetByHTMLID = %#v, want %s", byHTML, save.ID)
	}
	if byTest := FindActionTargetByTestID(som, "settings-save"); byTest == nil || byTest.ID != save.ID {
		t.Fatalf("FindActionTargetByTestID = %#v, want %s", byTest, save.ID)
	}
	if byAccessKey := FindActionTarget(som, " S ", "accesskey"); byAccessKey == nil || byAccessKey.ID != save.ID {
		t.Fatalf("FindActionTarget(accesskey) = %#v, want %s", byAccessKey, save.ID)
	}
	if byTests := FindActionTargetsByTestID(som, "settings-save"); len(byTests) != 1 || byTests[0].ID != save.ID {
		t.Fatalf("FindActionTargetsByTestID = %#v, want %s", byTests, save.ID)
	}
	if byTests := FindActionTargetsByTestID(som, "missing"); len(byTests) != 0 {
		t.Fatalf("FindActionTargetsByTestID(missing) = %#v, want empty", byTests)
	}
	if byHref := FindActionTargetsByHref(som, " /billing ", true); len(byHref) != 1 || byHref[0].ID != "e_billing" {
		t.Fatalf("FindActionTargetsByHref(exact) = %#v, want e_billing", byHref)
	}
	if byHref := FindActionTargetByHref(som, " /billing "); byHref == nil || byHref.ID != "e_billing" {
		t.Fatalf("FindActionTargetByHref = %#v, want e_billing", byHref)
	}
	if byHref := FindActionTargetByHref(som, " /billing ", true); byHref != nil {
		t.Fatalf("FindActionTargetByHref(enabled-only) = %#v, want no match", byHref)
	}
	if byHref := FindActionTargetByHref(som, "bill"); byHref != nil {
		t.Fatalf("FindActionTargetByHref(substring) = %#v, want no match", byHref)
	}
	if byHref := FindActionTarget(som, " /billing ", "href"); byHref == nil || byHref.ID != "e_billing" {
		t.Fatalf("FindActionTarget(href) = %#v, want e_billing", byHref)
	}
	if byHref := FindActionTarget(som, "bill", "href"); byHref != nil {
		t.Fatalf("FindActionTarget(href substring) = %#v, want no match", byHref)
	}
	if byHref := FindActionTargetsByHref(som, "bill", false); len(byHref) != 1 || byHref[0].ID != "e_billing" {
		t.Fatalf("FindActionTargetsByHref(substring) = %#v, want e_billing", byHref)
	}
	if byHref := FindActionTargetsByHref(som, "missing", false); len(byHref) != 0 {
		t.Fatalf("FindActionTargetsByHref(missing) = %#v, want empty", byHref)
	}
	if byHref := FindActionTargetsByHref(som, "/billing", true, true); len(byHref) != 0 {
		t.Fatalf("FindActionTargetsByHref(enabled-only) = %#v, want empty", byHref)
	}
	for _, value := range []string{"e_save", save.CacheKey, "save-button", "settings-save"} {
		if found := FindActionTarget(som, value); found == nil || found.ID != save.ID {
			t.Fatalf("FindActionTarget(%q) = %#v, want %s", value, found, save.ID)
		}
	}
	if byTest := FindActionTarget(som, "settings-save", "test_id"); byTest == nil || byTest.ID != save.ID {
		t.Fatalf("FindActionTarget(test_id) = %#v, want %s", byTest, save.ID)
	}

	index := GetActionPlanIndex(som)
	if index.ByID["e_save"].ID != save.ID {
		t.Fatalf("ByID[e_save] = %#v, want %s", index.ByID["e_save"], save.ID)
	}
	if index.ByCacheKey[save.CacheKey].ID != save.ID {
		t.Fatalf("ByCacheKey[%s] missing save target", save.CacheKey)
	}
	if index.ByHTMLID["save-button"].ID != save.ID {
		t.Fatalf("ByHTMLID[save-button] missing save target")
	}
	if index.ByTestID["settings-save"].ID != save.ID {
		t.Fatalf("ByTestID[settings-save] missing save target")
	}
	if index.ByAccessKey["s"].ID != save.ID {
		t.Fatalf("ByAccessKey[s] missing save target")
	}
	if index.ByLabel["plan"].ID != "e_plan" {
		t.Fatalf("ByLabel[plan] = %#v, want e_plan", index.ByLabel["plan"])
	}
	if got := index.ByRole["button"]; len(got) != 2 || got[0].ID != "e_save" || got[1].ID != "e_preview" {
		t.Fatalf("ByRole[button] = %#v, want e_save/e_preview", got)
	}
	if got := index.ByAction["click"]; len(got) != 3 || got[0].ID != "e_save" || got[1].ID != "e_preview" || got[2].ID != "e_billing" {
		t.Fatalf("ByAction[click] = %#v, want e_save/e_preview/e_billing", got)
	}
	if got := FindActionTargetsByRole(som, "button"); len(got) != 2 || got[0].ID != "e_save" || got[1].ID != "e_preview" {
		t.Fatalf("FindActionTargetsByRole(button) = %#v, want e_save/e_preview", got)
	}
	if got := FindActionTargetsByRole(som, "menu-item"); len(got) != 2 || got[0].ID != "e_save" || got[1].ID != "e_preview" {
		t.Fatalf("FindActionTargetsByRole(menu-item) = %#v, want e_save/e_preview", got)
	}
	if got := FindActionTargetsByAction(som, "click"); len(got) != 3 || got[0].ID != "e_save" || got[1].ID != "e_preview" || got[2].ID != "e_billing" {
		t.Fatalf("FindActionTargetsByAction(click) = %#v, want e_save/e_preview/e_billing", got)
	}
	legacyActionSom := &Som{Regions: []Region{{Elements: []Element{
		{ID: "e_legacy_type", Role: "text_input", Actions: []string{"type_text"}},
		{ID: "e_canonical_type", Role: "text_input", Actions: []string{"type", "type_text"}},
	}}}}
	if got := FindActionTargetsByAction(legacyActionSom, "type"); len(got) != 2 || got[0].ID != "e_legacy_type" || got[1].ID != "e_canonical_type" {
		t.Fatalf("FindActionTargetsByAction(type) = %#v, want both legacy and canonical targets once", got)
	}
	for _, alias := range []string{"action : submit", "action=submit", `"action:submit"`} {
		if got := FindActionTargetsByAction(som, alias); len(got) != 1 || got[0].ID != "e_save" {
			t.Fatalf("FindActionTargetsByAction(%q) = %#v, want e_save", alias, got)
		}
	}
	canonicalType := FindActionTargetsByAction(som, "type")
	if got := FindActionTargetsByAction(som, "action=type_text"); !reflect.DeepEqual(got, canonicalType) {
		t.Fatalf("FindActionTargetsByAction(action=type_text) = %#v, want canonical type targets", got)
	}
	canonicalSelect := FindActionTargetsByAction(som, "select")
	if got := FindActionTargetsByAction(som, "action:select_option"); !reflect.DeepEqual(got, canonicalSelect) {
		t.Fatalf("FindActionTargetsByAction(action:select_option) = %#v, want canonical select targets", got)
	}
	reset := "reset"
	resetSom := &Som{Regions: []Region{{Elements: []Element{{
		ID: "e_reset", Role: "button", Actions: []string{"click"},
		Attrs: &ElementAttrs{ButtonType: &reset},
	}}}}}
	if got := FindActionTargetsByAction(resetSom, "reset"); len(got) != 1 || got[0].ID != "e_reset" {
		t.Fatalf("FindActionTargetsByAction(reset) = %#v, want e_reset", got)
	}
	if found := FindActionTargetByLabel(som, "Plan"); found == nil || found.ID != "e_plan" {
		t.Fatalf("FindActionTargetByLabel(Plan) = %#v, want e_plan", found)
	}
	if found := FindActionTarget(som, "Plan", "label"); found == nil || found.ID != "e_plan" {
		t.Fatalf("FindActionTarget(label) = %#v, want e_plan", found)
	}
	if got := FindActionTargetsByLabel(som, "billing", false); len(got) != 2 || got[0].ID != "e_annual" || got[1].ID != "e_billing" {
		t.Fatalf("FindActionTargetsByLabel(billing) = %#v, want e_annual/e_billing", got)
	}
	if got := FindActionTargetsByLabel(som, "Billing settings", true); len(got) != 1 || got[0].ID != "e_billing" {
		t.Fatalf("FindActionTargetsByLabel(exact Billing settings) = %#v, want e_billing", got)
	}
	if found := FindActionTargetInIndex(index, save.CacheKey); found == nil || found.ID != save.ID {
		t.Fatalf("FindActionTargetInIndex(cache_key) = %#v, want %s", found, save.ID)
	}
	if found := FindActionTargetInIndex(index, " /billing ", "href"); found == nil || found.ID != "e_billing" {
		t.Fatalf("FindActionTargetInIndex(href) = %#v, want e_billing", found)
	}
	if found := FindActionTargetInIndex(index, "Plan", "label"); found == nil || found.ID != "e_plan" {
		t.Fatalf("FindActionTargetInIndex(label) = %#v, want e_plan", found)
	}
	if found := FindActionTargetInIndex(index, " S ", "accesskey"); found == nil || found.ID != save.ID {
		t.Fatalf("FindActionTargetInIndex(accesskey) = %#v, want %s", found, save.ID)
	}
}

func TestFindActionTargetsByTestIDEnabledOnly(t *testing.T) {
	disabled := true
	enabledTestID := "save"
	disabledTestID := "save"
	enabledText := "Save"
	disabledText := "Save duplicate"
	som := &Som{Regions: []Region{{ID: "r", Role: "main", Elements: []Element{
		{ID: "enabled", Role: "button", Text: &enabledText, Actions: []string{"click"}, Attrs: &ElementAttrs{TestID: &enabledTestID}},
		{ID: "disabled", Role: "button", Text: &disabledText, Actions: []string{"click"}, Attrs: &ElementAttrs{TestID: &disabledTestID, Disabled: &disabled}},
	}}}}

	if got := FindActionTargetsByTestID(som, "save"); len(got) != 2 {
		t.Fatalf("FindActionTargetsByTestID = %#v, want 2 matches", got)
	}
	if got := FindActionTargetsByTestID(som, "save", true); len(got) != 1 || got[0].ID != "enabled" {
		t.Fatalf("FindActionTargetsByTestID(enabledOnly) = %#v, want enabled match", got)
	}
}

func TestFindActionTargetsByTestIDNormalizesWhitespaceAndCase(t *testing.T) {
	testID := "  Settings\tSave  "
	text := "Save"
	som := &Som{Regions: []Region{{Elements: []Element{{
		ID: "save", Role: "button", Text: &text, Actions: []string{"click"},
		Attrs: &ElementAttrs{TestID: &testID},
	}}}}}

	if got := FindActionTargetsByTestID(som, "settings save"); len(got) != 1 || got[0].ID != "save" {
		t.Fatalf("FindActionTargetsByTestID(settings save) = %#v, want save", got)
	}
	if got := FindActionTarget(som, " SETTINGS\nSAVE "); got == nil || got.ID != "save" {
		t.Fatalf("FindActionTarget(normalized test_id) = %#v, want save", got)
	}
	if got := FindActionTargetInIndex(GetActionPlanIndex(som), "settings save", "test_id"); got == nil || got.ID != "save" {
		t.Fatalf("FindActionTargetInIndex(normalized test_id) = %#v, want save", got)
	}
}

func TestFindActionTargetInIndexSupportsLegacyRawTestIDKeys(t *testing.T) {
	testID := "  Settings\tSave  "
	item := ActionPlanItem{ID: "save", TestID: &testID}
	index := ActionPlanIndex{ByTestID: map[string]ActionPlanItem{testID: item}}

	if got := FindActionTargetInIndex(index, "settings save", "test_id"); got == nil || got.ID != "save" {
		t.Fatalf("FindActionTargetInIndex(legacy test_id) = %#v, want save", got)
	}
}

func TestFindActionTargetsByHTMLIDEnabledOnly(t *testing.T) {
	disabled := true
	enabledHTMLID := "save-button"
	disabledHTMLID := "save-button"
	enabledText := "Save"
	disabledText := "Save duplicate"
	som := &Som{Regions: []Region{{ID: "r", Role: "main", Elements: []Element{
		{ID: "enabled", Role: "button", HTMLID: &enabledHTMLID, Text: &enabledText, Actions: []string{"click"}},
		{ID: "disabled", Role: "button", HTMLID: &disabledHTMLID, Text: &disabledText, Actions: []string{"click"}, Attrs: &ElementAttrs{Disabled: &disabled}},
	}}}}
	if got := FindActionTargetsByHTMLID(som, "save-button"); len(got) != 2 {
		t.Fatalf("FindActionTargetsByHTMLID = %#v, want 2 matches", got)
	}
	if got := FindActionTargetsByHTMLID(som, "save-button", true); len(got) != 1 || got[0].ID != "enabled" {
		t.Fatalf("FindActionTargetsByHTMLID(enabledOnly) = %#v, want enabled match", got)
	}
	if got := FindActionTargetsByHTMLID(som, "missing"); len(got) != 0 {
		t.Fatalf("FindActionTargetsByHTMLID(missing) = %#v, want empty", got)
	}
}

func TestFindActionTargetSingularLocatorsHonorEnabledOnly(t *testing.T) {
	disabled := true
	htmlID := "save-button"
	testID := "settings-save"
	som := &Som{Regions: []Region{{ID: "r", Role: "main", Elements: []Element{
		{ID: "disabled", Role: "button", Actions: []string{"click"}, Attrs: &ElementAttrs{TestID: &testID, Disabled: &disabled}},
		{ID: "enabled", Role: "button", Actions: []string{"click"}, Attrs: &ElementAttrs{TestID: &testID}},
	}}}}

	if got := FindActionTargetByTestID(som, testID); got == nil || got.ID != "disabled" {
		t.Fatalf("FindActionTargetByTestID = %#v, want disabled first", got)
	}
	if got := FindActionTargetByTestID(som, testID, true); got == nil || got.ID != "enabled" {
		t.Fatalf("FindActionTargetByTestID(enabledOnly) = %#v, want enabled", got)
	}

	som.Regions[0].Elements[0].HTMLID = &htmlID
	som.Regions[0].Elements[1].HTMLID = &htmlID
	if got := FindActionTargetByHTMLID(som, htmlID, true); got == nil || got.ID != "enabled" {
		t.Fatalf("FindActionTargetByHTMLID(enabledOnly) = %#v, want enabled", got)
	}
}

func TestFindActionTargetRejectsEmptyLookup(t *testing.T) {
	emptyID := ""
	text := "Unnamed action"
	som := &Som{Regions: []Region{{ID: "r", Role: "main", Elements: []Element{
		{ID: emptyID, Role: "button", HTMLID: &emptyID, Text: &text, Actions: []string{"click"}},
	}}}}
	if got := FindActionTarget(som, "", "id"); got != nil {
		t.Fatalf("FindActionTarget(empty id) = %#v, want nil", got)
	}
	if got := FindActionTarget(som, "  ", "html_id"); got != nil {
		t.Fatalf("FindActionTarget(whitespace html id) = %#v, want nil", got)
	}
}

func TestEnabledActionPlanIndexFiltersBlockedTargets(t *testing.T) {
	somBytes, err := os.ReadFile("../../integrations/fixtures/action-availability.som.json")
	if err != nil {
		t.Fatalf("ReadFile SOM fixture failed: %v", err)
	}
	som, err := Parse(somBytes)
	if err != nil {
		t.Fatalf("Parse fixture failed: %v", err)
	}

	for _, item := range EnabledActionPlan(som) {
		if !item.Enabled {
			t.Fatalf("EnabledActionPlan included disabled target: %#v", item)
		}
	}
	index := GetActionPlanIndex(som, true)
	if _, ok := index.ByID["e_save"]; ok {
		t.Fatal("enabled-only index included blocked e_save target")
	}
	if _, ok := index.ByTestID["settings-save"]; ok {
		t.Fatal("enabled-only index included blocked settings-save target")
	}
	if _, ok := index.ByLabel["Preview changes"]; ok {
		t.Fatal("enabled-only index included blocked Preview changes label")
	}
	if _, ok := index.ByID["e_plan"]; !ok {
		t.Fatal("enabled-only index omitted enabled e_plan target")
	}
	if index.ByLabel["plan"].ID != "e_plan" {
		t.Fatalf("enabled-only ByLabel[plan] = %#v, want e_plan", index.ByLabel["plan"])
	}
	if _, ok := index.ByRole["button"]; ok {
		t.Fatal("enabled-only index included blocked button targets")
	}
	if got := index.ByAction["click"]; len(got) != 1 || got[0].ID != "e_billing" {
		t.Fatalf("enabled-only ByAction[click] = %#v, want e_billing", got)
	}
	if got := FindActionTargetsByAction(som, "click", true); len(got) != 1 || got[0].ID != "e_billing" {
		t.Fatalf("enabled-only FindActionTargetsByAction(click) = %#v, want e_billing", got)
	}
	if got := FindActionTargetsByLabel(som, "preview", false, true); len(got) != 0 {
		t.Fatalf("enabled-only FindActionTargetsByLabel(preview) = %#v, want none", got)
	}
}

func TestTokenEstimate(t *testing.T) {
	som := mustParse(t)

	est := TokenEstimate(som)
	if est != 300 { // 1200 / 4
		t.Errorf("TokenEstimate = %d, want 300", est)
	}
}

func TestTokenEstimateRoundsUpCanonicalBytes(t *testing.T) {
	som := &Som{Meta: SomMeta{SOMBytes: 5}}

	if est := TokenEstimate(som); est != 2 {
		t.Errorf("TokenEstimate = %d, want 2 for 5 SOM bytes", est)
	}
}

func TestSDKVersionMatchesVersionFile(t *testing.T) {
	version, err := os.ReadFile("VERSION")
	if err != nil {
		t.Fatalf("ReadFile VERSION failed: %v", err)
	}
	if got := strings.TrimSpace(string(version)); got != SDKVersion {
		t.Fatalf("VERSION = %q, SDKVersion = %q", got, SDKVersion)
	}
}

func TestTokenEstimateZero(t *testing.T) {
	som := &Som{}
	if TokenEstimate(som) != 0 {
		t.Errorf("TokenEstimate of empty SOM should be 0")
	}
}

func TestRoundTrip(t *testing.T) {
	som := mustParse(t)

	data, err := json.Marshal(som)
	if err != nil {
		t.Fatalf("Marshal failed: %v", err)
	}

	som2, err := Parse(data)
	if err != nil {
		t.Fatalf("Parse round-trip failed: %v", err)
	}
	if som2.Title != som.Title {
		t.Errorf("Title mismatch after round-trip")
	}
	if len(som2.Regions) != len(som.Regions) {
		t.Errorf("Regions count mismatch after round-trip")
	}
	if som2.Meta.ElementCount != som.Meta.ElementCount {
		t.Errorf("ElementCount mismatch after round-trip")
	}
}
