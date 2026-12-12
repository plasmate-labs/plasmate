/**
 * SOM query helpers for searching and traversing Semantic Object Model documents.
 */

import type { Som, SomRegion, SomElement, RegionRole, ElementRole, ElementAction } from './types';

/** Find all regions matching a canonical role or common selector alias. */
export function findByRole(som: Som, role: RegionRole | string): SomRegion[] {
  const normalizedRole = normalizeRegionRole(role);
  return normalizedRole
    ? som.regions.filter((r) => normalizeRegionRole(r.role) === normalizedRole)
    : [];
}

function normalizeRegionRole(role: string): string | undefined {
  let normalized = stripRolePrefix(role).toLowerCase().replace(/[\s-]+/g, '_');
  const aliases: Record<string, RegionRole> = {
    main: 'main',
    main_content: 'main',
    main_contents: 'main',
    main_content_region: 'main',
    main_content_regions: 'main',
    primary: 'main',
    primary_content: 'main',
    primary_contents: 'main',
    primarycontent: 'main',
    primarycontents: 'main',
    main_region: 'main',
    main_regions: 'main',
    primary_region: 'main',
    primary_regions: 'main',
    primary_content_region: 'main',
    primary_content_regions: 'main',
    maincontent: 'main',
    maincontents: 'main',
    nav: 'navigation',
    navs: 'navigation',
    navigation: 'navigation',
    navigations: 'navigation',
    nav_region: 'navigation',
    nav_regions: 'navigation',
    navigation_region: 'navigation',
    navigation_regions: 'navigation',
    search: 'navigation',
    searches: 'navigation',
    search_nav: 'navigation',
    search_navigation: 'navigation',
    search_navigations: 'navigation',
    aside: 'aside',
    asides: 'aside',
    sidebar: 'aside',
    sidebars: 'aside',
    complementary: 'aside',
    complementaries: 'aside',
    complementary_region: 'aside',
    complementary_regions: 'aside',
    header: 'header',
    headers: 'header',
    banner: 'header',
    banners: 'header',
    header_region: 'header',
    header_regions: 'header',
    footer: 'footer',
    footers: 'footer',
    contentinfo: 'footer',
    contentinfos: 'footer',
    content_info: 'footer',
    content_infos: 'footer',
    form: 'form',
    forms: 'form',
    dialog: 'dialog',
    dialogs: 'dialog',
    alertdialog: 'dialog',
    alertdialogs: 'dialog',
    alert_dialog: 'dialog',
    alert_dialogs: 'dialog',
    content: 'content',
    contents: 'content',
    article: 'content',
    articles: 'content',
    article_region: 'content',
    article_regions: 'content',
    document: 'content',
    documents: 'content',
    document_region: 'content',
    document_regions: 'content',
    region: 'content',
    regions: 'content',
    content_region: 'content',
    content_regions: 'content',
  };
  return normalized ? aliases[normalized] ?? normalized : undefined;
}

/** Find an element by its stable ID across all regions. Returns undefined if not found. */
export function findById(som: Som, id: string): SomElement | undefined {
  for (const region of som.regions) {
    const found = findElementById(region.elements, id);
    if (found) return found;
  }
  return undefined;
}

/** Find an element by its original HTML id. */
export function findByHtmlId(som: Som, htmlId: string): SomElement | undefined {
  return flatElements(som).find((el) => el.html_id === htmlId);
}

/** Find the first element carrying the compiler's stable test locator. */
export function findByTestId(som: Som, testId: string): SomElement | undefined {
  const normalizedTestId = normalizeTestId(testId);
  if (!normalizedTestId) return undefined;
  return flatElements(som).find(
    (el) => el.attrs?.test_id !== undefined && normalizeTestId(el.attrs.test_id) === normalizedTestId,
  );
}

function findElementById(elements: SomElement[], id: string): SomElement | undefined {
  for (const el of elements) {
    if (el.id === id) return el;
    if (el.children) {
      const found = findElementById(el.children, id);
      if (found) return found;
    }
    if (el.shadow) {
      const found = findElementById(el.shadow.elements, id);
      if (found) return found;
    }
  }
  return undefined;
}

/** Find all elements whose role matches a canonical role or selector alias. */
export function findByTag(som: Som, tag: ElementRole | string): SomElement[] {
  const normalizedTag = stripRolePrefix(tag).replace(/[\s-]+/g, '_');
  const headingLevel = parseHeadingLevelSelector(tag);
  if (headingLevel !== undefined) {
    return flatElements(som).filter(
      (el) => el.role === 'heading' && el.attrs?.level === headingLevel,
    );
  }
  const mediaSourceRole = MEDIA_TAG_ALIASES[normalizedTag];
  if (mediaSourceRole) {
    return flatElements(som).filter((el) => sourceRoleMatches(el.attrs?.source_role, mediaSourceRole));
  }
  if (normalizedTag in MEDIA_GROUP_ALIASES) {
    return flatElements(som).filter(isMediaElement);
  }
  if (normalizedTag === 'output' || normalizedTag === 'outputs') {
    return flatElements(som).filter((el) =>
      el.role === 'paragraph' && sourceRoleMatches(el.attrs?.source_tag, 'output'),
    );
  }
  const currentToken = currentSelectorToken(normalizedTag);
  if (currentToken !== undefined) {
    return flatElements(som).filter((el) =>
      currentValueMatches(el.attrs?.aria?.current, currentToken),
    );
  }
  if (['interactive', 'interactives', 'interactive_elements']
    .includes(normalizedTag)) {
    return findInteractive(som);
  }
  if (['time_input', 'time_inputs', 'time_control', 'time_controls', 'timecontrol', 'timecontrols',
    'time_picker', 'time_pickers', 'timepicker', 'timepickers']
    .includes(normalizedTag)) {
    return flatElements(som).filter(isTimeInputElement);
  }
  // `time` is both a native text element and an HTML input type. Keep the
  // source-facing selector narrow so it does not return every text input or
  // paragraph in the document.
  if (normalizedTag === 'time' || normalizedTag === 'times') {
    return flatElements(som).filter(isTimeElement);
  }
  const sourceSpecificGroupRole = SOURCE_SPECIFIC_GROUP_ALIASES[normalizedTag];
  if (sourceSpecificGroupRole && somContainsSourceRole(som, sourceSpecificGroupRole)) {
    return flatElements(som).filter(
      (el) => sourceRoleMatches(el.attrs?.source_role, sourceSpecificGroupRole),
    );
  }
  const normalizedRole = normalizeElementRole(tag);
  return normalizedRole ? flatElements(som).filter((el) => el.role === normalizedRole) : [];
}

