package plasmate

import (
	"encoding/json"
	"fmt"
	"hash/fnv"
	"sort"
	"strconv"
	"strings"
)

// FindByRole returns all regions matching the given role.
func FindByRole(som *Som, role string) []Region {
	if som == nil {
		return nil
	}
	var result []Region
	role = normalizeRegionRoleAlias(role)
	for _, r := range som.Regions {
		if strings.EqualFold(strings.TrimSpace(r.Role), role) {
			result = append(result, r)
		}
	}
	return result
}

// FindByRegionLabel returns regions whose accessible label matches label.
// Matching is case-insensitive and uses substring matching unless exact is true.
func FindByRegionLabel(som *Som, label string, exact ...bool) []Region {
	if som == nil {
		return nil
	}
	needle := normalizeQueryText(label)
	if needle == "" {
		return nil
	}
	exactMatch := len(exact) > 0 && exact[0]
	var result []Region
	for _, region := range som.Regions {
		if region.Label == nil {
			continue
		}
		candidate := normalizeQueryText(*region.Label)
		if (exactMatch && candidate == needle) || (!exactMatch && strings.Contains(candidate, needle)) {
			result = append(result, region)
		}
	}
	return result
}

// FindByRegionAction returns regions whose form action matches action.
// Matching is case-insensitive and uses substring matching unless exact is true.
func FindByRegionAction(som *Som, action string, exact ...bool) []Region {
	if som == nil {
		return nil
	}
	needle := normalizeQueryText(action)
	if needle == "" {
		return nil
	}
	exactMatch := len(exact) > 0 && exact[0]
	var result []Region
	for _, region := range som.Regions {
		if region.Action == nil {
			continue
		}
		candidate := normalizeQueryText(*region.Action)
		if (exactMatch && candidate == needle) || (!exactMatch && strings.Contains(candidate, needle)) {
			result = append(result, region)
		}
	}
	return result
}

// normalizeRegionRoleAlias keeps region lookups tolerant of common HTML/ARIA
// names while preserving the canonical SOM roles.
func normalizeRegionRoleAlias(role string) string {
	role = normalizeRoleQuery(role)
	aliases := map[string]string{
		"article":            "content",
		"articles":           "content",
		"article_region":     "content",
		"article_regions":    "content",
		"article-region":     "content",
		"article-regions":    "content",
		"article region":     "content",
		"article regions":    "content",
		"asides":             "aside",
		"banner":             "header",
		"complementary":      "aside",
		"complementaries":    "aside",
		"contentinfo":        "footer",
		"contentinfos":       "footer",
		"content_info":       "footer",
		"content_infos":      "footer",
		"contents":           "content",
		"content_region":     "content",
		"content_regions":    "content",
		"dialog":             "dialog",
		"dialogs":            "dialog",
		"alertdialog":        "dialog",
		"alertdialogs":       "dialog",
		"alert_dialog":       "dialog",
		"alert_dialogs":      "dialog",
		"footers":            "footer",
		"form":               "form",
		"forms":              "form",
		"headers":            "header",
		"main_content":       "main",
		"main_contents":      "main",
		"main-content":       "main",
		"main-contents":      "main",
		"main content":       "main",
		"main contents":      "main",
		"main_region":        "main",
		"main_regions":       "main",
		"maincontent":        "main",
		"maincontents":       "main",
		"primary":            "main",
		"primary_content":    "main",
		"primary_contents":   "main",
		"primary-content":    "main",
		"primary-contents":   "main",
		"primary content":    "main",
		"primary contents":   "main",
		"primarycontent":     "main",
		"primarycontents":    "main",
		"primary_region":     "main",
		"primary_regions":    "main",
		"primary-region":     "main",
		"primary-regions":    "main",
		"primary region":     "main",
		"primary regions":    "main",
		"nav":                "navigation",
		"navs":               "navigation",
		"navigation":         "navigation",
		"navigations":        "navigation",
		"nav_region":         "navigation",
		"nav_regions":        "navigation",
		"navigation_region":  "navigation",
		"navigation_regions": "navigation",
		"region":             "content",
		"regions":            "content",
		"search":             "navigation",
		"searches":           "navigation",
		"search_nav":         "navigation",
		"search_navigation":  "navigation",
		"search_navigations": "navigation",
		"sidebar":            "aside",
		"sidebars":           "aside",
	}
	aliases["complementary_region"] = "aside"
	aliases["complementary_regions"] = "aside"
	if canonical, ok := aliases[role]; ok {
		return canonical
	}
	return role
}

// FindByRegionID searches top-level regions for the given SOM region ID.
// Returns nil if not found.
func FindByRegionID(som *Som, id string) *Region {
	if som == nil {
		return nil
	}
	for i := range som.Regions {
		if som.Regions[i].ID == id {
			return &som.Regions[i]
		}
	}
	return nil
}

// FindByID searches all regions for an element with the given ID.
// Returns nil if not found.
func FindByID(som *Som, id string) *Element {
	if som == nil {
		return nil
	}
	for _, r := range som.Regions {
		if el := findByIDInSlice(r.Elements, id); el != nil {
			return el
		}
	}
	return nil
}

// FindByHTMLID searches all regions for an element with the original HTML id.
// Returns nil if not found.
func FindByHTMLID(som *Som, htmlID string) *Element {
	if som == nil {
		return nil
	}
	for i := range som.Regions {
		if el := findByHTMLIDInSlice(som.Regions[i].Elements, htmlID); el != nil {
			return el
		}
	}
	return nil
}

func findByHTMLIDInSlice(elements []Element, htmlID string) *Element {
	for i := range elements {
		if elements[i].HTMLID != nil && *elements[i].HTMLID == htmlID {
			return &elements[i]
		}
		if el := findByHTMLIDInSlice(elements[i].Children, htmlID); el != nil {
			return el
		}
		if elements[i].Shadow != nil {
			if el := findByHTMLIDInSlice(elements[i].Shadow.Elements, htmlID); el != nil {
				return el
			}
		}
	}
	return nil
}

// FindByTestID returns all elements with the compiled test-id attribute.
// Matching is case-insensitive and whitespace-normalized, like the native
// test-id selector. This searches nested elements and shadow roots and returns
// nil for a nil SOM.
func FindByTestID(som *Som, testID string) []Element {
	if som == nil {
		return nil
	}
	needle := normalizeQueryText(testID)
	if needle == "" {
		return nil
	}
	var result []Element
	for _, region := range som.Regions {
		collectByTestID(region.Elements, needle, &result)
	}
	return result
}

// FindByAccessKey returns all elements whose accesskey token list contains key.
// Matching ignores surrounding whitespace and letter case. HTML accesskey
// values may contain multiple space-separated shortcut tokens.
func FindByAccessKey(som *Som, key string) []Element {
	if som == nil {
		return nil
	}
	needle := strings.TrimSpace(key)
	if needle == "" {
		return nil
	}
	var result []Element
	for _, region := range som.Regions {
		collectByAccessKey(region.Elements, needle, &result)
	}
	return result
}

func collectByAccessKey(elements []Element, needle string, result *[]Element) {
	for _, element := range elements {
		if element.Attrs != nil && element.Attrs.AccessKey != nil && accessKeyContains(*element.Attrs.AccessKey, needle) {
			*result = append(*result, element)
		}
		collectByAccessKey(element.Children, needle, result)
		if element.Shadow != nil {
			collectByAccessKey(element.Shadow.Elements, needle, result)
		}
	}
}

func accessKeyContains(value, needle string) bool {
	for _, token := range strings.Fields(value) {
		if strings.EqualFold(token, needle) {
			return true
		}
	}
	return false
}

// FindByHref returns all elements whose href matches href. Matching trims
// surrounding whitespace and uses substring matching unless exact is true.
func FindByHref(som *Som, href string, exact ...bool) []Element {
	if som == nil {
		return nil
	}
	needle := strings.TrimSpace(href)
	if needle == "" {
		return nil
	}
	exactMatch := len(exact) > 0 && exact[0]
	var result []Element
	for _, region := range som.Regions {
		collectByHref(region.Elements, needle, exactMatch, &result)
	}
	return result
}

func collectByHref(elements []Element, needle string, exact bool, result *[]Element) {
	for _, element := range elements {
		if element.Attrs != nil && element.Attrs.Href != nil {
			candidate := strings.TrimSpace(*element.Attrs.Href)
			if (exact && candidate == needle) || (!exact && strings.Contains(candidate, needle)) {
				*result = append(*result, element)
			}
		}
		collectByHref(element.Children, needle, exact, result)
		if element.Shadow != nil {
			collectByHref(element.Shadow.Elements, needle, exact, result)
		}
	}
}

func collectByTestID(elements []Element, testID string, result *[]Element) {
	for _, element := range elements {
		if element.Attrs != nil && element.Attrs.TestID != nil && normalizeQueryText(*element.Attrs.TestID) == testID {
			*result = append(*result, element)
		}
		collectByTestID(element.Children, testID, result)
		if element.Shadow != nil {
			collectByTestID(element.Shadow.Elements, testID, result)
		}
	}
}

