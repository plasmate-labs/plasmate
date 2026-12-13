/**
 * TypeScript types for the SOM (Semantic Object Model) specification v1.0.
 *
 * Generated from specs/som-schema.json — do not edit by hand.
 */

// ---- Enums ----

export type RegionRole =
  | 'navigation'
  | 'main'
  | 'aside'
  | 'header'
  | 'footer'
  | 'form'
  | 'dialog'
  | 'content';

export type ElementRole =
  | 'link'
  | 'button'
  | 'text_input'
  | 'textarea'
  | 'select'
  | 'checkbox'
  | 'radio'
  | 'heading'
  | 'image'
  | 'list'
  | 'table'
  | 'paragraph'
  | 'section'
  | 'group'
  | 'separator'
  | 'details'
  | 'iframe';

export type ElementAction = 'click' | 'type' | 'clear' | 'select' | 'toggle';

export type SemanticHint =
  | 'active'
  | 'badge'
  | 'card'
  | 'collapsed'
  | 'danger'
  | 'disabled'
  | 'error'
  | 'expanded'
  | 'hero'
  | 'hidden'
  | 'large'
  | 'loading'
  | 'modal'
  | 'notification'
  | 'primary'
  | 'required'
  | 'secondary'
  | 'selected'
  | 'small'
  | 'sticky'
  | 'success'
  | 'warning';

// ---- Sub-types ----

export interface SelectOption {
  value: string;
  text: string;
  selected?: boolean;
  disabled?: boolean;
  group?: string;
}

export interface ListItem {
  text: string;
}

export interface SomElementAttrs {
  href?: string;
  target?: string;
  rel?: string;
  hreflang?: string;
  type?: string;
  referrerpolicy?: string;
  download?: boolean | string;
  input_type?: string;
  value?: string;
  placeholder?: string;
  required?: boolean;
  readonly?: boolean;
  disabled?: boolean;
  aria_disabled?: boolean;
  inert?: boolean;
  checked?: boolean;
  group?: string;
  multiple?: boolean;
  options?: SelectOption[];
  selected_values?: string[];
  size?: number | string;
  level?: number;
  alt?: string;
  src?: string;
  srcset?: string;
  sizes?: string;
  ordered?: boolean;
  items?: ListItem[];
  headers?: string[];
  /** Table rows, or the numeric/string row count emitted for a textarea. */
  rows?: string[][] | number | string;
  /** The numeric/string column count emitted for a textarea. */
  cols?: number | string;
  caption?: string;
  section_label?: string;
  legend?: string;
  open?: boolean;
  summary?: string;
  contenteditable?: boolean | string;
  tabindex?: number | string;
  accesskey?: string;
  title?: string;
  /** Internal compiler hint for source-facing selectors such as `time`. */
  source_tag?: string;
  source_role?: string;
  test_id?: string;
  spellcheck?: boolean | string;
  draggable?: boolean | string;
  name?: string;
  accept?: string;
  capture?: boolean | string;
  autocomplete?: string;
  inputmode?: string;
  enterkeyhint?: string;
  autocapitalize?: string;
  dirname?: string;
  form?: string;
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
  minlength?: number | string;
  maxlength?: number | string;
  min?: number | string;
  max?: number | string;
  step?: number | string;
  pattern?: string;
  description?: string;
  aria?: AriaState;
  has_srcdoc?: boolean;
  srcdoc_preview?: string;
  sandbox?: string;
  allow?: string;
  width?: string;
  height?: string;
}

export interface AriaState {
  expanded?: boolean;
  selected?: boolean;
  checked?: boolean | string;
  readonly?: boolean;
  disabled?: boolean;
  current?: boolean | string;
  pressed?: boolean;
  hidden?: boolean;
  controls?: string;
  haspopup?: boolean | string;
  invalid?: boolean | string;
  placeholder?: string;
  autocomplete?: string;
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
  multiline?: boolean;
  multiselectable?: boolean;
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
  label?: string;
  braillelabel?: string;
  description?: string;
  labelledby?: string;
  describedby?: string;
}

export interface SomShadowRoot {
  mode: 'open' | 'closed' | string;
  elements: SomElement[];
}

export interface LinkElement {
  rel: string;
  href: string;
  type?: string;
  hreflang?: string;
}

// ---- Core types ----

export interface SomElement {
  id: string;
  role: ElementRole;
  html_id?: string;
  text?: string;
  label?: string;
  actions?: ElementAction[];
  attrs?: SomElementAttrs;
  children?: SomElement[];
  hints?: SemanticHint[];
  shadow?: SomShadowRoot;
}

export interface SomRegion {
  id: string;
  role: RegionRole;
  label?: string;
  action?: string;
  method?: string;
  target?: string;
  enctype?: string;
  novalidate?: boolean;
  accept_charset?: string;
  autocomplete?: string;
  elements: SomElement[];
}

export interface SomMeta {
  html_bytes: number;
  som_bytes: number;
  element_count: number;
  interactive_count: number;
}

export interface StructuredData {
  json_ld?: Record<string, unknown>[];
  open_graph?: Record<string, string>;
  twitter_card?: Record<string, string>;
  meta?: Record<string, string>;
  links?: LinkElement[];
}

export interface Som {
  som_version: string;
  url: string;
  title: string;
  lang: string;
  regions: SomRegion[];
  meta: SomMeta;
  structured_data?: StructuredData;
}