/** Return all interactive elements (those with a non-empty `actions` array). */
export function findInteractive(som: Som): SomElement[] {
  return flatElements(som).filter((el) => el.actions && el.actions.length > 0);
}

export interface ActionPlanItem {
  id: string;
  cache_key: string;
  role: ElementRole;
  actions: ElementAction[];
  enabled: boolean;
  label?: string;
  html_id?: string;
  href?: string;
  target?: string;
  rel?: string;
  hreflang?: string;
  type?: string;
  referrerpolicy?: string;
  download?: boolean | string;
  name?: string;
  accept?: string;
  capture?: boolean | string;
  multiple?: boolean;
  selected_values?: string[];
  size?: number | string;
  autocomplete?: string;
  inputmode?: string;
  enterkeyhint?: string;
  autocapitalize?: string;
  dirname?: string;
  form?: string;
  form_action?: string;
  form_method?: string;
  form_target?: string;
  form_enctype?: string;
  form_novalidate?: boolean;
  form_accept_charset?: string;
  form_autocomplete?: string;
  list?: string;
  popovertarget?: string;
  popovertargetaction?: string;
  commandfor?: string;
  command?: string;
  popover?: string;
  button_type?: string;
  formaction?: string;
  formmethod?: string;
  formenctype?: string;
  formtarget?: string;
  formnovalidate?: boolean;
  accesskey?: string;
  title?: string;
  source_tag?: string;
  source_role?: string;
  test_id?: string;
  spellcheck?: boolean | string;
  draggable?: boolean | string;
  input_type?: string;
  value?: string;
  placeholder?: string;
  minlength?: number | string;
  maxlength?: number | string;
  min?: number | string;
  max?: number | string;
  step?: number | string;
  pattern?: string;
  description?: string;
  checked?: boolean | string;
  expanded?: boolean;
  pressed?: boolean;
  selected?: boolean;
  multiline?: boolean;
  multiselectable?: boolean;
  current?: boolean | string;
  controls?: string;
  haspopup?: boolean | string;
  invalid?: boolean | string;
  aria_placeholder?: string;
  aria_autocomplete?: string;
  aria_label?: string;
  aria_braillelabel?: string;
  labelledby?: string;
  describedby?: string;
  active_descendant?: string;
  errormessage?: string;
  keyshortcuts?: string;
  roledescription?: string;
  busy?: boolean;
  live?: string;
  atomic?: boolean;
  relevant?: string;
  owns?: string;
  flowto?: string;
  details?: string;
  orientation?: string;
  sort?: string;
  level?: string;
  posinset?: string;
  setsize?: string;
  grabbed?: boolean;
  dropeffect?: string;
  valuemin?: string;
  valuemax?: string;
  valuenow?: string;
  valuetext?: string;
  required?: boolean;
  readonly?: boolean;
  disabled?: boolean;
  aria_disabled?: boolean;
  inert?: boolean;
  blocked_reason?: 'disabled' | 'aria-disabled' | 'readonly' | 'inert';
  group?: string;
}

export interface ActionPlanIndex {
  byId: Record<string, ActionPlanItem>;
  byCacheKey: Record<string, ActionPlanItem>;
  byHtmlId: Record<string, ActionPlanItem>;
  byTestId: Record<string, ActionPlanItem>;
  byAccessKey: Record<string, ActionPlanItem>;
  byHref: Record<string, ActionPlanItem>;
  byLabel: Record<string, ActionPlanItem>;
  byRole: Record<string, ActionPlanItem[]>;
  byAction: Record<string, ActionPlanItem[]>;
}

function createActionPlanIndexMap<T>(): Record<string, T> {
  return Object.create(null) as Record<string, T>;
}

function hasOwnActionPlanKey<T>(map: Record<string, T>, key: string): boolean {
  return Object.prototype.hasOwnProperty.call(map, key);
}

export type ActionTargetLookupKey =
  | 'auto'
  | 'id'
  | 'cache_key'
  | 'html_id'
  | 'test_id'
  | 'accesskey'
  | 'href'
  | 'label';

export interface ActionTargetLookupOptions {
  by?: ActionTargetLookupKey;
  enabledOnly?: boolean;
}

const ELEMENT_ROLES: readonly ElementRole[] = [
  'link',
  'button',
  'text_input',
  'textarea',
  'select',
  'checkbox',
  'radio',
  'heading',
  'image',
  'list',
  'table',
  'paragraph',
  'section',
  'group',
  'separator',
  'details',
  'iframe',
];