func findByIDInSlice(elements []Element, id string) *Element {
	for i := range elements {
		if elements[i].ID == id {
			return &elements[i]
		}
		if el := findByIDInSlice(elements[i].Children, id); el != nil {
			return el
		}
		if elements[i].Shadow != nil {
			if el := findByIDInSlice(elements[i].Shadow.Elements, id); el != nil {
				return el
			}
		}
	}
	return nil
}

// FindByTag returns all elements whose role matches the given tag.
// This searches element roles (e.g. "link", "button", "heading").
func FindByTag(som *Som, tag string) []Element {
	if som == nil {
		return nil
	}
	var result []Element
	query := normalizeRoleQuery(tag)
	tag = normalizeElementRoleAlias(tag)
	if currentToken := currentSelectorToken(query); currentToken != nil {
		for _, element := range FlatElements(som) {
			var current interface{}
			if element.Attrs != nil && element.Attrs.Aria != nil {
				current = element.Attrs.Aria.Current
			}
			if currentValueMatches(current, *currentToken) {
				result = append(result, element)
			}
		}
		return result
	}
	if sourceRole, ok := mediaTagAliases[tag]; ok {
		for _, element := range FlatElements(som) {
			if element.Attrs != nil && element.Attrs.SourceRole != nil && strings.EqualFold(*element.Attrs.SourceRole, sourceRole) {
				result = append(result, element)
			}
		}
		return result
	}
	if mediaGroupAliases[tag] {
		for _, element := range FlatElements(som) {
			if element.Role == "image" || (element.Attrs != nil && element.Attrs.SourceRole != nil && mediaSourceRoles[strings.ToLower(*element.Attrs.SourceRole)]) {
				result = append(result, element)
			}
		}
		return result
	}
	// Native <output> elements compile to the paragraph role while retaining
	// their source tag. Prefer that metadata when present, but keep matching
	// legacy SOMs that represented output as a generic group.
	if query == "output" || query == "outputs" {
		for _, element := range FlatElements(som) {
			if element.Role == "paragraph" && element.Attrs != nil &&
				element.Attrs.SourceTag != nil && strings.EqualFold(*element.Attrs.SourceTag, "output") {
				result = append(result, element)
			}
		}
		if len(result) > 0 {
			return result
		}
	}
	if sourceRole, ok := sourceSpecificGroupRole(query); ok {
		hasSourceMetadata := somContainsSourceRole(som, sourceRole)
		var legacyGroups []Element
		for _, element := range FlatElements(som) {
			matchesSourceRole := element.Attrs != nil && element.Attrs.SourceRole != nil && strings.EqualFold(*element.Attrs.SourceRole, sourceRole)
			// Canonical source roles can carry ordinary element metadata too;
			// only the absence of source_role distinguishes them from the
			// source-specific representation above.
			matchesCanonicalRole := strings.EqualFold(element.Role, sourceRole)
			matchesLegacyGroup := !hasSourceMetadata && element.Attrs == nil && element.Role == "group"
			if matchesSourceRole || matchesCanonicalRole {
				result = append(result, element)
			} else if matchesLegacyGroup {
				legacyGroups = append(legacyGroups, element)
			}
		}
		if len(result) == 0 {
			result = legacyGroups
		}
		return result
	}
	for _, r := range som.Regions {
		collectByRole(r.Elements, tag, &result)
	}
	return result
}

// FindByCurrent returns elements exposing a meaningful aria-current value.
// When token is non-empty, only the matching aria-current token is returned;
// use "false" to find explicitly present non-current values.
func FindByCurrent(som *Som, token string) []Element {
	token = strings.TrimSpace(token)
	if token == "" {
		return FindByTag(som, "current")
	}
	return FindByTag(som, "current:"+token)
}

// FindActionTargetsByCurrent returns compact action targets exposing an
// aria-current value. When token is non-empty, only the matching token is
// returned; use "false" to find explicitly present non-current values.
func FindActionTargetsByCurrent(som *Som, token string, enabledOnly ...bool) []ActionPlanItem {
	token = strings.TrimSpace(token)
	if token == "" {
		return FindActionTargetsByRole(som, "current", enabledOnly...)
	}
	return FindActionTargetsByRole(som, "current:"+token, enabledOnly...)
}

var mediaTagAliases = map[string]string{
	"audio":        "audio",
	"audios":       "audio",
	"audio_item":   "audio",
	"audioitem":    "audio",
	"audio_items":  "audio",
	"audioitems":   "audio",
	"canvas":       "canvas",
	"canvases":     "canvas",
	"canvas_item":  "canvas",
	"canvasitem":   "canvas",
	"canvas_items": "canvas",
	"canvasitems":  "canvas",
	"video":        "video",
	"videos":       "video",
	"video_item":   "video",
	"videoitem":    "video",
	"video_items":  "video",
	"videoitems":   "video",
}

var mediaGroupAliases = map[string]bool{
	"media":       true,
	"media_item":  true,
	"mediaitem":   true,
	"media_items": true,
	"mediaitems":  true,
}

var mediaSourceRoles = map[string]bool{
	"audio":  true,
	"video":  true,
	"canvas": true,
}

func sourceSpecificGroupRole(tag string) (string, bool) {
	switch tag {
	case "progress", "progressbar", "progress_bar", "progressbars":
		return "progressbar", true
	case "meter", "meters":
		return "meter", true
	default:
		return "", false
	}
}

func somContainsSourceRole(som *Som, sourceRole string) bool {
	for _, element := range FlatElements(som) {
		if element.Attrs != nil && element.Attrs.SourceRole != nil && strings.EqualFold(*element.Attrs.SourceRole, sourceRole) {
			return true
		}
	}
	return false
}

// normalizeElementRoleAlias keeps Go SDK role lookups aligned with the
// common HTML/ARIA aliases accepted by the native selector surface.
func normalizeElementRoleAlias(role string) string {
	role = normalizeRoleQuery(role)
	// Native HTML input types compile to the SOM text_input role. Keep
	// Go SDK queries aligned with the shared selector vocabulary.
	aliases := map[string]string{
		"a":                  "link",
		"anchor":             "link",
		"anchors":            "link",
		"alert":              "paragraph",
		"alerts":             "paragraph",
		"article":            "section",
		"articles":           "section",
		"content":            "section",
		"contents":           "section",
		"region":             "section",
		"regions":            "section",
		"content_region":     "section",
		"content_regions":    "section",
		"button":             "button",
		"buttons":            "button",
		"checkboxes":         "checkbox",
		"check_box":          "checkbox",
		"check_boxes":        "checkbox",
		"combobox":           "select",
		"comboboxes":         "select",
		"combo_box":          "select",
		"combo_boxes":        "select",
		"dl":                 "list",
		"definition_list":    "list",
		"definition_lists":   "list",
		"data_table":         "table",
		"data_tables":        "table",
		"data_grid":          "table",
		"data_grids":         "table",
		"div":                "group",
		"details":            "details",
		"fieldset":           "group",
		"fieldsets":          "group",
		"figure":             "group",
		"figures":            "group",
		"grid":               "table",
		"grids":              "table",
		"headings":           "heading",
		"hr":                 "separator",
		"img":                "image",
		"images":             "image",
		"input":              "text_input",
		"inputs":             "text_input",
		"text":               "text_input",
		"email":              "text_input",
		"number":             "text_input",
		"password":           "text_input",
		"tel":                "text_input",
		"url":                "text_input",
		"date":               "text_input",
		"datetime":           "text_input",
		"datetime_local":     "text_input",
		"date_time":          "text_input",
		"date_time_local":    "text_input",
		"month":              "text_input",
		"time":               "text_input",
		"week":               "text_input",
		"color":              "text_input",
		"hidden":             "text_input",
		"file":               "text_input",
		"links":              "link",
		"hyperlink":          "link",
		"hyperlinks":         "link",
		"list_box":           "select",
		"list_boxes":         "select",
		"listbox":            "select",
		"listboxes":          "select",
		"lists":              "list",
		"menu":               "list",
		"menu_item":          "button",
		"menuitem":           "button",
		"menuitemcheckbox":   "checkbox",
		"menuitem_checkbox":  "checkbox",
		"menu_item_checkbox": "checkbox",
		"menuitemradio":      "radio",
		"menuitem_radio":     "radio",
		"menu_item_radio":    "radio",
		"ol":                 "list",
		"option":             "button",
		"options":            "button",
		"ordered_list":       "list",
		"p":                  "paragraph",
		"blockquote":         "paragraph",
		"blockquotes":        "paragraph",
		"quote":              "paragraph",
		"quotes":             "paragraph",
		"abbr":               "paragraph",
		"address":            "paragraph",
		"cite":               "paragraph",
		"code":               "paragraph",
		"dfn":                "paragraph",
		"figcaption":         "paragraph",
		"kbd":                "paragraph",
		"math":               "paragraph",
		"pre":                "paragraph",
		"q":                  "paragraph",
		"ruby":               "paragraph",
		"samp":               "paragraph",
		"small":              "paragraph",
		"var":                "paragraph",
		"s":                  "paragraph",
		"ins":                "paragraph",
		"del":                "paragraph",
		"mark":               "paragraph",
		"subscript":          "paragraph",
		"superscript":        "paragraph",
		"deletion":           "paragraph",
		"insertion":          "paragraph",
		"suggestion":         "paragraph",
		"definition":         "paragraph",
		"definitions":        "paragraph",
		"term":               "paragraph",
		"terms":              "paragraph",
		"emphasis":           "paragraph",
		"emphases":           "paragraph",
		"strong":             "paragraph",
		"strongs":            "paragraph",
		"paragraphs":         "paragraph",
		"progress":           "group",
		"progress_bar":       "group",
		"progressbar":        "group",
		"progressbars":       "group",
		"meter":              "group",
		"meters":             "group",
		"output":             "group",
		"outputs":            "group",
		"query":              "text_input",
		"queries":            "text_input",
		"query_box":          "text_input",
		"query_boxes":        "text_input",
		"querybox":           "text_input",
		"queryboxes":         "text_input",
		"query_control":      "text_input",
		"query_controls":     "text_input",
		"query_field":        "text_input",
		"query_fields":       "text_input",
		"query_input":        "text_input",
		"query_inputs":       "text_input",
		"radio_buttons":      "radio",
		"radio_button":       "radio",
		"radios":             "radio",
		"radiobutton":        "radio",
		"radiobuttons":       "radio",
		"range":              "text_input",
		"radiogroup":         "group",
		"radiogroups":        "group",
		"search":             "text_input",
		"search_box":         "text_input",
		"search_boxes":       "text_input",
		"search_control":     "text_input",
		"search_controls":    "text_input",
		"search_field":       "text_input",
		"search_fields":      "text_input",
		"search_input":       "text_input",
		"search_inputs":      "text_input",
		"searchbox":          "text_input",
		"searchboxes":        "text_input",
		"sections":           "section",
		"separator":          "separator",
		"separators":         "separator",
		"status":             "paragraph",
		"statuses":           "paragraph",
		"selects":            "select",
		"slider":             "text_input",
		"sliders":            "text_input",
		"spin_button":        "text_input",
		"spin_buttons":       "text_input",
		"spinbutton":         "text_input",
		"spinbuttons":        "text_input",
		"summary":            "details",
		"detail":             "details",
		"summaries":          "details",
		"switch":             "checkbox",
		"switches":           "checkbox",
		"tab":                "button",
		"tabs":               "button",
		"tables":             "table",
		"table_grid":         "table",
		"table_grids":        "table",
		"textarea":           "textarea",
		"textareas":          "textarea",
		"text_area":          "textarea",
		"text_areas":         "textarea",
		"text_box":           "text_input",
		"text_boxes":         "text_input",
		"textboxes":          "text_input",
		"text_field":         "text_input",
		"text_fields":        "text_input",
		"text_inputs":        "text_input",
		"textbox":            "text_input",
		"tree_item":          "button",
		"treeitem":           "button",
		"tree_items":         "button",
		"treeitems":          "button",
		"tree_grid":          "table",
		"tree_grids":         "table",
		"treegrid":           "table",
		"treegrids":          "table",
		"tooltip":            "paragraph",
		"tooltips":           "paragraph",
		"ul":                 "list",
		"unordered_list":     "list",
		"groups":             "group",
		"iframes":            "iframe",
	}
	for alias, canonical := range map[string]string{
		"menu_items":           "button",
		"menuitems":            "button",
		"menuitemcheckboxes":   "checkbox",
		"menuitem_checkboxes":  "checkbox",
		"menu_item_checkboxes": "checkbox",
		"menuitemradios":       "radio",
		"menuitem_radios":      "radio",
		"menu_item_radios":     "radio",
	} {
		aliases[alias] = canonical
	}
	if canonical, ok := aliases[role]; ok {
		return canonical
	}
	return role
}

func normalizeRoleQuery(value string) string {
	value = strings.TrimSpace(strings.ToLower(value))
	if len(value) >= 2 && ((value[0] == '"' && value[len(value)-1] == '"') ||
		(value[0] == '\'' && value[len(value)-1] == '\'') ||
		(value[0] == '`' && value[len(value)-1] == '`')) {
		value = strings.TrimSpace(value[1 : len(value)-1])
	}
	for _, prefix := range []string{"selector", "role"} {
		if !strings.HasPrefix(value, prefix) {
			continue
		}
		rest := strings.TrimSpace(value[len(prefix):])
		if strings.HasPrefix(rest, ":") || strings.HasPrefix(rest, "=") {
			value = strings.TrimSpace(rest[1:])
			if len(value) >= 2 && ((value[0] == '"' && value[len(value)-1] == '"') ||
				(value[0] == '\'' && value[len(value)-1] == '\'') ||
				(value[0] == '`' && value[len(value)-1] == '`')) {
				value = strings.TrimSpace(value[1 : len(value)-1])
			}
		} else if rest != "" {
			// Accept the human-friendly "role button" form alongside the
			// selector-compatible role= and role: prefixes.
			value = rest
		}
		break
	}
	return strings.Join(strings.Fields(strings.ReplaceAll(value, "-", " ")), "_")
}

// currentSelectorToken returns an exact aria-current token, or an empty
// token for aliases that match any meaningful current value.
func currentSelectorToken(value string) *string {
	normalized := normalizeRoleQuery(value)
	// normalizeRoleQuery turns whitespace around a selector separator into
	// underscores (for example, "current : page" becomes
	// "current_:_page"). Remove those boundary underscores so the spaced
	// forms remain equivalent to current:page and current=page.
	for _, replacement := range []struct {
		old string
		new string
	}{
		{"_:", ":"},
		{":_", ":"},
		{"_=", "="},
		{"=_", "="},
	} {
		normalized = strings.ReplaceAll(normalized, replacement.old, replacement.new)
	}
	if normalized == "current" || normalized == "current_item" ||
		normalized == "current_items" || normalized == "aria_current" {
		token := ""
		return &token
	}
	for _, prefix := range []string{"current:", "current=", "aria_current:", "aria_current="} {
		if strings.HasPrefix(normalized, prefix) {
			token := strings.TrimSpace(normalized[len(prefix):])
			return &token
		}
	}
	return nil
}

func currentValueMatches(current interface{}, token string) bool {
	if token == "" {
		return isCurrentValue(current)
	}
	// An explicit false selector should match a present, non-current value,
	// not elements that do not expose aria-current at all.
	if current == nil {
		return false
	}
	if token == "true" || token == "false" {
		return isCurrentValue(current) == (token == "true")
	}
	value, ok := current.(string)
	return ok && strings.EqualFold(strings.TrimSpace(value), token)
}

func isCurrentValue(current interface{}) bool {
	switch value := current.(type) {
	case bool:
		return value
	case string:
		value = strings.TrimSpace(value)
		return value != "" && !strings.EqualFold(value, "false")
	default:
		return false
	}
}

func collectByRole(elements []Element, role string, result *[]Element) {
	for _, el := range elements {
		if strings.EqualFold(strings.TrimSpace(el.Role), role) {
			*result = append(*result, el)
		}
		collectByRole(el.Children, role, result)
		if el.Shadow != nil {
			collectByRole(el.Shadow.Elements, role, result)
		}
	}
}

// FindInteractive returns all elements that have at least one action.
func FindInteractive(som *Som) []Element {
	if som == nil {
		return nil
	}
	var result []Element
	for _, r := range som.Regions {
		collectInteractive(r.Elements, &result)
	}
	return result
}

func collectInteractive(elements []Element, result *[]Element) {
	for _, el := range elements {
		if len(el.Actions) > 0 {
			*result = append(*result, el)
		}
		collectInteractive(el.Children, result)
		if el.Shadow != nil {
			collectInteractive(el.Shadow.Elements, result)
		}
	}
}

// FindByText returns all elements whose text contains the given whitespace-
// normalized substring
// (case-insensitive). User-facing metadata such as labels, alt text,
// placeholders, titles, values, descriptions, and ARIA value text is searched
// alongside ARIA error messages and keyboard shortcuts, compiled list-item
// copy, select options, and table content because those values can be the only
// authored text available for an element.
func FindByText(som *Som, text string) []Element {
	if som == nil || text == "" {
		return nil
	}
	lower := normalizeQueryText(text)
	if lower == "" {
		return nil
	}
	var result []Element
	for _, r := range som.Regions {
		collectByText(r.Elements, lower, &result)
	}
	return result
}

// FindByLabel returns all elements whose accessible label matches label.
// Matching is case-insensitive and uses substring matching.
func FindByLabel(som *Som, label string, exact ...bool) []Element {
	if som == nil {
		return nil
	}
	needle := normalizeQueryText(label)
	if needle == "" {
		return nil
	}
	exactMatch := len(exact) > 0 && exact[0]
	var result []Element
	for _, r := range som.Regions {
		collectByLabel(r.Elements, needle, exactMatch, &result)
	}
	return result
}