const ELEMENT_ROLE_ALIASES: Record<string, ElementRole> = {
  a: 'link',
  area: 'link',
  areas: 'link',
  anchor: 'link',
  anchors: 'link',
  article: 'section',
  content: 'section',
  contents: 'section',
  region: 'section',
  regions: 'section',
  content_region: 'section',
  content_regions: 'section',
  links: 'link',
  buttons: 'button',
  menuitem: 'button',
  menuitems: 'button',
  menu_item: 'button',
  menu_items: 'button',
  option: 'button',
  options: 'button',
  tab: 'button',
  tabs: 'button',
  treeitem: 'button',
  treeitems: 'button',
  tree_item: 'button',
  tree_items: 'button',
  menuitemcheckbox: 'checkbox',
  menuitemcheckboxes: 'checkbox',
  menuitem_checkbox: 'checkbox',
  menuitem_checkboxes: 'checkbox',
  menu_item_checkbox: 'checkbox',
  menu_item_checkboxes: 'checkbox',
  menuitemradio: 'radio',
  menuitemradios: 'radio',
  menuitem_radio: 'radio',
  menuitem_radios: 'radio',
  menu_item_radio: 'radio',
  menu_item_radios: 'radio',
  radiobutton: 'radio',
  radiobuttons: 'radio',
  radio_button: 'radio',
  radio_buttons: 'radio',
  check_box: 'checkbox',
  check_boxes: 'checkbox',
  div: 'group',
  fieldset: 'group',
  fieldsets: 'group',
  figure: 'group',
  figures: 'group',
  radiogroup: 'group',
  radiogroups: 'group',
  progress: 'group',
  progressbar: 'group',
  progressbars: 'group',
  meter: 'group',
  meters: 'group',
  output: 'group',
  outputs: 'group',
  hr: 'separator',
  img: 'image',
  slider: 'text_input',
  sliders: 'text_input',
  spin_button: 'text_input',
  spin_buttons: 'text_input',
  spinbutton: 'text_input',
  spinbuttons: 'text_input',
  range: 'text_input',
  switch: 'checkbox',
  switches: 'checkbox',
  combobox: 'select',
  comboboxes: 'select',
  combo_box: 'select',
  combo_boxes: 'select',
  listbox: 'select',
  listboxes: 'select',
  list_box: 'select',
  list_boxes: 'select',
  input: 'text_input',
  inputs: 'text_input',
  text_inputs: 'text_input',
  text_box: 'text_input',
  text_boxes: 'text_input',
  text_field: 'text_input',
  text_fields: 'text_input',
  textbox: 'text_input',
  textboxes: 'text_input',
  search: 'text_input',
  searches: 'text_input',
  search_control: 'text_input',
  search_controls: 'text_input',
  search_field: 'text_input',
  search_fields: 'text_input',
  search_box: 'text_input',
  search_boxes: 'text_input',
  searchbox: 'text_input',
  searchboxes: 'text_input',
  search_input: 'text_input',
  search_inputs: 'text_input',
  query: 'text_input',
  queries: 'text_input',
  query_box: 'text_input',
  query_boxes: 'text_input',
  querybox: 'text_input',
  queryboxes: 'text_input',
  query_input: 'text_input',
  query_inputs: 'text_input',
  query_control: 'text_input',
  query_controls: 'text_input',
  query_field: 'text_input',
  query_fields: 'text_input',
  text: 'text_input',
  email: 'text_input',
  number: 'text_input',
  password: 'text_input',
  tel: 'text_input',
  url: 'text_input',
  date: 'text_input',
  datetime: 'text_input',
  datetime_local: 'text_input',
  date_time: 'text_input',
  date_time_local: 'text_input',
  month: 'text_input',
  time: 'text_input',
  week: 'text_input',
  color: 'text_input',
  hidden: 'text_input',
  file: 'text_input',
  text_area: 'textarea',
  text_areas: 'textarea',
  textareas: 'textarea',
  selects: 'select',
  checkboxes: 'checkbox',
  radios: 'radio',
  headings: 'heading',
  images: 'image',
  lists: 'list',
  ol: 'list',
  dl: 'list',
  menu: 'list',
  p: 'paragraph',
  abbr: 'paragraph',
  address: 'paragraph',
  cite: 'paragraph',
  code: 'paragraph',
  dfn: 'paragraph',
  figcaption: 'paragraph',
  kbd: 'paragraph',
  math: 'paragraph',
  pre: 'paragraph',
  q: 'paragraph',
  ruby: 'paragraph',
  samp: 'paragraph',
  small: 'paragraph',
  var: 'paragraph',
  s: 'paragraph',
  ins: 'paragraph',
  del: 'paragraph',
  mark: 'paragraph',
  subscript: 'paragraph',
  superscript: 'paragraph',
  deletion: 'paragraph',
  insertion: 'paragraph',
  suggestion: 'paragraph',
  definition: 'paragraph',
  definitions: 'paragraph',
  term: 'paragraph',
  terms: 'paragraph',
  emphasis: 'paragraph',
  emphases: 'paragraph',
  strong: 'paragraph',
  strongs: 'paragraph',
  blockquote: 'paragraph',
  blockquotes: 'paragraph',
  quote: 'paragraph',
  quotes: 'paragraph',
  alert: 'paragraph',
  alerts: 'paragraph',
  status: 'paragraph',
  statuses: 'paragraph',
  tooltip: 'paragraph',
  tooltips: 'paragraph',
  articles: 'section',
  summary: 'details',
  detail: 'details',
  summaries: 'details',
  ul: 'list',
  unordered_list: 'list',
  ordered_list: 'list',
  definition_list: 'list',
  definition_lists: 'list',
  tables: 'table',
  data_table: 'table',
  data_tables: 'table',
  data_grid: 'table',
  data_grids: 'table',
  grid: 'table',
  grids: 'table',
  table_grid: 'table',
  table_grids: 'table',
  treegrid: 'table',
  treegrids: 'table',
  tree_grids: 'table',
  tree_grid: 'table',
  paragraphs: 'paragraph',
  sections: 'section',
  groups: 'group',
  separators: 'separator',
  details: 'details',
  iframes: 'iframe',
};

const MEDIA_TAG_ALIASES: Record<string, string> = {
  audio: 'audio',
  audios: 'audio',
  audio_item: 'audio',
  audioitem: 'audio',
  audio_items: 'audio',
  audioitems: 'audio',
  canvas: 'canvas',
  canvases: 'canvas',
  canvas_item: 'canvas',
  canvasitem: 'canvas',
  canvas_items: 'canvas',
  canvasitems: 'canvas',
  video: 'video',
  videos: 'video',
  video_item: 'video',
  videoitem: 'video',
  video_items: 'video',
  videoitems: 'video',
};

const MEDIA_GROUP_ALIASES: Record<string, true> = {
  media: true,
  media_item: true,
  mediaitem: true,
  media_items: true,
  mediaitems: true,
};

const SOURCE_SPECIFIC_GROUP_ALIASES: Record<string, string> = {
  progress: 'progressbar',
  progressbar: 'progressbar',
  progress_bar: 'progressbar',
  progress_bars: 'progressbar',
  progressbars: 'progressbar',
  meter: 'meter',
  meters: 'meter',
};

function somContainsSourceRole(som: Som, sourceRole: string): boolean {
  return flatElements(som).some(
    (el) => sourceRoleMatches(el.attrs?.source_role, sourceRole),
  );
}

function sourceRoleMatches(actual: string | undefined, expected: string): boolean {
  return actual !== undefined && normalizeSourceRole(actual) === normalizeSourceRole(expected);
}

function normalizeSourceRole(value: string): string {
  return value.trim().toLowerCase().replace(/[\s_-]+/g, '');
}

function isMediaElement(element: SomElement): boolean {
  return element.role === 'image' ||
    ['audio', 'video', 'canvas'].some((sourceRole) =>
      sourceRoleMatches(element.attrs?.source_role, sourceRole),
    );
}

function isTimeElement(element: SomElement): boolean {
  if (element.role === 'paragraph') {
    return sourceRoleMatches(element.attrs?.source_tag, 'time') ||
      sourceRoleMatches(element.attrs?.source_role, 'time');
  }
  return isTimeInputElement(element);
}

function currentSelectorToken(value: string): string | undefined {
  // normalizeSelectorText turns whitespace around a selector separator into
  // underscores (for example, `current : page` becomes `current_:_page`).
  // Remove only those boundary underscores so spaced forms match the compact
  // current:page/current=page spellings.
  const normalized = value
    .replace(/_:/g, ':')
    .replace(/:_/g, ':')
    .replace(/_=/g, '=')
    .replace(/=_/g, '=');
  if (['current', 'current_item', 'current_items', 'aria_current'].includes(normalized)) {
    return '';
  }
  if (normalized === 'not_current') return 'false';
  const match = /^(?:current|aria_current)[:=](.*)$/.exec(normalized);
  return match ? match[1].trim() : undefined;
}