// FindByPlaceholder returns all elements whose placeholder text matches
// placeholder. Matching is case-insensitive and uses substring matching
// unless exact is true. ARIA placeholder text is included as a fallback.
func FindByPlaceholder(som *Som, placeholder string, exact ...bool) []Element {
	if som == nil {
		return nil
	}
	needle := normalizeQueryText(placeholder)
	if needle == "" {
		return nil
	}
	exactMatch := len(exact) > 0 && exact[0]
	var result []Element
	for _, r := range som.Regions {
		collectByPlaceholder(r.Elements, needle, exactMatch, &result)
	}
	return result
}

// FindByTitle returns all elements whose title text matches title. Matching
// is case-insensitive and uses substring matching unless exact is true.
func FindByTitle(som *Som, title string, exact ...bool) []Element {
	if som == nil {
		return nil
	}
	needle := normalizeQueryText(title)
	if needle == "" {
		return nil
	}
	exactMatch := len(exact) > 0 && exact[0]
	var result []Element
	for _, r := range som.Regions {
		collectByTitle(r.Elements, needle, exactMatch, &result)
	}
	return result
}

func collectByTitle(elements []Element, needle string, exact bool, result *[]Element) {
	for _, el := range elements {
		if el.Attrs != nil && el.Attrs.Title != nil {
			candidate := normalizeQueryText(*el.Attrs.Title)
			if (exact && candidate == needle) || (!exact && strings.Contains(candidate, needle)) {
				*result = append(*result, el)
			}
		}
		collectByTitle(el.Children, needle, exact, result)
		if el.Shadow != nil {
			collectByTitle(el.Shadow.Elements, needle, exact, result)
		}
	}
}

func collectByPlaceholder(elements []Element, needle string, exact bool, result *[]Element) {
	for _, el := range elements {
		if el.Attrs != nil {
			matches := func(value *string) bool {
				if value == nil {
					return false
				}
				candidate := normalizeQueryText(*value)
				return (exact && candidate == needle) || (!exact && strings.Contains(candidate, needle))
			}
			if matches(el.Attrs.Placeholder) ||
				(el.Attrs.Aria != nil && matches(el.Attrs.Aria.Placeholder)) {
				*result = append(*result, el)
			}
		}
		collectByPlaceholder(el.Children, needle, exact, result)
		if el.Shadow != nil {
			collectByPlaceholder(el.Shadow.Elements, needle, exact, result)
		}
	}
}

func collectByLabel(elements []Element, lowerLabel string, exact bool, result *[]Element) {
	for _, el := range elements {
		if elementMatchesLabel(el, lowerLabel, exact) {
			*result = append(*result, el)
		}
		collectByLabel(el.Children, lowerLabel, exact, result)
		if el.Shadow != nil {
			collectByLabel(el.Shadow.Elements, lowerLabel, exact, result)
		}
	}
}

// elementMatchesLabel checks the compiled accessible label and the attributes
// that can supply a label when the page has no explicit accessible name.
func elementMatchesLabel(el Element, lowerLabel string, exact bool) bool {
	matches := func(value *string) bool {
		if value == nil {
			return false
		}
		candidate := normalizeQueryText(*value)
		return (exact && candidate == lowerLabel) || (!exact && strings.Contains(candidate, lowerLabel))
	}

	if matches(el.Label) {
		return true
	}
	if len(el.Actions) > 0 && matches(el.Text) {
		return true
	}
	if el.Attrs == nil {
		return false
	}
	if matches(el.Attrs.Title) ||
		matches(el.Attrs.Placeholder) ||
		matches(el.Attrs.Alt) {
		return true
	}
	return el.Attrs.Aria != nil && (matches(el.Attrs.Aria.Label) ||
		matches(el.Attrs.Aria.BrailleLabel) ||
		matches(el.Attrs.Aria.LabelledBy) ||
		matches(el.Attrs.Aria.Description) ||
		matches(el.Attrs.Aria.DescribedBy) ||
		matches(el.Attrs.Aria.ValueText) ||
		matches(el.Attrs.Aria.RoleDescription))
}

func normalizeQueryText(value string) string {
	value = strings.NewReplacer("\u200b", " ", "\u2060", " ", "\ufeff", " ").Replace(value)
	return strings.ToLower(strings.Join(strings.Fields(value), " "))
}

func collectByText(elements []Element, lowerText string, result *[]Element) {
	for _, el := range elements {
		if elementMatchesText(el, lowerText) {
			*result = append(*result, el)
		}
		collectByText(el.Children, lowerText, result)
		if el.Shadow != nil {
			collectByText(el.Shadow.Elements, lowerText, result)
		}
	}
}

func elementMatchesText(el Element, lowerText string) bool {
	matches := func(value *string) bool {
		return value != nil && strings.Contains(normalizeQueryText(*value), lowerText)
	}
	matchValue := func(value string) bool {
		return strings.Contains(normalizeQueryText(value), lowerText)
	}

	if matches(el.Text) {
		return true
	}
	if matches(el.Label) {
		return true
	}
	if el.Attrs != nil {
		for _, value := range []*string{
			el.Attrs.Alt,
			el.Attrs.Placeholder,
			el.Attrs.Title,
			el.Attrs.Value,
			el.Attrs.Description,
			el.Attrs.SectionLabel,
			el.Attrs.Legend,
			el.Attrs.Summary,
		} {
			if matches(value) {
				return true
			}
		}
		if aria := el.Attrs.Aria; aria != nil {
			for _, value := range []*string{
				aria.Label,
				aria.BrailleLabel,
				aria.LabelledBy,
				aria.Placeholder,
				aria.ValueText,
				aria.Description,
				aria.DescribedBy,
				aria.ErrorMessage,
				aria.KeyShortcuts,
				aria.RoleDescription,
			} {
				if matches(value) {
					return true
				}
			}
		}
		for _, item := range el.Attrs.Items {
			if matchValue(item.Text) {
				return true
			}
		}
		if matches(el.Attrs.Caption) {
			return true
		}
		for _, option := range el.Attrs.Options {
			if matchValue(option.Text) {
				return true
			}
		}
		for _, header := range el.Attrs.Headers {
			if matchValue(header) {
				return true
			}
		}
		for _, row := range el.Attrs.Rows {
			for _, cell := range row {
				if matchValue(cell) {
					return true
				}
			}
		}
	}
	return false
}

// FindByAction returns all elements that expose a specific action.
func FindByAction(som *Som, action string) []Element {
	if som == nil {
		return nil
	}
	action = normalizeActionQuery(action)
	var result []Element
	for _, el := range FlatElements(som) {
		if containsNormalizedString(el.Actions, action, normalizeActionQuery) {
			result = append(result, el)
		}
	}
	return result
}

// FindByHint returns all elements tagged with a specific semantic hint.
func FindByHint(som *Som, hint string) []Element {
	if som == nil {
		return nil
	}
	hint = normalizeQueryText(hint)
	if hint == "" {
		return nil
	}
	var result []Element
	for _, el := range FlatElements(som) {
		if containsNormalizedString(el.Hints, hint, normalizeQueryText) {
			result = append(result, el)
		}
	}
	return result
}

func containsNormalizedString(values []string, target string, normalize func(string) string) bool {
	for _, value := range values {
		if normalize(value) == target {
			return true
		}
	}
	return false
}

// FlatElements returns all elements from all regions flattened into a single slice,
// including nested children and shadow-root elements via depth-first traversal.
func FlatElements(som *Som) []Element {
	if som == nil {
		return nil
	}
	var result []Element
	for _, r := range som.Regions {
		flattenElements(r.Elements, &result)
	}
	return result
}

func flattenElements(elements []Element, result *[]Element) {
	for _, el := range elements {
		*result = append(*result, el)
		flattenElements(el.Children, result)
		if el.Shadow != nil {
			flattenElements(el.Shadow.Elements, result)
		}
	}
}