function currentValueMatches(
  current: boolean | string | undefined,
  token: string,
): boolean {
  if (!token) return isCurrentValue(current);
  // An explicit false selector should match a present, non-current value,
  // not elements that do not expose aria-current at all.
  if (current === undefined) return false;
  if (token === 'true' || token === 'false') {
    return isCurrentValue(current) === (token === 'true');
  }
  return typeof current === 'string' && current.trim().toLowerCase() === token;
}

function isCurrentValue(current: boolean | string | undefined): boolean {
  if (typeof current === 'boolean') return current;
  return typeof current === 'string' && current.trim().length > 0 &&
    current.trim().toLowerCase() !== 'false' &&
    current.trim().toLowerCase() !== 'none';
}

function isTimeInputElement(element: SomElement): boolean {
  return element.role === 'text_input' &&
    sourceRoleMatches(element.attrs?.input_type, 'time');
}

function normalizeElementRole(role: string): ElementRole | undefined {
  const normalizedRole = stripRolePrefix(role).replace(/[\s-]+/g, '_');
  return ELEMENT_ROLE_ALIASES[normalizedRole] ??
    (ELEMENT_ROLES.includes(normalizedRole as ElementRole) ? normalizedRole as ElementRole : undefined);
}

function parseHeadingLevelSelector(selector: string): number | undefined {
  const normalized = stripRolePrefix(selector).trim().toLowerCase();
  const match = /^(?:h|heading)(?:\s+|-|_)?([1-6])$/.exec(normalized);
  return match ? Number(match[1]) : undefined;
}

function compactString(value: unknown): string | undefined {
  return typeof value === 'string' && value.length > 0 ? value : undefined;
}

function normalizeLabelText(value: string): string {
  return value.replace(/[\s\u200B\u2060\uFEFF]+/g, ' ').trim();
}

function normalizeTestId(value: string): string {
  return normalizeLabelText(value).toLowerCase();
}

function findActionPlanItemByTestId(plan: ActionPlanItem[], value: string): ActionPlanItem | undefined {
  const normalizedTestId = normalizeTestId(value);
  if (!normalizedTestId) return undefined;
  return plan.find(
    (item) => item.test_id !== undefined && normalizeTestId(item.test_id) === normalizedTestId,
  );
}

function normalizeSelectorText(value: string): string {
  const normalized = normalizeLabelText(value);
  if (normalized.length >= 2) {
    const first = normalized[0];
    const last = normalized[normalized.length - 1];
    if ((first === '"' && last === '"') || (first === "'" && last === "'") ||
      (first === '`' && last === '`')) {
      return normalizeLabelText(normalized.slice(1, -1));
    }
  }
  return normalized;
}

function labelCandidates(el: SomElement): string[] {
  const candidates = [
    el.label,
    el.text,
    el.attrs?.aria?.label,
    el.attrs?.aria?.braillelabel,
    el.attrs?.aria?.description,
    el.attrs?.aria?.valuetext,
    el.attrs?.aria?.roledescription,
    el.attrs?.title,
    el.attrs?.placeholder,
    el.attrs?.alt,
  ];
  return candidates
    .filter((value): value is string => typeof value === 'string' && value.trim().length > 0)
    .map(normalizeLabelText);
}

function stableActionPlanParts(item: Omit<ActionPlanItem, 'cache_key'> | ActionPlanItem) {
  return [
    compactString(item.id),
    compactString(item.role),
    compactString(item.label),
    [...item.actions].sort().join(',') || undefined,
    compactString(item.name),
    compactString(item.href),
    compactString(item.input_type),
    compactString(item.group),
    compactString(item.placeholder),
  ];
}

function fnv1a32(input: string): string {
  let hash = 0x811c9dc5;
  for (let index = 0; index < input.length; index += 1) {
    hash ^= input.charCodeAt(index);
    hash = Math.imul(hash, 0x01000193);
  }
  return (hash >>> 0).toString(16).padStart(8, '0');
}

/** Return a deterministic key for caching or comparing an action target. */
export function getActionPlanCacheKey(item: Omit<ActionPlanItem, 'cache_key'> | ActionPlanItem): string {
  return `plasmate-action:v1:${fnv1a32(JSON.stringify(stableActionPlanParts(item)))}`;
}

function copyFormContext(item: Omit<ActionPlanItem, 'cache_key'>, region: SomRegion): void {
  if (region.action) item.form_action = region.action;
  if (region.method) item.form_method = region.method;
  if (region.target) item.form_target = region.target;
  if (region.enctype) item.form_enctype = region.enctype;
  if (region.novalidate !== undefined) item.form_novalidate = region.novalidate;
  if (region.accept_charset) item.form_accept_charset = region.accept_charset;
  if (region.autocomplete) item.form_autocomplete = region.autocomplete;
}

/** Return compact action targets for agent planning. */
export function getActionPlan(som: Som): ActionPlanItem[] {
  const formContextById = new Map<string, SomRegion>();
  for (const region of som.regions) {
    const regionElements: SomElement[] = [];
    collectElements(region.elements, regionElements);
    for (const el of regionElements) {
      if (el.actions?.length) {
        formContextById.set(el.id, region);
      }
    }
  }

  return findInteractive(som).map((el) => {
    const item: Omit<ActionPlanItem, 'cache_key'> = {
      id: el.id,
      role: el.role,
      actions: el.actions ?? [],
      enabled: true,
    };
    const label = labelCandidates(el)[0];
    if (label) item.label = label;
    if (el.html_id) item.html_id = el.html_id;
    if (el.attrs?.href) item.href = el.attrs.href;
    if (el.attrs?.target) item.target = el.attrs.target;
    if (el.attrs?.rel) item.rel = el.attrs.rel;
    if (el.attrs?.hreflang) item.hreflang = el.attrs.hreflang;
    if (el.attrs?.type) item.type = el.attrs.type;
    if (el.attrs?.referrerpolicy) item.referrerpolicy = el.attrs.referrerpolicy;
    if (el.attrs?.download !== undefined) item.download = el.attrs.download;
    if (el.attrs?.name) item.name = el.attrs.name;
    if (el.attrs?.accept) item.accept = el.attrs.accept;
    if (el.attrs?.capture !== undefined) item.capture = el.attrs.capture;
    if (el.attrs?.multiple !== undefined) item.multiple = el.attrs.multiple;
    if (el.attrs?.selected_values?.length) item.selected_values = el.attrs.selected_values;
    if (el.attrs?.size !== undefined) item.size = el.attrs.size;
    if (el.attrs?.autocomplete) item.autocomplete = el.attrs.autocomplete;
    if (el.attrs?.inputmode) item.inputmode = el.attrs.inputmode;
    if (el.attrs?.enterkeyhint) item.enterkeyhint = el.attrs.enterkeyhint;
    if (el.attrs?.autocapitalize) item.autocapitalize = el.attrs.autocapitalize;
    if (el.attrs?.dirname) item.dirname = el.attrs.dirname;
    if (el.attrs?.form) item.form = el.attrs.form;
    if (el.attrs?.list) item.list = el.attrs.list;
    if (el.attrs?.popovertarget) item.popovertarget = el.attrs.popovertarget;
    if (el.attrs?.popovertargetaction) item.popovertargetaction = el.attrs.popovertargetaction;
    if (el.attrs?.commandfor) item.commandfor = el.attrs.commandfor;
    if (el.attrs?.command) item.command = el.attrs.command;
    if (el.attrs?.popover) item.popover = el.attrs.popover;
    if (el.attrs?.button_type) item.button_type = el.attrs.button_type;
    if (el.attrs?.formaction) item.formaction = el.attrs.formaction;
    if (el.attrs?.formmethod) item.formmethod = el.attrs.formmethod;
    if (el.attrs?.formenctype) item.formenctype = el.attrs.formenctype;
    if (el.attrs?.formtarget) item.formtarget = el.attrs.formtarget;
    if (el.attrs?.formnovalidate !== undefined) item.formnovalidate = el.attrs.formnovalidate;
    if (el.attrs?.accesskey) item.accesskey = el.attrs.accesskey;
    if (el.attrs?.title) item.title = el.attrs.title;
    if (el.attrs?.source_tag) item.source_tag = el.attrs.source_tag;
    if (el.attrs?.source_role) item.source_role = el.attrs.source_role;
    if (el.attrs?.test_id) item.test_id = el.attrs.test_id;
    if (el.attrs?.spellcheck !== undefined) item.spellcheck = el.attrs.spellcheck;
    if (el.attrs?.draggable !== undefined) item.draggable = el.attrs.draggable;
    if (el.attrs?.input_type) item.input_type = el.attrs.input_type;
    if (el.attrs?.value) item.value = el.attrs.value;
    if (el.attrs?.placeholder) item.placeholder = el.attrs.placeholder;
    if (el.attrs?.minlength !== undefined) item.minlength = el.attrs.minlength;
    if (el.attrs?.maxlength !== undefined) item.maxlength = el.attrs.maxlength;
    if (el.attrs?.min !== undefined) item.min = el.attrs.min;
    if (el.attrs?.max !== undefined) item.max = el.attrs.max;
    if (el.attrs?.step !== undefined) item.step = el.attrs.step;
    if (el.attrs?.pattern) item.pattern = el.attrs.pattern;
    if (el.attrs?.description) item.description = el.attrs.description;
    if (el.attrs?.checked !== undefined) {
      item.checked = el.attrs.checked;
    } else if (el.attrs?.aria?.checked !== undefined) {
      item.checked = el.attrs.aria.checked;
    }
    if (el.attrs?.aria?.expanded !== undefined) item.expanded = el.attrs.aria.expanded;
    if (el.attrs?.aria?.readonly !== undefined && el.attrs?.readonly === undefined) item.readonly = el.attrs.aria.readonly;
    if (el.attrs?.aria?.pressed !== undefined) item.pressed = el.attrs.aria.pressed;
    if (el.attrs?.aria?.selected !== undefined) item.selected = el.attrs.aria.selected;
    if (el.attrs?.aria?.current !== undefined) item.current = el.attrs.aria.current;
    if (el.attrs?.aria?.controls !== undefined) item.controls = el.attrs.aria.controls;
    if (el.attrs?.aria?.haspopup !== undefined) item.haspopup = el.attrs.aria.haspopup;
    if (el.attrs?.aria?.invalid !== undefined) item.invalid = el.attrs.aria.invalid;
    if (el.attrs?.aria?.placeholder !== undefined) item.aria_placeholder = el.attrs.aria.placeholder;
    if (el.attrs?.aria?.autocomplete !== undefined) item.aria_autocomplete = el.attrs.aria.autocomplete;
    if (el.attrs?.aria?.label !== undefined) item.aria_label = el.attrs.aria.label;
    if (el.attrs?.aria?.braillelabel !== undefined) item.aria_braillelabel = el.attrs.aria.braillelabel;
    if (el.attrs?.aria?.labelledby !== undefined) item.labelledby = el.attrs.aria.labelledby;
    if (el.attrs?.aria?.describedby !== undefined) item.describedby = el.attrs.aria.describedby;
    if (el.attrs?.aria?.active_descendant !== undefined) item.active_descendant = el.attrs.aria.active_descendant;
    if (el.attrs?.aria?.errormessage !== undefined) item.errormessage = el.attrs.aria.errormessage;
    if (el.attrs?.aria?.keyshortcuts !== undefined) item.keyshortcuts = el.attrs.aria.keyshortcuts;
    if (el.attrs?.aria?.roledescription !== undefined) item.roledescription = el.attrs.aria.roledescription;
    if (el.attrs?.aria?.busy !== undefined) item.busy = el.attrs.aria.busy;
    if (el.attrs?.aria?.live !== undefined) item.live = el.attrs.aria.live;
    if (el.attrs?.aria?.atomic !== undefined) item.atomic = el.attrs.aria.atomic;
    if (el.attrs?.aria?.relevant !== undefined) item.relevant = el.attrs.aria.relevant;
    if (el.attrs?.aria?.owns !== undefined) item.owns = el.attrs.aria.owns;
    if (el.attrs?.aria?.flowto !== undefined) item.flowto = el.attrs.aria.flowto;
    if (el.attrs?.aria?.details !== undefined) item.details = el.attrs.aria.details;
    if (el.attrs?.aria?.multiline !== undefined) item.multiline = el.attrs.aria.multiline;
    if (el.attrs?.aria?.multiselectable !== undefined) item.multiselectable = el.attrs.aria.multiselectable;
    if (el.attrs?.aria?.orientation !== undefined) item.orientation = el.attrs.aria.orientation;
    if (el.attrs?.aria?.sort !== undefined) item.sort = el.attrs.aria.sort;
    if (el.attrs?.level !== undefined) item.level = String(el.attrs.level);
    if (el.attrs?.aria?.level !== undefined) item.level = el.attrs.aria.level;
    if (el.attrs?.aria?.posinset !== undefined) item.posinset = el.attrs.aria.posinset;
    if (el.attrs?.aria?.setsize !== undefined) item.setsize = el.attrs.aria.setsize;
    if (el.attrs?.aria?.grabbed !== undefined) item.grabbed = el.attrs.aria.grabbed;
    if (el.attrs?.aria?.dropeffect !== undefined) item.dropeffect = el.attrs.aria.dropeffect;
    if (el.attrs?.aria?.valuemin !== undefined) item.valuemin = el.attrs.aria.valuemin;
    if (el.attrs?.aria?.valuemax !== undefined) item.valuemax = el.attrs.aria.valuemax;
    if (el.attrs?.aria?.valuenow !== undefined) item.valuenow = el.attrs.aria.valuenow;
    if (el.attrs?.aria?.valuetext !== undefined) item.valuetext = el.attrs.aria.valuetext;
    if (el.attrs?.required !== undefined) item.required = el.attrs.required;
    if (el.attrs?.readonly !== undefined) item.readonly = el.attrs.readonly;
    if (el.attrs?.disabled !== undefined) {
      item.disabled = el.attrs.disabled;
      if (el.attrs.disabled) {
        item.enabled = false;
        item.blocked_reason = 'disabled';
      }
    }
    if (el.attrs?.aria_disabled !== undefined) {
      item.aria_disabled = el.attrs.aria_disabled;
      if (el.attrs.aria_disabled && item.enabled !== false) {
        item.enabled = false;
        item.blocked_reason = 'aria-disabled';
      }
    }
    if (el.attrs?.aria?.disabled === true && item.enabled !== false) {
      item.disabled = true;
      item.enabled = false;
      item.blocked_reason = 'disabled';
    }
    if (el.attrs?.inert !== undefined) {
      item.inert = el.attrs.inert;
      if (el.attrs.inert) {
        item.enabled = false;
        item.blocked_reason = 'inert';
      }
    } else if (item.readonly && item.enabled !== false) {
      item.enabled = false;
      item.blocked_reason = 'readonly';
    }
    if (el.attrs?.group) item.group = el.attrs.group;
    const formContext = formContextById.get(el.id);
    if (formContext) copyFormContext(item, formContext);
    return {
      ...item,
      cache_key: getActionPlanCacheKey(item),
    };
  });
}