// ActionPlanItem is a compact action target for agent planning.
type ActionPlanItem struct {
	ID                string      `json:"id"`
	CacheKey          string      `json:"cache_key"`
	Role              string      `json:"role"`
	Actions           []string    `json:"actions"`
	Enabled           bool        `json:"enabled"`
	Label             *string     `json:"label,omitempty"`
	HTMLID            *string     `json:"html_id,omitempty"`
	Href              *string     `json:"href,omitempty"`
	Target            *string     `json:"target,omitempty"`
	Rel               *string     `json:"rel,omitempty"`
	HrefLang          *string     `json:"hreflang,omitempty"`
	Type              *string     `json:"type,omitempty"`
	ReferrerPolicy    *string     `json:"referrerpolicy,omitempty"`
	Download          interface{} `json:"download,omitempty"`
	Name              *string     `json:"name,omitempty"`
	Accept            *string     `json:"accept,omitempty"`
	Capture           interface{} `json:"capture,omitempty"`
	Multiple          *bool       `json:"multiple,omitempty"`
	SelectedValues    []string    `json:"selected_values,omitempty"`
	Size              interface{} `json:"size,omitempty"`
	Autocomplete      *string     `json:"autocomplete,omitempty"`
	InputMode         *string     `json:"inputmode,omitempty"`
	EnterKeyHint      *string     `json:"enterkeyhint,omitempty"`
	AutoCapitalize    *string     `json:"autocapitalize,omitempty"`
	DirName           *string     `json:"dirname,omitempty"`
	Form              *string     `json:"form,omitempty"`
	FormAction        *string     `json:"form_action,omitempty"`
	FormMethod        *string     `json:"form_method,omitempty"`
	FormTarget        *string     `json:"form_target,omitempty"`
	FormEnctype       *string     `json:"form_enctype,omitempty"`
	FormNoValidate    *bool       `json:"form_novalidate,omitempty"`
	FormAcceptCharset *string     `json:"form_accept_charset,omitempty"`
	FormAutocomplete  *string     `json:"form_autocomplete,omitempty"`
	List              *string     `json:"list,omitempty"`
	PopoverTarget     *string     `json:"popovertarget,omitempty"`
	PopoverAction     *string     `json:"popovertargetaction,omitempty"`
	CommandFor        *string     `json:"commandfor,omitempty"`
	Command           *string     `json:"command,omitempty"`
	Popover           *string     `json:"popover,omitempty"`
	ButtonType        *string     `json:"button_type,omitempty"`
	SubmitFormAction  *string     `json:"formaction,omitempty"`
	SubmitFormMethod  *string     `json:"formmethod,omitempty"`
	SubmitFormEnctype *string     `json:"formenctype,omitempty"`
	SubmitFormTarget  *string     `json:"formtarget,omitempty"`
	SubmitNoValidate  *bool       `json:"formnovalidate,omitempty"`
	AccessKey         *string     `json:"accesskey,omitempty"`
	Title             *string     `json:"title,omitempty"`
	Alt               *string     `json:"alt,omitempty"`
	SourceRole        *string     `json:"source_role,omitempty"`
	TestID            *string     `json:"test_id,omitempty"`
	Spellcheck        interface{} `json:"spellcheck,omitempty"`
	Draggable         interface{} `json:"draggable,omitempty"`
	InputType         *string     `json:"input_type,omitempty"`
	Value             *string     `json:"value,omitempty"`
	Placeholder       *string     `json:"placeholder,omitempty"`
	MinLength         interface{} `json:"minlength,omitempty"`
	MaxLength         interface{} `json:"maxlength,omitempty"`
	Min               interface{} `json:"min,omitempty"`
	Max               interface{} `json:"max,omitempty"`
	Step              interface{} `json:"step,omitempty"`
	Pattern           *string     `json:"pattern,omitempty"`
	Description       *string     `json:"description,omitempty"`
	Checked           interface{} `json:"checked,omitempty"`
	Expanded          *bool       `json:"expanded,omitempty"`
	Pressed           *bool       `json:"pressed,omitempty"`
	Selected          *bool       `json:"selected,omitempty"`
	Multiline         *bool       `json:"multiline,omitempty"`
	MultiSelectable   *bool       `json:"multiselectable,omitempty"`
	Current           interface{} `json:"current,omitempty"`
	Controls          *string     `json:"controls,omitempty"`
	HasPopup          interface{} `json:"haspopup,omitempty"`
	Invalid           interface{} `json:"invalid,omitempty"`
	AriaPlaceholder   *string     `json:"aria_placeholder,omitempty"`
	AriaAutocomplete  *string     `json:"aria_autocomplete,omitempty"`
	AriaLabel         *string     `json:"aria_label,omitempty"`
	AriaBrailleLabel  *string     `json:"aria_braillelabel,omitempty"`
	AriaDescription   *string     `json:"aria_description,omitempty"`
	LabelledBy        *string     `json:"labelledby,omitempty"`
	DescribedBy       *string     `json:"describedby,omitempty"`
	ActiveDescendant  *string     `json:"active_descendant,omitempty"`
	ErrorMessage      *string     `json:"errormessage,omitempty"`
	KeyShortcuts      *string     `json:"keyshortcuts,omitempty"`
	RoleDescription   *string     `json:"roledescription,omitempty"`
	Busy              *bool       `json:"busy,omitempty"`
	Live              *string     `json:"live,omitempty"`
	Atomic            *bool       `json:"atomic,omitempty"`
	Relevant          *string     `json:"relevant,omitempty"`
	Owns              *string     `json:"owns,omitempty"`
	FlowTo            *string     `json:"flowto,omitempty"`
	Details           *string     `json:"details,omitempty"`
	Orientation       *string     `json:"orientation,omitempty"`
	Sort              *string     `json:"sort,omitempty"`
	Level             *string     `json:"level,omitempty"`
	PosInSet          *string     `json:"posinset,omitempty"`
	SetSize           *string     `json:"setsize,omitempty"`
	Grabbed           *bool       `json:"grabbed,omitempty"`
	DropEffect        *string     `json:"dropeffect,omitempty"`
	ValueMin          *string     `json:"valuemin,omitempty"`
	ValueMax          *string     `json:"valuemax,omitempty"`
	ValueNow          *string     `json:"valuenow,omitempty"`
	ValueText         *string     `json:"valuetext,omitempty"`
	Required          *bool       `json:"required,omitempty"`
	Readonly          *bool       `json:"readonly,omitempty"`
	Disabled          *bool       `json:"disabled,omitempty"`
	AriaDisabled      *bool       `json:"aria_disabled,omitempty"`
	Inert             *bool       `json:"inert,omitempty"`
	BlockedReason     *string     `json:"blocked_reason,omitempty"`
	Group             *string     `json:"group,omitempty"`
}

// ActionPlanIndex groups compact action targets for replay lookups and planning.
type ActionPlanIndex struct {
	ByID        map[string]ActionPlanItem   `json:"by_id"`
	ByCacheKey  map[string]ActionPlanItem   `json:"by_cache_key"`
	ByHTMLID    map[string]ActionPlanItem   `json:"by_html_id"`
	ByTestID    map[string]ActionPlanItem   `json:"by_test_id"`
	ByAccessKey map[string]ActionPlanItem   `json:"by_accesskey"`
	ByHref      map[string]ActionPlanItem   `json:"by_href"`
	ByLabel     map[string]ActionPlanItem   `json:"by_label"`
	ByRole      map[string][]ActionPlanItem `json:"by_role"`
	ByAction    map[string][]ActionPlanItem `json:"by_action"`
}

func compactString(value *string) interface{} {
	if value != nil && *value != "" {
		return *value
	}
	return nil
}

func actionPlanLabel(el Element) *string {
	candidates := []*string{el.Label, el.Text}
	if el.Attrs != nil {
		var ariaLabel *string
		var ariaBrailleLabel *string
		var ariaDescription *string
		var ariaValueText *string
		var ariaRoleDescription *string
		if el.Attrs.Aria != nil {
			ariaLabel = el.Attrs.Aria.Label
			ariaBrailleLabel = el.Attrs.Aria.BrailleLabel
			ariaDescription = el.Attrs.Aria.Description
			ariaValueText = el.Attrs.Aria.ValueText
			ariaRoleDescription = el.Attrs.Aria.RoleDescription
		}
		candidates = append(candidates, ariaLabel, ariaBrailleLabel, ariaDescription, ariaValueText, ariaRoleDescription, el.Attrs.Title, el.Attrs.Placeholder, el.Attrs.Alt)
	}
	for _, candidate := range candidates {
		if candidate != nil && normalizeQueryText(*candidate) != "" {
			return candidate
		}
	}
	return nil
}

func actionPlanCacheParts(item ActionPlanItem) []interface{} {
	actions := append([]string(nil), item.Actions...)
	sort.Strings(actions)
	actionList := strings.Join(actions, ",")
	var actionValue interface{}
	if actionList != "" {
		actionValue = actionList
	}
	return []interface{}{
		item.ID,
		item.Role,
		compactString(item.Label),
		actionValue,
		compactString(item.Name),
		compactString(item.Href),
		compactString(item.InputType),
		compactString(item.Group),
		compactString(item.Placeholder),
	}
}

// GetActionPlanCacheKey returns a deterministic key for caching or comparing an action target.
func GetActionPlanCacheKey(item ActionPlanItem) string {
	encoded, err := json.Marshal(actionPlanCacheParts(item))
	if err != nil {
		return "plasmate-action:v1:00000000"
	}
	hash := fnv.New32a()
	_, _ = hash.Write(encoded)
	return fmt.Sprintf("plasmate-action:v1:%08x", hash.Sum32())
}