/** Return compact action targets that are currently safe to offer. */
export function getEnabledActionPlan(som: Som): ActionPlanItem[] {
  return getActionPlan(som).filter((item) => item.enabled !== false);
}

/** Return action targets indexed for replay and grouped by role/action. */
export function getActionPlanIndex(
  som: Som,
  options?: { enabledOnly?: boolean },
): ActionPlanIndex {
  const plan = options?.enabledOnly ? getEnabledActionPlan(som) : getActionPlan(som);
  const index: ActionPlanIndex = {
    byId: createActionPlanIndexMap(),
    byCacheKey: createActionPlanIndexMap(),
    byHtmlId: createActionPlanIndexMap(),
    byTestId: createActionPlanIndexMap(),
    byAccessKey: createActionPlanIndexMap(),
    byHref: createActionPlanIndexMap(),
    byLabel: createActionPlanIndexMap(),
    byRole: createActionPlanIndexMap(),
    byAction: createActionPlanIndexMap(),
  };
  for (const item of plan) {
    if (!hasOwnActionPlanKey(index.byId, item.id)) index.byId[item.id] = item;
    if (!hasOwnActionPlanKey(index.byCacheKey, item.cache_key)) {
      index.byCacheKey[item.cache_key] = item;
    }
    if (item.html_id && !hasOwnActionPlanKey(index.byHtmlId, item.html_id)) {
      index.byHtmlId[item.html_id] = item;
    }
    if (item.test_id && !hasOwnActionPlanKey(index.byTestId, item.test_id)) {
      index.byTestId[item.test_id] = item;
    }
    const normalizedTestId = normalizeTestId(item.test_id ?? '');
    if (normalizedTestId && !hasOwnActionPlanKey(index.byTestId, normalizedTestId)) {
      index.byTestId[normalizedTestId] = item;
    }
    if (item.accesskey) {
      for (const token of item.accesskey.split(/\s+/)) {
        const accessKey = token.trim().toLowerCase();
        if (accessKey && !hasOwnActionPlanKey(index.byAccessKey, accessKey)) {
          index.byAccessKey[accessKey] = item;
        }
      }
    }
    if (item.href) {
      const href = item.href.trim();
      if (href && !hasOwnActionPlanKey(index.byHref, href)) {
        index.byHref[href] = item;
      }
    }
    if (item.label && !hasOwnActionPlanKey(index.byLabel, item.label)) {
      index.byLabel[item.label] = item;
    }
    (index.byRole[item.role] ??= []).push(item);
    for (const action of item.actions) {
      (index.byAction[action] ??= []).push(item);
    }
  }
  return index;
}

/** Find a compact action target by id, cache key, HTML id, test id, access key, label, or explicit href lookup. */
export function findActionTarget(
  som: Som,
  value: string,
  options: ActionTargetLookupOptions = {},
): ActionPlanItem | undefined {
  if (!normalizeLabelText(value)) return undefined;
  const plan = options.enabledOnly ? getEnabledActionPlan(som) : getActionPlan(som);
  const index = getActionPlanIndex(som, { enabledOnly: options.enabledOnly });
  const by = options.by ?? 'auto';
  if (by === 'id') return index.byId[value];
  if (by === 'cache_key') return index.byCacheKey[value];
  if (by === 'html_id') return index.byHtmlId[value];
  if (by === 'test_id') {
    return findActionPlanItemByTestId(plan, value);
  }
  if (by === 'accesskey') return index.byAccessKey[value.trim().toLowerCase()];
  if (by === 'href') return index.byHref[value.trim()];
  if (by === 'label') {
    return (
      index.byLabel[value] ??
      plan.find(
        (item) =>
          item.label !== undefined &&
          normalizeLabelText(item.label).toLowerCase() === normalizeLabelText(value).toLowerCase(),
      )
    );
  }
  return (
    index.byId[value] ??
    index.byCacheKey[value] ??
    index.byHtmlId[value] ??
    index.byTestId[value] ??
    findActionPlanItemByTestId(plan, value) ??
    index.byAccessKey[value.trim().toLowerCase()] ??
    index.byHref[value.trim()] ??
    index.byLabel[value] ??
    plan.find(
      (item) =>
        item.label !== undefined &&
        normalizeLabelText(item.label).toLowerCase() === normalizeLabelText(value).toLowerCase(),
    )
  );
}

/** Find compact action targets whose href matches exactly or contains the query. */
export function findActionTargetsByHref(
  som: Som,
  href: string,
  options?: { exact?: boolean; enabledOnly?: boolean },
): ActionPlanItem[] {
  const needle = href.trim();
  if (!needle) return [];
  const plan = options?.enabledOnly ? getEnabledActionPlan(som) : getActionPlan(som);
  return plan.filter((item) => {
    if (!item.href) return false;
    const candidate = item.href.trim();
    return options?.exact ? candidate === needle : candidate.includes(needle);
  });
}

/** Find compact action targets by accessible label. */
export function findActionTargetsByLabel(
  som: Som,
  label: string,
  options?: { exact?: boolean; enabledOnly?: boolean },
): ActionPlanItem[] {
  const plan = options?.enabledOnly ? getEnabledActionPlan(som) : getActionPlan(som);
  const normalizedLabel = normalizeLabelText(label);
  if (!normalizedLabel) return [];
  if (options?.exact) {
    return plan.filter(
      (item) => item.label !== undefined && normalizeLabelText(item.label) === normalizedLabel,
    );
  }
  const lower = normalizedLabel.toLowerCase();
  return plan.filter(
    (item) => item.label && normalizeLabelText(item.label).toLowerCase().includes(lower),
  );
}

/** Find compact action targets by an exact access-key token. */
export function findActionTargetsByAccessKey(
  som: Som,
  key: string,
  options?: { enabledOnly?: boolean },
): ActionPlanItem[] {
  const normalizedKey = key.trim().toLowerCase();
  if (!normalizedKey) return [];
  const plan = options?.enabledOnly ? getEnabledActionPlan(som) : getActionPlan(som);
  return plan.filter((item) =>
    item.accesskey?.split(/\s+/).some((token) => token.toLowerCase() === normalizedKey),
  );
}

/** Find compact action targets by canonical SOM role or selector alias. */
export function findActionTargetsByRole(
  som: Som,
  role: ElementRole | string,
  options?: { enabledOnly?: boolean },
): ActionPlanItem[] {
  const normalizedRole = stripRolePrefix(role).replace(/[\s-]+/g, '_');
  const mediaSourceRole = MEDIA_TAG_ALIASES[normalizedRole];
  const plan = options?.enabledOnly ? getEnabledActionPlan(som) : getActionPlan(som);
  const headingLevel = parseHeadingLevelSelector(role);
  if (headingLevel !== undefined) {
    return plan.filter((item) => item.role === 'heading' && item.level === String(headingLevel));
  }
  if (mediaSourceRole) {
    return plan.filter((item) => sourceRoleMatches(item.source_role, mediaSourceRole));
  }
  if (normalizedRole in MEDIA_GROUP_ALIASES) {
    return plan.filter((item) => item.role === 'image' ||
      ['audio', 'video', 'canvas'].some((sourceRole) =>
        sourceRoleMatches(item.source_role, sourceRole),
      ));
  }
  if (normalizedRole === 'output' || normalizedRole === 'outputs') {
    return plan.filter((item) =>
      item.role === 'paragraph' && sourceRoleMatches(item.source_tag, 'output'),
    );
  }
  const currentToken = currentSelectorToken(normalizedRole);
  if (currentToken !== undefined) {
    return plan.filter((item) => currentValueMatches(item.current, currentToken));
  }
  if (['interactive', 'interactives', 'interactive_elements', 'interactive-elements']
    .includes(normalizedRole)) {
    return plan;
  }
  if (['time_input', 'time_inputs', 'time_control', 'time_controls', 'timecontrol', 'timecontrols',
    'time_picker', 'time_pickers', 'timepicker', 'timepickers']
    .includes(normalizedRole)) {
    return plan.filter((item) => item.role === 'text_input' &&
      sourceRoleMatches(item.input_type, 'time'));
  }
  if (normalizedRole === 'time' || normalizedRole === 'times') {
    return plan.filter((item) =>
      (item.role === 'paragraph' &&
        (sourceRoleMatches(item.source_tag, 'time') || sourceRoleMatches(item.source_role, 'time'))) ||
      (item.role === 'text_input' && sourceRoleMatches(item.input_type, 'time')),
    );
  }
  const sourceSpecificGroupRole = SOURCE_SPECIFIC_GROUP_ALIASES[normalizedRole];
  if (sourceSpecificGroupRole && plan.some(
    (item) => sourceRoleMatches(item.source_role, sourceSpecificGroupRole),
  )) {
    return plan.filter((item) => sourceRoleMatches(item.source_role, sourceSpecificGroupRole));
  }
  const canonicalRole = normalizeElementRole(role);
  return canonicalRole
    ? getActionPlanIndex(som, { enabledOnly: options?.enabledOnly }).byRole[canonicalRole] ?? []
    : [];
}

function stripRolePrefix(role: string): string {
  let normalized = normalizeSelectorText(role).toLowerCase();
  normalized = normalized.replace(/^selector(?:\s*[:=]|\s+)\s*/, '');
  return normalizeSelectorText(normalized.replace(/^role(?:\s*[:=]|\s+)\s*/, ''));
}

/** Find compact action targets that expose the requested action. */
export function findActionTargetsByAction(
  som: Som,
  action: string,
  options?: { enabledOnly?: boolean },
): ActionPlanItem[] {
  const normalizedAction = normalizeActionQuery(action);
  const index = getActionPlanIndex(som, { enabledOnly: options?.enabledOnly });
  const results = [...(index.byAction[normalizedAction] ?? [])];

  if (normalizedAction !== 'submit' && normalizedAction !== 'reset') {
    return results;
  }

  const seenIds = new Set(results.map((item) => item.id));
  const plan = options?.enabledOnly ? getEnabledActionPlan(som) : getActionPlan(som);
  for (const item of plan) {
    const buttonType = item.button_type?.toLowerCase();
    const matches = buttonType === normalizedAction ||
      (normalizedAction === 'submit' && buttonType === 'image');
    if (matches && !seenIds.has(item.id)) {
      results.push(item);
      seenIds.add(item.id);
    }
  }
  return results;
}

function normalizeActionQuery(action: string): string {
  let normalized = normalizeSelectorText(action).toLowerCase();
  const prefixed = /^(?:action|role)(?:\s*[:=]|\s+)(.*)$/.exec(normalized);
  if (prefixed) {
    normalized = normalizeSelectorText(prefixed[1]).toLowerCase();
  }
  return {
    clear_text: 'clear',
    'clear-text': 'clear',
    'clear text': 'clear',
    type_text: 'type',
    'type-text': 'type',
    'type text': 'type',
    select_option: 'select',
    'select-option': 'select',
    'select option': 'select',
  }[normalized] ?? normalized;
}

/** Find a compact action target by its SOM element id. */
export function findActionTargetById(
  som: Som,
  id: string,
  options: Pick<ActionTargetLookupOptions, 'enabledOnly'> = {},
): ActionPlanItem | undefined {
  return findActionTarget(som, id, { ...options, by: 'id' });
}

/** Find a compact action target by its deterministic cache key. */
export function findActionTargetByCacheKey(
  som: Som,
  cacheKey: string,
  options: Pick<ActionTargetLookupOptions, 'enabledOnly'> = {},
): ActionPlanItem | undefined {
  return findActionTarget(som, cacheKey, { ...options, by: 'cache_key' });
}