// GetActionPlan returns compact action targets for agent planning.
func GetActionPlan(som *Som) []ActionPlanItem {
	items := []ActionPlanItem{}
	if som == nil {
		return items
	}
	formContextByID := map[string]Region{}
	for _, region := range som.Regions {
		for _, el := range flattenRegionElements(region.Elements) {
			if len(el.Actions) > 0 {
				formContextByID[el.ID] = region
			}
		}
	}
	for _, el := range FindInteractive(som) {
		item := ActionPlanItem{
			ID:      el.ID,
			Role:    strings.TrimSpace(el.Role),
			Actions: append([]string(nil), el.Actions...),
			Enabled: true,
		}
		item.Label = actionPlanLabel(el)
		item.HTMLID = el.HTMLID
		if el.Attrs != nil {
			item.Href = el.Attrs.Href
			item.Target = el.Attrs.Target
			item.Rel = el.Attrs.Rel
			item.HrefLang = el.Attrs.HrefLang
			item.Type = el.Attrs.Type
			item.ReferrerPolicy = el.Attrs.ReferrerPolicy
			item.Download = el.Attrs.Download
			item.Name = el.Attrs.Name
			item.Accept = el.Attrs.Accept
			item.Capture = el.Attrs.Capture
			item.Multiple = el.Attrs.Multiple
			item.SelectedValues = el.Attrs.SelectedValues
			item.Size = el.Attrs.Size
			item.Autocomplete = el.Attrs.Autocomplete
			item.InputMode = el.Attrs.InputMode
			item.EnterKeyHint = el.Attrs.EnterKeyHint
			item.AutoCapitalize = el.Attrs.AutoCapitalize
			item.DirName = el.Attrs.DirName
			item.Form = el.Attrs.Form
			item.List = el.Attrs.List
			item.PopoverTarget = el.Attrs.PopoverTarget
			item.PopoverAction = el.Attrs.PopoverAction
			item.CommandFor = el.Attrs.CommandFor
			item.Command = el.Attrs.Command
			item.Popover = el.Attrs.Popover
			item.ButtonType = el.Attrs.ButtonType
			item.SubmitFormAction = el.Attrs.FormAction
			item.SubmitFormMethod = el.Attrs.FormMethod
			item.SubmitFormEnctype = el.Attrs.FormEnctype
			item.SubmitFormTarget = el.Attrs.FormTarget
			item.SubmitNoValidate = el.Attrs.FormNoValidate
			item.AccessKey = el.Attrs.AccessKey
			item.Title = el.Attrs.Title
			item.Alt = el.Attrs.Alt
			item.SourceRole = el.Attrs.SourceRole
			item.TestID = el.Attrs.TestID
			item.Spellcheck = el.Attrs.Spellcheck
			item.Draggable = el.Attrs.Draggable
			item.InputType = el.Attrs.InputType
			if el.Attrs.Level != nil {
				level := strconv.Itoa(*el.Attrs.Level)
				item.Level = &level
			}
			item.Value = el.Attrs.Value
			item.Placeholder = el.Attrs.Placeholder
			item.MinLength = el.Attrs.MinLength
			item.MaxLength = el.Attrs.MaxLength
			item.Min = el.Attrs.Min
			item.Max = el.Attrs.Max
			item.Step = el.Attrs.Step
			item.Pattern = el.Attrs.Pattern
			item.Description = el.Attrs.Description
			if el.Attrs.Checked != nil {
				item.Checked = *el.Attrs.Checked
			} else if el.Attrs.Aria != nil && el.Attrs.Aria.Checked != nil {
				item.Checked = el.Attrs.Aria.Checked
			}
			if el.Attrs.Aria != nil {
				item.Expanded = el.Attrs.Aria.Expanded
				if item.Readonly == nil {
					item.Readonly = el.Attrs.Aria.Readonly
				}
				item.Pressed = el.Attrs.Aria.Pressed
				item.Selected = el.Attrs.Aria.Selected
				item.Current = el.Attrs.Aria.Current
				item.Controls = el.Attrs.Aria.Controls
				item.HasPopup = el.Attrs.Aria.HasPopup
				item.Invalid = el.Attrs.Aria.Invalid
				item.AriaPlaceholder = el.Attrs.Aria.Placeholder
				item.AriaAutocomplete = el.Attrs.Aria.Autocomplete
				item.AriaLabel = el.Attrs.Aria.Label
				item.AriaBrailleLabel = el.Attrs.Aria.BrailleLabel
				item.AriaDescription = el.Attrs.Aria.Description
				item.LabelledBy = el.Attrs.Aria.LabelledBy
				item.DescribedBy = el.Attrs.Aria.DescribedBy
				item.ActiveDescendant = el.Attrs.Aria.ActiveDescendant
				item.ErrorMessage = el.Attrs.Aria.ErrorMessage
				item.KeyShortcuts = el.Attrs.Aria.KeyShortcuts
				item.RoleDescription = el.Attrs.Aria.RoleDescription
				item.Busy = el.Attrs.Aria.Busy
				item.Live = el.Attrs.Aria.Live
				item.Atomic = el.Attrs.Aria.Atomic
				item.Relevant = el.Attrs.Aria.Relevant
				item.Owns = el.Attrs.Aria.Owns
				item.FlowTo = el.Attrs.Aria.FlowTo
				item.Details = el.Attrs.Aria.Details
				item.Multiline = el.Attrs.Aria.Multiline
				item.MultiSelectable = el.Attrs.Aria.MultiSelectable
				item.Orientation = el.Attrs.Aria.Orientation
				item.Sort = el.Attrs.Aria.Sort
				item.Level = el.Attrs.Aria.Level
				item.PosInSet = el.Attrs.Aria.PosInSet
				item.SetSize = el.Attrs.Aria.SetSize
				item.Grabbed = el.Attrs.Aria.Grabbed
				item.DropEffect = el.Attrs.Aria.DropEffect
				item.ValueMin = el.Attrs.Aria.ValueMin
				item.ValueMax = el.Attrs.Aria.ValueMax
				item.ValueNow = el.Attrs.Aria.ValueNow
				item.ValueText = el.Attrs.Aria.ValueText
			}
			item.Required = el.Attrs.Required
			if el.Attrs.Readonly != nil {
				item.Readonly = el.Attrs.Readonly
			}
			item.Disabled = el.Attrs.Disabled
			if el.Attrs.Disabled != nil && *el.Attrs.Disabled {
				item.Enabled = false
				reason := "disabled"
				item.BlockedReason = &reason
			}
			if item.Enabled && el.Attrs.Aria != nil && el.Attrs.Aria.Disabled != nil && *el.Attrs.Aria.Disabled {
				item.Disabled = el.Attrs.Aria.Disabled
				item.Enabled = false
				reason := "disabled"
				item.BlockedReason = &reason
			}
			item.AriaDisabled = el.Attrs.AriaDisabled
			if item.Enabled && el.Attrs.AriaDisabled != nil && *el.Attrs.AriaDisabled {
				item.Enabled = false
				reason := "aria-disabled"
				item.BlockedReason = &reason
			}
			item.Inert = el.Attrs.Inert
			if el.Attrs.Inert != nil && *el.Attrs.Inert {
				item.Enabled = false
				reason := "inert"
				item.BlockedReason = &reason
			} else if item.Enabled && item.Readonly != nil && *item.Readonly {
				item.Enabled = false
				reason := "readonly"
				item.BlockedReason = &reason
			}
			item.Group = el.Attrs.Group
		}
		if region, ok := formContextByID[el.ID]; ok {
			copyFormContext(&item, region)
		}
		item.CacheKey = GetActionPlanCacheKey(item)
		items = append(items, item)
	}
	return items
}

// EnabledActionPlan returns compact action targets that are currently safe to offer.
func EnabledActionPlan(som *Som) []ActionPlanItem {
	var result []ActionPlanItem
	for _, item := range GetActionPlan(som) {
		if item.Enabled {
			result = append(result, item)
		}
	}
	return result
}

// GetActionPlanIndex returns action targets indexed by replay ids and grouped by role/action.
func GetActionPlanIndex(som *Som, enabledOnly ...bool) ActionPlanIndex {
	plan := GetActionPlan(som)
	if len(enabledOnly) > 0 && enabledOnly[0] {
		plan = EnabledActionPlan(som)
	}
	index := ActionPlanIndex{
		ByID:        map[string]ActionPlanItem{},
		ByCacheKey:  map[string]ActionPlanItem{},
		ByHTMLID:    map[string]ActionPlanItem{},
		ByTestID:    map[string]ActionPlanItem{},
		ByAccessKey: map[string]ActionPlanItem{},
		ByHref:      map[string]ActionPlanItem{},
		ByLabel:     map[string]ActionPlanItem{},
		ByRole:      map[string][]ActionPlanItem{},
		ByAction:    map[string][]ActionPlanItem{},
	}
	for _, item := range plan {
		if _, ok := index.ByID[item.ID]; !ok {
			index.ByID[item.ID] = item
		}
		if _, ok := index.ByCacheKey[item.CacheKey]; !ok {
			index.ByCacheKey[item.CacheKey] = item
		}
		if item.HTMLID != nil {
			if _, ok := index.ByHTMLID[*item.HTMLID]; !ok {
				index.ByHTMLID[*item.HTMLID] = item
			}
		}
		if item.TestID != nil {
			if testID := normalizeQueryText(*item.TestID); testID != "" {
				if _, ok := index.ByTestID[testID]; !ok {
					index.ByTestID[testID] = item
				}
			}
		}
		if item.AccessKey != nil {
			for _, token := range strings.Fields(*item.AccessKey) {
				key := strings.ToLower(token)
				if _, ok := index.ByAccessKey[key]; !ok {
					index.ByAccessKey[key] = item
				}
			}
		}
		if item.Href != nil {
			if href := strings.TrimSpace(*item.Href); href != "" {
				if _, ok := index.ByHref[href]; !ok {
					index.ByHref[href] = item
				}
			}
		}
		for _, candidate := range actionItemLabelValues(item) {
			if candidate == nil {
				continue
			}
			label := normalizeQueryText(*candidate)
			if label != "" {
				if _, ok := index.ByLabel[label]; !ok {
					index.ByLabel[label] = item
				}
			}
		}
		if item.Role != "" {
			role := normalizeRoleQuery(item.Role)
			index.ByRole[role] = append(index.ByRole[role], item)
		}
		indexedActions := map[string]struct{}{}
		for _, action := range item.Actions {
			if action != "" {
				for _, key := range []string{action, normalizeActionQuery(action)} {
					if key == "" {
						continue
					}
					if _, ok := indexedActions[key]; ok {
						continue
					}
					indexedActions[key] = struct{}{}
					index.ByAction[key] = append(index.ByAction[key], item)
				}
			}
		}
	}
	return index
}