/** Find a compact action target by its original HTML id. */
export function findActionTargetByHtmlId(
  som: Som,
  htmlId: string,
  options: Pick<ActionTargetLookupOptions, 'enabledOnly'> = {},
): ActionPlanItem | undefined {
  return findActionTarget(som, htmlId, { ...options, by: 'html_id' });
}

/** Find a compact action target by its test locator attribute. */
export function findActionTargetByTestId(
  som: Som,
  testId: string,
  options: Pick<ActionTargetLookupOptions, 'enabledOnly'> = {},
): ActionPlanItem | undefined {
  return findActionTarget(som, testId, { ...options, by: 'test_id' });
}

/** Find the first compact action target exposing an exact access-key token. */
export function findActionTargetByAccessKey(
  som: Som,
  accessKey: string,
  options: Pick<ActionTargetLookupOptions, 'enabledOnly'> = {},
): ActionPlanItem | undefined {
  return findActionTarget(som, accessKey, { ...options, by: 'accesskey' });
}

/** Find the first compact action target with an exact href match. */
export function findActionTargetByHref(
  som: Som,
  href: string,
  options: Pick<ActionTargetLookupOptions, 'enabledOnly'> = {},
): ActionPlanItem | undefined {
  return findActionTarget(som, href, { ...options, by: 'href' });
}

/** Find the first compact action target by exact accessible label. */
export function findActionTargetByLabel(
  som: Som,
  label: string,
  options: Pick<ActionTargetLookupOptions, 'enabledOnly'> = {},
): ActionPlanItem | undefined {
  return findActionTarget(som, label, { ...options, by: 'label' });
}

function searchableTextParts(el: SomElement): string[] {
  const parts: string[] = [];
  if (el.text != null) {
    parts.push(el.text);
  }
  if (el.label != null) {
    parts.push(el.label);
  }
  for (const value of [
    el.attrs?.description,
    el.attrs?.alt,
    ...placeholderCandidates(el),
    el.attrs?.title,
    el.attrs?.value,
    el.attrs?.summary,
    el.attrs?.legend,
    el.attrs?.section_label,
    el.attrs?.aria?.label,
    el.attrs?.aria?.placeholder,
    el.attrs?.aria?.description,
    el.attrs?.aria?.valuetext,
    el.attrs?.aria?.roledescription,
  ]) {
    if (value) {
      parts.push(value);
    }
  }
  for (const item of el.attrs?.items ?? []) {
    if (item.text) {
      parts.push(item.text);
    }
  }
  for (const option of el.attrs?.options ?? []) {
    if (option.text) {
      parts.push(option.text);
    }
  }
  if (el.attrs?.caption) {
    parts.push(el.attrs.caption);
  }
  for (const header of el.attrs?.headers ?? []) {
    if (header) {
      parts.push(header);
    }
  }
  for (const row of (Array.isArray(el.attrs?.rows) ? el.attrs.rows : [])) {
    for (const cell of row) {
      if (cell) {
        parts.push(cell);
      }
    }
  }
  return parts;
}

function placeholderCandidates(el: SomElement): string[] {
  return [el.attrs?.placeholder, el.attrs?.aria?.placeholder].filter(
    (value): value is string => typeof value === 'string',
  );
}

/** Find all elements containing the given text (case-insensitive substring match by default). */
export function findByText(
  som: Som,
  text: string,
  options?: { exact?: boolean },
): SomElement[] {
  const normalizedText = normalizeLabelText(text);
  if (!normalizedText) return [];
  if (options?.exact) {
    return flatElements(som).filter((el) =>
      searchableTextParts(el).some((part) => normalizeLabelText(part) === normalizedText),
    );
  }
  const lower = normalizedText.toLowerCase();
  return flatElements(som).filter((el) =>
    searchableTextParts(el).some((part) => normalizeLabelText(part).toLowerCase().includes(lower)),
  );
}

/** Find all elements whose accessible label contains the given text. */
export function findByLabel(
  som: Som,
  label: string,
  options?: { exact?: boolean },
): SomElement[] {
  const all = flatElements(som);
  const normalizedLabel = normalizeLabelText(label);
  if (!normalizedLabel) return [];
  if (options?.exact) {
    return all.filter((el) =>
      labelCandidates(el).some((value) => normalizeLabelText(value) === normalizedLabel),
    );
  }
  const lower = normalizedLabel.toLowerCase();
  if (!lower) return [];
  return all.filter((el) =>
    labelCandidates(el).some((value) => normalizeLabelText(value).toLowerCase().includes(lower)),
  );
}

/** Find all elements whose native or ARIA placeholder contains the given text. */
export function findByPlaceholder(
  som: Som,
  placeholder: string,
  options?: { exact?: boolean },
): SomElement[] {
  const normalizedPlaceholder = normalizeLabelText(placeholder);
  if (!normalizedPlaceholder) return [];
  const lower = normalizedPlaceholder.toLowerCase();
  return flatElements(som).filter((el) => {
    return placeholderCandidates(el).some((value) => {
      const normalizedValue = normalizeLabelText(value);
      return options?.exact
        ? normalizedValue === normalizedPlaceholder
        : normalizedValue.toLowerCase().includes(lower);
    });
  });
}

/** Find all elements whose space-separated access-key tokens contain the given key. */
export function findByAccessKey(som: Som, key: string): SomElement[] {
  const normalizedKey = key.trim().toLowerCase();
  if (!normalizedKey) return [];
  return flatElements(som).filter((el) =>
    typeof el.attrs?.accesskey === 'string'
      ? el.attrs.accesskey.split(/\s+/).some((token) => token.toLowerCase() === normalizedKey)
      : false,
  );
}

/** Flatten all elements from all regions into a single array, recursively including children. */
export function flatElements(som: Som): SomElement[] {
  const result: SomElement[] = [];
  for (const region of som.regions) {
    collectElements(region.elements, result);
  }
  return result;
}

function collectElements(elements: SomElement[], result: SomElement[]): void {
  for (const el of elements) {
    result.push(el);
    if (el.children) {
      collectElements(el.children, result);
    }
    if (el.shadow) {
      collectElements(el.shadow.elements, result);
    }
  }
}

/**
 * Estimate the token count for a SOM document.
 * Uses the heuristic of ~4 bytes per token based on `meta.som_bytes`.
 */
export function getTokenEstimate(som: Som): number {
  return Math.ceil(som.meta.som_bytes / 4);
}

/** Return the ratio of source HTML bytes to serialized SOM bytes. */
export function getCompressionRatio(som: Som): number {
  if (som.meta.som_bytes === 0) return Infinity;
  return som.meta.html_bytes / som.meta.som_bytes;
}