// FindActionTargetByID returns the compact action target matching a SOM element id.
func FindActionTargetByID(som *Som, id string) *ActionPlanItem {
	if item := FindActionTarget(som, id, "id"); item != nil {
		return item
	}
	return nil
}

// FindActionTarget returns the compact action target matching a replay id.
//
// The optional lookup key can be "auto", "id", "cache_key", "html_id", "test_id", "accesskey", "href", or "label".
// Auto lookup checks SOM id, deterministic cache key, HTML id, then test id.
func FindActionTarget(som *Som, value string, by ...string) *ActionPlanItem {
	if som == nil || strings.TrimSpace(value) == "" {
		return nil
	}
	lookup := "auto"
	if len(by) > 0 && by[0] != "" {
		lookup = by[0]
	}
	index := GetActionPlanIndex(som)
	if lookup == "id" || lookup == "auto" {
		if item, ok := index.ByID[value]; ok {
			return &item
		}
	}
	if lookup == "cache_key" || lookup == "auto" {
		if item, ok := index.ByCacheKey[value]; ok {
			return &item
		}
	}
	if lookup == "html_id" || lookup == "auto" {
		if item, ok := index.ByHTMLID[value]; ok {
			return &item
		}
	}
	if lookup == "test_id" || lookup == "auto" {
		if item, ok := findIndexedTestID(index.ByTestID, value); ok {
			return &item
		}
	}
	if lookup == "accesskey" {
		if item, ok := index.ByAccessKey[strings.ToLower(strings.TrimSpace(value))]; ok {
			return &item
		}
	}
	if lookup == "href" {
		if matches := FindActionTargetsByHref(som, value, true); len(matches) > 0 {
			return &matches[0]
		}
	}
	if lookup == "label" {
		if matches := FindActionTargetsByLabel(som, value, true); len(matches) > 0 {
			return &matches[0]
		}
	}
	return nil
}

// FindActionTargetInIndex returns the compact action target matching a replay id in an existing index.
// The optional lookup key can be "auto", "id", "cache_key", "html_id", "test_id", "accesskey", "href", or "label".
func FindActionTargetInIndex(index ActionPlanIndex, value string, by ...string) *ActionPlanItem {
	lookup := "auto"
	if len(by) > 0 && by[0] != "" {
		lookup = by[0]
	}
	if lookup == "id" || lookup == "auto" {
		if item, ok := index.ByID[value]; ok {
			return &item
		}
	}
	if lookup == "cache_key" || lookup == "auto" {
		if item, ok := index.ByCacheKey[value]; ok {
			return &item
		}
	}
	if lookup == "html_id" || lookup == "auto" {
		if item, ok := index.ByHTMLID[value]; ok {
			return &item
		}
	}
	if lookup == "test_id" || lookup == "auto" {
		if item, ok := findIndexedTestID(index.ByTestID, value); ok {
			return &item
		}
	}
	if lookup == "accesskey" {
		if item, ok := index.ByAccessKey[strings.ToLower(strings.TrimSpace(value))]; ok {
			return &item
		}
	}
	if lookup == "href" {
		if item, ok := index.ByHref[strings.TrimSpace(value)]; ok {
			return &item
		}
	}
	if lookup == "label" {
		if item, ok := index.ByLabel[normalizeQueryText(value)]; ok {
			return &item
		}
	}
	return nil
}

// findIndexedTestID accepts normalized keys and legacy raw keys from indexes
// serialized before test-id normalization was introduced.
func findIndexedTestID(index map[string]ActionPlanItem, value string) (ActionPlanItem, bool) {
	needle := normalizeQueryText(value)
	if item, ok := index[needle]; ok {
		return item, true
	}
	if item, ok := index[value]; ok {
		return item, true
	}
	for key, item := range index {
		if normalizeQueryText(key) == needle {
			return item, true
		}
	}
	return ActionPlanItem{}, false
}

// FindActionTargetByCacheKey returns the compact action target matching a deterministic cache key.
func FindActionTargetByCacheKey(som *Som, cacheKey string) *ActionPlanItem {
	return FindActionTarget(som, cacheKey, "cache_key")
}

// FindActionTargetByHTMLID returns the first compact action target matching an
// original HTML id. Pass true as the optional argument to exclude disabled
// targets.
func FindActionTargetByHTMLID(som *Som, htmlID string, enabledOnly ...bool) *ActionPlanItem {
	if matches := FindActionTargetsByHTMLID(som, htmlID, enabledOnly...); len(matches) > 0 {
		return &matches[0]
	}
	return nil
}

// FindActionTargetsByHTMLID returns compact action targets sharing an original HTML id.
// Pass true as the optional second argument to exclude disabled targets.
func FindActionTargetsByHTMLID(som *Som, htmlID string, enabledOnly ...bool) []ActionPlanItem {
	if som == nil || htmlID == "" {
		return nil
	}
	plan := GetActionPlan(som)
	if len(enabledOnly) > 0 && enabledOnly[0] {
		plan = EnabledActionPlan(som)
	}
	result := make([]ActionPlanItem, 0, len(plan))
	for _, item := range plan {
		if item.HTMLID != nil && *item.HTMLID == htmlID {
			result = append(result, item)
		}
	}
	return result
}

// FindActionTargetByTestID returns the first compact action target matching a
// test locator attribute. Pass true as the optional argument to exclude
// disabled targets.
func FindActionTargetByTestID(som *Som, testID string, enabledOnly ...bool) *ActionPlanItem {
	if matches := FindActionTargetsByTestID(som, testID, enabledOnly...); len(matches) > 0 {
		return &matches[0]
	}
	return nil
}

// FindActionTargetsByTestID returns compact action targets sharing a test locator attribute.
// Pass true as the optional second argument to exclude disabled targets.
func FindActionTargetsByTestID(som *Som, testID string, enabledOnly ...bool) []ActionPlanItem {
	if som == nil {
		return nil
	}
	testID = normalizeQueryText(testID)
	if testID == "" {
		return nil
	}
	plan := GetActionPlan(som)
	if len(enabledOnly) > 0 && enabledOnly[0] {
		plan = EnabledActionPlan(som)
	}
	result := make([]ActionPlanItem, 0, len(plan))
	for _, item := range plan {
		if item.TestID != nil && normalizeQueryText(*item.TestID) == testID {
			result = append(result, item)
		}
	}
	return result
}

// FindActionTargetsByHref returns compact action targets whose href matches
// href. Matching trims surrounding whitespace and uses substring matching
// unless exact is true. Pass true as the optional second argument to exclude
// disabled targets.
func FindActionTargetsByHref(som *Som, href string, exact bool, enabledOnly ...bool) []ActionPlanItem {
	if som == nil {
		return nil
	}
	needle := strings.TrimSpace(href)
	if needle == "" {
		return nil
	}
	plan := GetActionPlan(som)
	if len(enabledOnly) > 0 && enabledOnly[0] {
		plan = EnabledActionPlan(som)
	}
	result := make([]ActionPlanItem, 0)
	for _, item := range plan {
		if item.Href == nil {
			continue
		}
		candidate := strings.TrimSpace(*item.Href)
		if (exact && candidate == needle) || (!exact && strings.Contains(candidate, needle)) {
			result = append(result, item)
		}
	}
	return result
}

// FindActionTargetByHref returns the first compact action target with an exact href match.
// Pass true as the optional second argument to exclude disabled targets.
func FindActionTargetByHref(som *Som, href string, enabledOnly ...bool) *ActionPlanItem {
	if matches := FindActionTargetsByHref(som, href, true, enabledOnly...); len(matches) > 0 {
		return &matches[0]
	}
	return nil
}

// FindActionTargetsByAccessKey returns compact action targets whose accesskey
// token list contains key. Matching ignores surrounding whitespace and letter
// case. Pass true as the optional second argument to exclude disabled targets.
func FindActionTargetsByAccessKey(som *Som, key string, enabledOnly ...bool) []ActionPlanItem {
	if som == nil {
		return nil
	}
	needle := strings.TrimSpace(key)
	if needle == "" {
		return nil
	}
	plan := GetActionPlan(som)
	if len(enabledOnly) > 0 && enabledOnly[0] {
		plan = EnabledActionPlan(som)
	}
	result := make([]ActionPlanItem, 0)
	for _, item := range plan {
		if item.AccessKey != nil && accessKeyContains(*item.AccessKey, needle) {
			result = append(result, item)
		}
	}
	return result
}

// FindActionTargetByAccessKey returns the first compact action target
// containing an accesskey token. Pass true as the optional second argument
// to exclude disabled targets.
func FindActionTargetByAccessKey(som *Som, key string, enabledOnly ...bool) *ActionPlanItem {
	if matches := FindActionTargetsByAccessKey(som, key, enabledOnly...); len(matches) > 0 {
		return &matches[0]
	}
	return nil
}

// FindActionTargetByLabel returns the first compact action target matching an exact accessible label.
func FindActionTargetByLabel(som *Som, label string) *ActionPlanItem {
	if matches := FindActionTargetsByLabel(som, label, true); len(matches) > 0 {
		return &matches[0]
	}
	return nil
}

// FindActionTargetsByLabel returns compact action targets whose accessible label matches text.
func FindActionTargetsByLabel(som *Som, label string, exact bool, enabledOnly ...bool) []ActionPlanItem {
	plan := GetActionPlan(som)
	if len(enabledOnly) > 0 && enabledOnly[0] {
		plan = EnabledActionPlan(som)
	}
	results := []ActionPlanItem{}
	needle := normalizeQueryText(label)
	if needle == "" {
		return results
	}
	for _, item := range plan {
		if actionItemMatchesLabel(item, needle, exact) {
			results = append(results, item)
		}
	}
	return results
}

func actionItemMatchesLabel(item ActionPlanItem, needle string, exact bool) bool {
	matches := func(value *string) bool {
		if value == nil {
			return false
		}
		candidate := normalizeQueryText(*value)
		if exact {
			return candidate == needle
		}
		return strings.Contains(candidate, needle)
	}

	for _, candidate := range actionItemLabelValues(item) {
		if matches(candidate) {
			return true
		}
	}
	return false
}

func actionItemLabelValues(item ActionPlanItem) []*string {
	return []*string{
		item.Label,
		item.Title,
		item.Placeholder,
		item.Alt,
		item.AriaLabel,
		item.AriaBrailleLabel,
		item.LabelledBy,
		item.Description,
		item.AriaDescription,
		item.DescribedBy,
		item.ValueText,
		item.RoleDescription,
	}
}

// FindActionTargetsByRole returns compact action targets whose SOM role matches
// a canonical role or common HTML/ARIA alias.
func FindActionTargetsByRole(som *Som, role string, enabledOnly ...bool) []ActionPlanItem {
	roleQuery := normalizeRoleQuery(role)
	if currentToken := currentSelectorToken(roleQuery); currentToken != nil {
		plan := GetActionPlan(som)
		if len(enabledOnly) > 0 && enabledOnly[0] {
			plan = EnabledActionPlan(som)
		}
		result := make([]ActionPlanItem, 0)
		for _, item := range plan {
			if currentValueMatches(item.Current, *currentToken) {
				result = append(result, item)
			}
		}
		return result
	}
	normalizedRole := normalizeElementRoleAlias(role)
	if headingLevel, ok := parseHeadingLevelSelector(role); ok {
		plan := GetActionPlan(som)
		if len(enabledOnly) > 0 && enabledOnly[0] {
			plan = EnabledActionPlan(som)
		}
		result := make([]ActionPlanItem, 0)
		for _, item := range plan {
			if item.Role == "heading" && item.Level != nil && *item.Level == headingLevel {
				result = append(result, item)
			}
		}
		return result
	}
	if sourceRole, ok := mediaTagAliases[normalizedRole]; ok {
		var result []ActionPlanItem
		plan := GetActionPlan(som)
		if len(enabledOnly) > 0 && enabledOnly[0] {
			plan = EnabledActionPlan(som)
		}
		for _, item := range plan {
			if item.SourceRole != nil && *item.SourceRole == sourceRole {
				result = append(result, item)
			}
		}
		return result
	}
	if mediaGroupAliases[normalizedRole] {
		var result []ActionPlanItem
		plan := GetActionPlan(som)
		if len(enabledOnly) > 0 && enabledOnly[0] {
			plan = EnabledActionPlan(som)
		}
		for _, item := range plan {
			if item.Role == "image" || (item.SourceRole != nil && mediaSourceRoles[*item.SourceRole]) {
				result = append(result, item)
			}
		}
		return result
	}
	index := GetActionPlanIndex(som, enabledOnly...)
	return append([]ActionPlanItem(nil), index.ByRole[normalizedRole]...)
}

func parseHeadingLevelSelector(selector string) (string, bool) {
	normalized := normalizeRoleQuery(selector)
	for _, prefix := range []string{"heading", "h"} {
		if !strings.HasPrefix(normalized, prefix) {
			continue
		}
		suffix := strings.TrimPrefix(normalized[len(prefix):], "_")
		if len(suffix) == 1 && suffix[0] >= '1' && suffix[0] <= '6' {
			return strconv.Itoa(int(suffix[0] - '0')), true
		}
	}
	return "", false
}

// FindActionTargetsByAction returns compact action targets that expose the requested action.
func FindActionTargetsByAction(som *Som, action string, enabledOnly ...bool) []ActionPlanItem {
	action = normalizeActionQuery(action)
	index := GetActionPlanIndex(som, enabledOnly...)
	results := append([]ActionPlanItem(nil), index.ByAction[action]...)
	if action != "submit" && action != "reset" {
		return results
	}

	seen := make(map[string]struct{}, len(results))
	for _, item := range results {
		seen[item.ID] = struct{}{}
	}
	plan := GetActionPlan(som)
	if len(enabledOnly) > 0 && enabledOnly[0] {
		plan = EnabledActionPlan(som)
	}
	for _, item := range plan {
		buttonType := ""
		if item.ButtonType != nil {
			buttonType = strings.ToLower(strings.TrimSpace(*item.ButtonType))
		}
		matches := buttonType == action || (action == "submit" && buttonType == "image")
		if matches {
			if _, ok := seen[item.ID]; !ok {
				results = append(results, item)
				seen[item.ID] = struct{}{}
			}
		}
	}
	return results
}

func normalizeActionQuery(action string) string {
	normalized := normalizeQueryText(action)
	if len(normalized) >= 2 && ((normalized[0] == '"' && normalized[len(normalized)-1] == '"') ||
		(normalized[0] == '\'' && normalized[len(normalized)-1] == '\'')) {
		normalized = strings.TrimSpace(normalized[1 : len(normalized)-1])
	}
	for _, prefix := range []string{"action", "role"} {
		if strings.HasPrefix(normalized, prefix) {
			rest := strings.TrimSpace(normalized[len(prefix):])
			if strings.HasPrefix(rest, ":") || strings.HasPrefix(rest, "=") {
				normalized = strings.TrimSpace(rest[1:])
				if len(normalized) >= 2 && ((normalized[0] == '"' && normalized[len(normalized)-1] == '"') ||
					(normalized[0] == '\'' && normalized[len(normalized)-1] == '\'')) {
					normalized = strings.TrimSpace(normalized[1 : len(normalized)-1])
				}
			}
		}
	}
	aliases := map[string]string{
		"clear_text":    "clear",
		"clear-text":    "clear",
		"clear text":    "clear",
		"type_text":     "type",
		"type-text":     "type",
		"type text":     "type",
		"select_option": "select",
		"select-option": "select",
		"select option": "select",
	}
	if canonical, ok := aliases[normalized]; ok {
		return canonical
	}
	return normalized
}

func flattenRegionElements(elements []Element) []Element {
	var result []Element
	flattenElements(elements, &result)
	return result
}

func copyFormContext(item *ActionPlanItem, region Region) {
	item.FormAction = region.Action
	item.FormMethod = region.Method
	item.FormTarget = region.Target
	item.FormEnctype = region.Enctype
	item.FormNoValidate = region.NoValidate
	item.FormAcceptCharset = region.AcceptCharset
	item.FormAutocomplete = region.Autocomplete
}

// TokenEstimate returns a rough estimate of the number of tokens in the SOM.
// Uses the heuristic of SOM bytes / 4, rounding up partial tokens.
func TokenEstimate(som *Som) int {
	somBytes := som.Meta.SOMBytes
	if somBytes == 0 {
		return 0
	}
	estimate := somBytes / 4
	if somBytes > 0 && somBytes%4 != 0 {
		estimate++
	}
	return estimate
}
