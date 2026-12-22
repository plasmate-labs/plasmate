import { accessSync, constants, statSync } from 'node:fs'
import { isAbsolute, join } from 'node:path'
import { createMCPClient, type MCPClientConfig } from '@ai-sdk/mcp'
import { Experimental_StdioMCPTransport } from '@ai-sdk/mcp/mcp-stdio'

/**
 * Options for createPlasmateTools
 */
export interface CreatePlasmateToolsOptions {
  /**
   * Path to the plasmate binary.
   * On macOS and Linux, checks absolute PLASMATE_INSTALL_DIR, PATH, ~/.local/bin and ~/.cargo/bin in order.
   */
  binary?: string
  /** Connect through this MCP transport instead of spawning a local binary. */
  transport?: MCPClientConfig['transport']
}

/**
 * The result returned by createPlasmateTools.
 * tools: ready-to-use tools for generateText / streamText
 * close: call this when done to close the connection or local subprocess
 */
export interface PlasmateTools {
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  tools: Record<string, any>
  close: () => Promise<void>
}

/**
 * Compact action target shape emitted by Plasmate SOM action-plan helpers.
 */
export interface PlasmateActionTarget {
  id?: string
  cache_key?: string
  role?: string
  label?: string
  html_id?: string
  text?: string
  actions?: string[]
  enabled?: boolean
  disabled?: boolean
  aria_disabled?: boolean
  inert?: boolean
  blocked_reason?: string
  required?: boolean
  readonly?: boolean
  description?: string
  autocomplete?: string
  inputmode?: string
  enterkeyhint?: string
  autocapitalize?: string
  dirname?: string
  form?: string
  form_action?: string
  form_method?: string
  form_target?: string
  form_enctype?: string
  form_novalidate?: boolean
  form_accept_charset?: string
  form_autocomplete?: string
  list?: string
  popovertarget?: string
  popovertargetaction?: string
  commandfor?: string
  command?: string
  popover?: string
  button_type?: string
  formaction?: string
  formmethod?: string
  formenctype?: string
  formtarget?: string
  formnovalidate?: boolean
  accesskey?: string
  title?: string
  source_role?: string
  test_id?: string
  spellcheck?: boolean | string
  draggable?: boolean | string
  minlength?: number | string
  maxlength?: number | string
  min?: number | string
  max?: number | string
  step?: number | string
  pattern?: string
  checked?: boolean | string
  expanded?: boolean
  pressed?: boolean
  selected?: boolean
  multiline?: boolean
  multiselectable?: boolean
  current?: boolean | string
  controls?: string
  haspopup?: boolean | string
  invalid?: boolean | string
  aria_placeholder?: string
  aria_autocomplete?: string
  aria_label?: string
  labelledby?: string
  describedby?: string
  active_descendant?: string
  errormessage?: string
  keyshortcuts?: string
  roledescription?: string
  grabbed?: boolean
  dropeffect?: string
  busy?: boolean
  live?: string
  atomic?: boolean
  relevant?: string
  owns?: string
  flowto?: string
  details?: string
  orientation?: string
  sort?: string
  level?: string
  posinset?: string
  setsize?: string
  valuemin?: string
  valuemax?: string
  valuenow?: string
  valuetext?: string
  href?: string
  target?: string
  rel?: string
  hreflang?: string
  type?: string
  referrerpolicy?: string
  download?: boolean | string
  input_type?: string
  value?: string
  name?: string
  accept?: string
  capture?: boolean | string
  multiple?: boolean
  selected_values?: string[]
  size?: number | string
  placeholder?: string
  group?: string
  [key: string]: unknown
}

/**
 * Minimal SOM element shape needed to derive Vercel AI action menus.
 */
export interface PlasmateSomElement {
  id?: string
  html_id?: string
  role?: string
  label?: string
  text?: string
  actions?: string[]
  attrs?: Record<string, unknown>
  children?: PlasmateSomElement[]
  shadow?: {
    elements?: PlasmateSomElement[]
  }
}

/**
 * Minimal SOM shape accepted by extractPlasmateActionTargets().
 */
export interface PlasmateSom {
  regions?: Array<{
    action?: string
    method?: string
    target?: string
    enctype?: string
    novalidate?: boolean
    accept_charset?: string
    autocomplete?: string
    elements?: PlasmateSomElement[]
  }>
}

/**
 * Options for preparing a compact action plan before prompting a model.
 */
export interface PreparePlasmateActionPlanOptions {
  /**
   * Keep unavailable targets in the returned menu.
   * Defaults to false so prompts only include targets that can be acted on.
   */
  includeUnavailable?: boolean

  /**
   * Maximum number of action targets to return after filtering.
   */
  maxTargets?: number
}

export interface PlasmateActionTargetIndex {
  by_id: Record<string, PlasmateActionTarget>
  by_cache_key: Record<string, PlasmateActionTarget>
  by_html_id: Record<string, PlasmateActionTarget>
  by_test_id: Record<string, PlasmateActionTarget>
  by_accesskey: Record<string, PlasmateActionTarget>
  by_role: Record<string, PlasmateActionTarget[]>
  by_action: Record<string, PlasmateActionTarget[]>
}

function createActionTargetIndexMap<T>(): Record<string, T> {
  // SOM identifiers come from page content and may collide with Object.prototype.
  return Object.create(null) as Record<string, T>
}

function accessKeyTokens(value: string): string[] {
  return value
    .trim()
    .split(/\s+/)
    .filter(Boolean)
    .map((token) => token.toLowerCase())
}

function normalizeLookupValue(value: string): string {
  return value.trim()
}

/**
 * System prompt guidance for Vercel AI SDK agents using Plasmate tools.
 *
 * Plasmate SOM responses expose action targets with stable element ids and
 * availability fields. Add this to your system prompt when your agent will
 * browse forms or reuse action plans across steps.
 */
export const plasmateActionGuidance =
  'Use Plasmate SOM element ids for browser actions. Treat action targets ' +
  'with enabled=false or blocked_reason as unavailable, and prefer ' +
  'cache_key, html_id, title, source_role, test_id, required, readonly, inert, value, target, rel, hreflang, type, referrerpolicy, download, name, accept, capture, multiple, selected_values, size, autocomplete, inputmode, enterkeyhint, autocapitalize, dirname, spellcheck, draggable, form, form_action, form_method, form_target, form_enctype, form_novalidate, form_accept_charset, form_autocomplete, button_type, formaction, formmethod, formenctype, formtarget, formnovalidate, list, popovertarget, popovertargetaction, commandfor, command, accesskey, aria_label, labelledby, describedby, aria_placeholder, aria_autocomplete, active_descendant, errormessage, keyshortcuts, roledescription, grabbed, dropeffect, busy, live, atomic, relevant, owns, flowto, details, multiline, multiselectable, orientation, sort, level, posinset, setsize, valuemin, valuemax, valuenow, valuetext, pattern, minlength, maxlength, min, max, step, invalid, description, placeholder, group, current, controls, and haspopup fields when choosing or reusing form controls.'

function compactString(value: unknown): string | undefined {
  return typeof value === 'string' && value.length > 0 ? value : undefined
}

function stableActionTargetParts(target: PlasmateActionTarget) {
  const parts = [
    compactString(target.id),
    compactString(target.role),
    compactString(target.label ?? target.text),
    [...(target.actions ?? [])].sort().join(',') || undefined,
    compactString(target.name),
    compactString(target.href),
    compactString(target.input_type),
    compactString(target.group),
    compactString(target.placeholder),
  ]

  const accessKey = compactString(target.accesskey)
  if (accessKey) parts.push(accessKey)
  return parts
}

function fnv1a32(input: string): string {
  let hash = 0x811c9dc5

  for (let index = 0; index < input.length; index += 1) {
    hash ^= input.charCodeAt(index)
    hash = Math.imul(hash, 0x01000193)
  }

  return (hash >>> 0).toString(16).padStart(8, '0')
}

/**
 * Return a deterministic key for caching or comparing action targets.
 */
export function getPlasmateActionTargetCacheKey(
  target: PlasmateActionTarget
): string {
  return `plasmate-action:v1:${fnv1a32(JSON.stringify(stableActionTargetParts(target)))}`
}

/**
 * Return whether a compact Plasmate action target is safe to offer for action.
 */
export function isPlasmateActionTargetAvailable(
  target: PlasmateActionTarget
): boolean {
  return (
    target.enabled !== false &&
    target.disabled !== true &&
    target.aria_disabled !== true &&
    target.inert !== true &&
    target.readonly !== true &&
    !target.blocked_reason
  )
}

/**
 * Normalize a compact Plasmate action target without mutating the caller value.
 */
export function normalizePlasmateActionTarget(
  target: PlasmateActionTarget
): PlasmateActionTarget {
  const normalizedTarget = { ...target }
  const label = target.label?.trim() || target.text?.trim()

  if (label) {
    normalizedTarget.label = label
  } else {
    delete normalizedTarget.label
  }

  const enabled = isPlasmateActionTargetAvailable(normalizedTarget)

  return {
    ...normalizedTarget,
    cache_key:
      target.cache_key ?? getPlasmateActionTargetCacheKey(normalizedTarget),
    enabled,
    ...(enabled
      ? {}
      : { blocked_reason: target.blocked_reason ?? (target.inert ? 'inert' : target.readonly ? 'readonly' : 'disabled') }),
  }
}

function collectSomElements(elements: readonly PlasmateSomElement[] = []) {
  const collected: PlasmateSomElement[] = []

  for (const element of elements) {
    collected.push(element)

    if (element.children?.length) {
      collected.push(...collectSomElements(element.children))
    }

    if (element.shadow?.elements?.length) {
      collected.push(...collectSomElements(element.shadow.elements))
    }
  }

  return collected
}

function copyStringAttr(
  item: PlasmateActionTarget,
  attrs: Record<string, unknown>,
  key: 'href' | 'target' | 'rel' | 'hreflang' | 'type' | 'referrerpolicy' | 'input_type' | 'value' | 'name' | 'accept' | 'placeholder' | 'description' | 'group' | 'autocomplete' | 'inputmode' | 'enterkeyhint' | 'autocapitalize' | 'dirname' | 'form' | 'list' | 'popovertarget' | 'popovertargetaction' | 'commandfor' | 'command' | 'popover' | 'button_type' | 'formaction' | 'formmethod' | 'formenctype' | 'formtarget' | 'accesskey' | 'html_id' | 'title' | 'source_role' | 'test_id' | 'pattern' | 'step'
) {
  if (typeof attrs[key] === 'string' && attrs[key].length > 0) {
    item[key] = attrs[key]
  }
}

function copyStringOrBooleanAttr(
  item: PlasmateActionTarget,
  attrs: Record<string, unknown>,
  key: 'download' | 'capture' | 'spellcheck' | 'draggable'
) {
  if (typeof attrs[key] === 'string' || typeof attrs[key] === 'boolean') {
    item[key] = attrs[key]
  }
}

function copyStringOrNumberAttr(
  item: PlasmateActionTarget,
  attrs: Record<string, unknown>,
  key: 'minlength' | 'maxlength' | 'min' | 'max' | 'size' | 'step'
) {
  if (typeof attrs[key] === 'string' || typeof attrs[key] === 'number') {
    item[key] = attrs[key]
  }
}

function copyFormContext(
  target: PlasmateActionTarget,
  region: NonNullable<PlasmateSom['regions']>[number]
) {
  if (typeof region.action === 'string' && region.action.length > 0) target.form_action = region.action
  if (typeof region.method === 'string' && region.method.length > 0) target.form_method = region.method
  if (typeof region.target === 'string' && region.target.length > 0) target.form_target = region.target
  if (typeof region.enctype === 'string' && region.enctype.length > 0) target.form_enctype = region.enctype
  if (typeof region.novalidate === 'boolean') target.form_novalidate = region.novalidate
  if (typeof region.accept_charset === 'string' && region.accept_charset.length > 0) target.form_accept_charset = region.accept_charset
  if (typeof region.autocomplete === 'string' && region.autocomplete.length > 0) target.form_autocomplete = region.autocomplete
}

/**
 * Extract compact action targets from a raw Plasmate SOM response.
 */
export function extractPlasmateActionTargets(
  som: PlasmateSom
): PlasmateActionTarget[] {
  return (som.regions ?? [])
    .flatMap((region) =>
      collectSomElements(region.elements ?? []).map((element) => ({ element, region }))
    )
    .filter(({ element }) => element.actions?.length)
    .map(({ element, region }) => {
      const attrs = element.attrs ?? {}
      const target: PlasmateActionTarget = {
        id: element.id,
        role: element.role,
        actions: element.actions,
        enabled: true,
      }
      const label = element.label?.trim() || element.text?.trim()

      if (label) target.label = label
      if (element.html_id) {
        target.html_id = element.html_id
      } else {
        copyStringAttr(target, attrs, 'html_id')
      }
      copyFormContext(target, region)
      copyStringAttr(target, attrs, 'href')
      copyStringAttr(target, attrs, 'target')
      copyStringAttr(target, attrs, 'rel')
      copyStringAttr(target, attrs, 'hreflang')
      copyStringAttr(target, attrs, 'type')
      copyStringAttr(target, attrs, 'referrerpolicy')
      copyStringOrBooleanAttr(target, attrs, 'download')
      copyStringAttr(target, attrs, 'input_type')
      copyStringAttr(target, attrs, 'value')
      copyStringAttr(target, attrs, 'name')
      copyStringAttr(target, attrs, 'accept')
      copyStringOrBooleanAttr(target, attrs, 'capture')
      if (Array.isArray(attrs.selected_values)) {
        target.selected_values = attrs.selected_values.filter((value): value is string => typeof value === 'string')
      }
      copyStringOrNumberAttr(target, attrs, 'size')
      copyStringAttr(target, attrs, 'autocomplete')
      copyStringAttr(target, attrs, 'inputmode')
      copyStringAttr(target, attrs, 'enterkeyhint')
      copyStringAttr(target, attrs, 'autocapitalize')
      copyStringAttr(target, attrs, 'dirname')
      copyStringAttr(target, attrs, 'form')
      copyStringAttr(target, attrs, 'list')
      copyStringAttr(target, attrs, 'popovertarget')
      copyStringAttr(target, attrs, 'popovertargetaction')
      copyStringAttr(target, attrs, 'commandfor')
      copyStringAttr(target, attrs, 'command')
      copyStringAttr(target, attrs, 'popover')
      copyStringAttr(target, attrs, 'button_type')
      copyStringAttr(target, attrs, 'formaction')
      copyStringAttr(target, attrs, 'formmethod')
      copyStringAttr(target, attrs, 'formenctype')
      copyStringAttr(target, attrs, 'formtarget')
      if (typeof attrs.formnovalidate === 'boolean') target.formnovalidate = attrs.formnovalidate
      copyStringAttr(target, attrs, 'accesskey')
      copyStringAttr(target, attrs, 'title')
      copyStringAttr(target, attrs, 'source_role')
      copyStringAttr(target, attrs, 'test_id')
      copyStringOrBooleanAttr(target, attrs, 'spellcheck')
      copyStringOrBooleanAttr(target, attrs, 'draggable')
      copyStringAttr(target, attrs, 'placeholder')
      copyStringOrNumberAttr(target, attrs, 'minlength')
      copyStringOrNumberAttr(target, attrs, 'maxlength')
      copyStringOrNumberAttr(target, attrs, 'min')
      copyStringOrNumberAttr(target, attrs, 'max')
      copyStringOrNumberAttr(target, attrs, 'step')
      copyStringAttr(target, attrs, 'pattern')
      copyStringAttr(target, attrs, 'description')
      copyStringAttr(target, attrs, 'group')

      if (typeof attrs.checked === 'boolean') {
        target.checked = attrs.checked
      } else {
        const aria = attrs.aria
        if (
          aria &&
          typeof aria === 'object' &&
          'checked' in aria
        ) {
          const checked = (aria as Record<string, unknown>).checked
          if (typeof checked === 'boolean' || typeof checked === 'string') {
            target.checked = checked
          }
        }
      }
      const aria = attrs.aria
      if (aria && typeof aria === 'object') {
        const ariaDisabled = (aria as Record<string, unknown>).disabled
        if (typeof ariaDisabled === 'boolean') {
          target.disabled = ariaDisabled
          if (ariaDisabled) {
            target.enabled = false
            target.blocked_reason = 'disabled'
          }
        }
        for (const stateKey of ['expanded', 'pressed', 'selected', 'multiline', 'multiselectable'] as const) {
          const stateValue = (aria as Record<string, unknown>)[stateKey]
          if (typeof stateValue === 'boolean') {
            target[stateKey] = stateValue
          }
        }
        const ariaReadonly = (aria as Record<string, unknown>).readonly
        if (typeof ariaReadonly === 'boolean' && typeof attrs.readonly !== 'boolean') {
          target.readonly = ariaReadonly
        }
        const current = (aria as Record<string, unknown>).current
        if (typeof current === 'boolean' || typeof current === 'string') {
          target.current = current
        }
        const controls = (aria as Record<string, unknown>).controls
        if (typeof controls === 'string' && controls.length > 0) {
          target.controls = controls
        }
        const haspopup = (aria as Record<string, unknown>).haspopup
        if (typeof haspopup === 'boolean' || typeof haspopup === 'string') {
          target.haspopup = haspopup
        }
        const invalid = (aria as Record<string, unknown>).invalid
        if (typeof invalid === 'boolean' || typeof invalid === 'string') {
          target.invalid = invalid
        }
        const ariaPlaceholder = (aria as Record<string, unknown>).placeholder
        if (typeof ariaPlaceholder === 'string' && ariaPlaceholder.length > 0) {
          target.aria_placeholder = ariaPlaceholder
        }
        const ariaAutocomplete = (aria as Record<string, unknown>).autocomplete
        if (typeof ariaAutocomplete === 'string' && ariaAutocomplete.length > 0) {
          target.aria_autocomplete = ariaAutocomplete
        }
        const ariaLabel = (aria as Record<string, unknown>).label
        if (typeof ariaLabel === 'string' && ariaLabel.length > 0) {
          target.aria_label = ariaLabel
        }
        const labelledby = (aria as Record<string, unknown>).labelledby
        if (typeof labelledby === 'string' && labelledby.length > 0) {
          target.labelledby = labelledby
        }
        const describedby = (aria as Record<string, unknown>).describedby
        if (typeof describedby === 'string' && describedby.length > 0) {
          target.describedby = describedby
        }
        const activeDescendant = (aria as Record<string, unknown>).active_descendant
        if (typeof activeDescendant === 'string' && activeDescendant.length > 0) {
          target.active_descendant = activeDescendant
        }
        const errorMessage = (aria as Record<string, unknown>).errormessage
        if (typeof errorMessage === 'string' && errorMessage.length > 0) {
          target.errormessage = errorMessage
        }
        const keyshortcuts = (aria as Record<string, unknown>).keyshortcuts
        if (typeof keyshortcuts === 'string' && keyshortcuts.length > 0) {
          target.keyshortcuts = keyshortcuts
        }
        const roledescription = (aria as Record<string, unknown>).roledescription
        if (typeof roledescription === 'string' && roledescription.length > 0) {
          target.roledescription = roledescription
        }
        const busy = (aria as Record<string, unknown>).busy
        if (typeof busy === 'boolean') {
          target.busy = busy
        }
        const live = (aria as Record<string, unknown>).live
        if (typeof live === 'string' && live.length > 0) {
          target.live = live
        }
        const atomic = (aria as Record<string, unknown>).atomic
        if (typeof atomic === 'boolean') {
          target.atomic = atomic
        }
        const relevant = (aria as Record<string, unknown>).relevant
        if (typeof relevant === 'string' && relevant.length > 0) {
          target.relevant = relevant
        }
        const owns = (aria as Record<string, unknown>).owns
        if (typeof owns === 'string' && owns.length > 0) {
          target.owns = owns
        }
        const flowto = (aria as Record<string, unknown>).flowto
        if (typeof flowto === 'string' && flowto.length > 0) {
          target.flowto = flowto
        }
        const details = (aria as Record<string, unknown>).details
        if (typeof details === 'string' && details.length > 0) {
          target.details = details
        }
        for (const stateKey of [
          'orientation',
          'sort',
          'level',
          'posinset',
          'setsize',
          'valuemin',
          'valuemax',
          'valuenow',
          'valuetext',
        ] as const) {
          const stateValue = (aria as Record<string, unknown>)[stateKey]
          if (typeof stateValue === 'string' && stateValue.length > 0) {
            target[stateKey] = stateValue
          }
        }
        const grabbed = (aria as Record<string, unknown>).grabbed
        if (typeof grabbed === 'boolean') {
          target.grabbed = grabbed
        }
        const dropeffect = (aria as Record<string, unknown>).dropeffect
        if (typeof dropeffect === 'string' && dropeffect.length > 0) {
          target.dropeffect = dropeffect
        }
      }

      if (typeof attrs.required === 'boolean') {
        target.required = attrs.required
      }
      if (typeof attrs.multiple === 'boolean') {
        target.multiple = attrs.multiple
      }

      if (typeof attrs.readonly === 'boolean') {
        target.readonly = attrs.readonly
      }

      if (typeof attrs.disabled === 'boolean') {
        target.disabled = attrs.disabled
        if (attrs.disabled) {
          target.enabled = false
          target.blocked_reason = 'disabled'
        }
      }
      if (typeof attrs.aria_disabled === 'boolean') {
        target.aria_disabled = attrs.aria_disabled
        if (attrs.aria_disabled) {
          target.enabled = false
          target.blocked_reason = 'aria-disabled'
        }
      }
      if (typeof attrs.inert === 'boolean') {
        target.inert = attrs.inert
        if (attrs.inert) {
          target.enabled = false
          target.blocked_reason = 'inert'
        }
      } else if (target.enabled !== false && attrs.readonly === true) {
        target.enabled = false
        target.blocked_reason = 'readonly'
      }

      return normalizePlasmateActionTarget(target)
    })
}

/**
 * Prepare a compact action menu for Vercel AI SDK prompts or cached workflows.
 */
export function preparePlasmateActionPlan(
  targets: readonly PlasmateActionTarget[],
  options: PreparePlasmateActionPlanOptions = {}
): PlasmateActionTarget[] {
  const prepared = targets
    .map(normalizePlasmateActionTarget)
    .filter(
      (target) =>
        options.includeUnavailable || isPlasmateActionTargetAvailable(target)
    )

  if (typeof options.maxTargets === 'number' && options.maxTargets >= 0) {
    return prepared.slice(0, options.maxTargets)
  }

  return prepared
}

/**
 * Return action targets indexed by replay-friendly identifiers.
 */
export function indexPlasmateActionTargets(
  targets: readonly PlasmateActionTarget[],
  options: PreparePlasmateActionPlanOptions = {}
): PlasmateActionTargetIndex {
  const index: PlasmateActionTargetIndex = {
    by_id: createActionTargetIndexMap(),
    by_cache_key: createActionTargetIndexMap(),
    by_html_id: createActionTargetIndexMap(),
    by_test_id: createActionTargetIndexMap(),
    by_accesskey: createActionTargetIndexMap(),
    by_role: createActionTargetIndexMap(),
    by_action: createActionTargetIndexMap(),
  }

  for (const target of preparePlasmateActionPlan(targets, options)) {
    if (
      typeof target.id === 'string' &&
      !Object.prototype.hasOwnProperty.call(index.by_id, target.id)
    ) {
      index.by_id[target.id] = target
    }
    if (
      typeof target.cache_key === 'string' &&
      !Object.prototype.hasOwnProperty.call(index.by_cache_key, target.cache_key)
    ) {
      index.by_cache_key[target.cache_key] = target
    }
    if (
      typeof target.html_id === 'string' &&
      !Object.prototype.hasOwnProperty.call(index.by_html_id, target.html_id)
    ) {
      index.by_html_id[target.html_id] = target
    }
    if (
      typeof target.test_id === 'string' &&
      !Object.prototype.hasOwnProperty.call(index.by_test_id, target.test_id)
    ) {
      index.by_test_id[target.test_id] = target
    }
    if (typeof target.accesskey === 'string') {
      for (const token of accessKeyTokens(target.accesskey)) {
        if (!Object.prototype.hasOwnProperty.call(index.by_accesskey, token)) {
          index.by_accesskey[token] = target
        }
      }
    }
    if (typeof target.role === 'string') {
      index.by_role[target.role] ??= []
      index.by_role[target.role].push(target)
    }
    if (Array.isArray(target.actions)) {
      for (const action of target.actions) {
        if (typeof action !== 'string') continue
        index.by_action[action] ??= []
        index.by_action[action].push(target)
      }
    }
  }

  return index
}

/**
 * Find one action target by id, cache key, HTML id, or test id.
 */
export function findPlasmateActionTarget(
  targets: readonly PlasmateActionTarget[],
  value: string,
  options: PreparePlasmateActionPlanOptions & {
    by?: 'auto' | 'id' | 'cache_key' | 'html_id' | 'test_id' | 'accesskey'
  } = {}
): PlasmateActionTarget | undefined {
  const index = indexPlasmateActionTargets(targets, options)
  const by = options.by ?? 'auto'
  const normalizedValue = normalizeLookupValue(value)
  if (by === 'cache_key') return index.by_cache_key[normalizedValue]
  if (by === 'html_id') return index.by_html_id[normalizedValue]
  if (by === 'test_id') return index.by_test_id[normalizedValue]
  if (by === 'accesskey') return index.by_accesskey[normalizedValue.toLowerCase()]
  if (by === 'auto') {
    return (
      index.by_id[normalizedValue] ??
      index.by_cache_key[normalizedValue] ??
      index.by_html_id[normalizedValue] ??
      index.by_test_id[normalizedValue] ??
      index.by_accesskey[normalizedValue.toLowerCase()]
    )
  }
  return index.by_id[normalizedValue]
}

/**
 * Return action targets whose space-separated access-key tokens contain key.
 * Matching ignores surrounding whitespace and letter case.
 */
export function findPlasmateActionTargetsByAccessKey(
  targets: readonly PlasmateActionTarget[],
  key: string,
  options: PreparePlasmateActionPlanOptions = {}
): PlasmateActionTarget[] {
  const normalizedKey = key.trim().toLowerCase()
  if (!normalizedKey) return []
  return preparePlasmateActionPlan(targets, options).filter(
    (target) =>
      typeof target.accesskey === 'string' &&
      accessKeyTokens(target.accesskey).includes(normalizedKey)
  )
}

/**
 * Return action targets whose SOM role matches exactly.
 */
export function findPlasmateActionTargetsByRole(
  targets: readonly PlasmateActionTarget[],
  role: string,
  options: PreparePlasmateActionPlanOptions = {}
): PlasmateActionTarget[] {
  return [...(indexPlasmateActionTargets(targets, options).by_role[role] ?? [])]
}

/**
 * Return action targets that expose the requested action.
 */
export function findPlasmateActionTargetsByAction(
  targets: readonly PlasmateActionTarget[],
  action: string,
  options: PreparePlasmateActionPlanOptions = {}
): PlasmateActionTarget[] {
  return [...(indexPlasmateActionTargets(targets, options).by_action[action] ?? [])]
}

/**
 * Format a compact action menu for a model prompt or trace log.
 */
export function formatPlasmateActionPlan(
  targets: readonly PlasmateActionTarget[],
  options: PreparePlasmateActionPlanOptions = {}
): string {
  return preparePlasmateActionPlan(targets, options)
    .map((target) => {
      const id = target.id ? `[${target.id}] ` : ''
      const cacheKey = target.cache_key ? ` [cache_key=${target.cache_key}]` : ''
      const htmlId = target.html_id ? ` [html_id=${target.html_id}]` : ''
      const href = target.href ? ` [href=${target.href}]` : ''
      const hreflang = target.hreflang ? ` [hreflang=${target.hreflang}]` : ''
      const referrerpolicy = target.referrerpolicy
        ? ` [referrerpolicy=${target.referrerpolicy}]`
        : ''
      const role = target.role ?? 'target'
      const name = target.label ?? target.text ?? ''
      const actions = target.actions?.length
        ? ` (${target.actions.join(',')})`
        : ''
      const state = target.enabled === false ? ' [blocked]' : ' [enabled]'
      const blockedReason = target.blocked_reason
        ? ` [blocked_reason=${target.blocked_reason}]`
        : ''
      const required = target.required ? ' [required]' : ''
      const readonly = target.readonly ? ' [readonly]' : ''
      const inert = target.inert ? ' [inert]' : ''
      const linkTarget = target.target ? ` [target=${target.target}]` : ''
      const rel = target.rel ? ` [rel=${target.rel}]` : ''
      const download =
        typeof target.download !== 'undefined' ? ` [download=${target.download}]` : ''
      const inputType = target.input_type ? ` [type=${target.input_type}]` : ''
      const value = target.value ? ` [value=${target.value}]` : ''
      const nameAttr = target.name ? ` [name=${target.name}]` : ''
      const accept = target.accept ? ` [accept=${target.accept}]` : ''
      const capture =
        typeof target.capture !== 'undefined' ? ` [capture=${target.capture}]` : ''
      const multiple =
        typeof target.multiple !== 'undefined' ? ` [multiple=${target.multiple}]` : ''
      const selectedValues =
        target.selected_values?.length ? ` [selected_values=${target.selected_values.join(',')}]` : ''
      const size =
        typeof target.size !== 'undefined' ? ` [size=${target.size}]` : ''
      const autocomplete = target.autocomplete
        ? ` [autocomplete=${target.autocomplete}]`
        : ''
      const inputmode = target.inputmode
        ? ` [inputmode=${target.inputmode}]`
        : ''
      const enterkeyhint = target.enterkeyhint
        ? ` [enterkeyhint=${target.enterkeyhint}]`
        : ''
      const autocapitalize = target.autocapitalize
        ? ` [autocapitalize=${target.autocapitalize}]`
        : ''
      const dirname = target.dirname ? ` [dirname=${target.dirname}]` : ''
      const form = target.form ? ` [form=${target.form}]` : ''
      const formAction = target.form_action ? ` [form_action=${target.form_action}]` : ''
      const formMethod = target.form_method ? ` [form_method=${target.form_method}]` : ''
      const formTarget = target.form_target ? ` [form_target=${target.form_target}]` : ''
      const formEnctype = target.form_enctype ? ` [form_enctype=${target.form_enctype}]` : ''
      const formNoValidate =
        typeof target.form_novalidate !== 'undefined' ? ` [form_novalidate=${target.form_novalidate}]` : ''
      const formAcceptCharset = target.form_accept_charset
        ? ` [form_accept_charset=${target.form_accept_charset}]`
        : ''
      const formAutocomplete = target.form_autocomplete
        ? ` [form_autocomplete=${target.form_autocomplete}]`
        : ''
      const list = target.list ? ` [list=${target.list}]` : ''
      const popovertarget = target.popovertarget
        ? ` [popovertarget=${target.popovertarget}]`
        : ''
      const popovertargetaction = target.popovertargetaction
        ? ` [popovertargetaction=${target.popovertargetaction}]`
        : ''
      const commandfor = target.commandfor
        ? ` [commandfor=${target.commandfor}]`
        : ''
      const command = target.command ? ` [command=${target.command}]` : ''
      const popover = target.popover ? ` [popover=${target.popover}]` : ''
      const buttonType = target.button_type ? ` [button_type=${target.button_type}]` : ''
      const submitFormAction = target.formaction ? ` [formaction=${target.formaction}]` : ''
      const submitFormMethod = target.formmethod ? ` [formmethod=${target.formmethod}]` : ''
      const submitFormEnctype = target.formenctype ? ` [formenctype=${target.formenctype}]` : ''
      const submitFormTarget = target.formtarget ? ` [formtarget=${target.formtarget}]` : ''
      const submitNoValidate =
        typeof target.formnovalidate !== 'undefined' ? ` [formnovalidate=${target.formnovalidate}]` : ''
      const accesskey = target.accesskey
        ? ` [accesskey=${target.accesskey}]`
        : ''
      const title = target.title ? ` [title=${target.title}]` : ''
      const sourceRole = target.source_role ? ` [source_role=${target.source_role}]` : ''
      const testId = target.test_id ? ` [test_id=${target.test_id}]` : ''
      const spellcheck =
        typeof target.spellcheck !== 'undefined' ? ` [spellcheck=${target.spellcheck}]` : ''
      const draggable =
        typeof target.draggable !== 'undefined' ? ` [draggable=${target.draggable}]` : ''
      const placeholder = target.placeholder
        ? ` [placeholder=${target.placeholder}]`
        : ''
      const minlength =
        typeof target.minlength !== 'undefined' ? ` [minlength=${target.minlength}]` : ''
      const maxlength =
        typeof target.maxlength !== 'undefined' ? ` [maxlength=${target.maxlength}]` : ''
      const min = typeof target.min !== 'undefined' ? ` [min=${target.min}]` : ''
      const max = typeof target.max !== 'undefined' ? ` [max=${target.max}]` : ''
      const step =
        typeof target.step !== 'undefined' ? ` [step=${target.step}]` : ''
      const pattern = target.pattern ? ` [pattern=${target.pattern}]` : ''
      const checked =
        typeof target.checked !== 'undefined' ? ` [checked=${target.checked}]` : ''
      const expanded =
        typeof target.expanded !== 'undefined' ? ` [expanded=${target.expanded}]` : ''
      const pressed =
        typeof target.pressed !== 'undefined' ? ` [pressed=${target.pressed}]` : ''
      const selected =
        typeof target.selected !== 'undefined' ? ` [selected=${target.selected}]` : ''
      const multiline =
        typeof target.multiline !== 'undefined' ? ` [multiline=${target.multiline}]` : ''
      const multiselectable =
        typeof target.multiselectable !== 'undefined' ? ` [multiselectable=${target.multiselectable}]` : ''
      const current =
        typeof target.current !== 'undefined' ? ` [current=${target.current}]` : ''
      const controls = target.controls ? ` [controls=${target.controls}]` : ''
      const haspopup =
        typeof target.haspopup !== 'undefined' ? ` [haspopup=${target.haspopup}]` : ''
      const invalid =
        typeof target.invalid !== 'undefined' ? ` [invalid=${target.invalid}]` : ''
      const ariaAutocomplete = target.aria_autocomplete
        ? ` [aria_autocomplete=${target.aria_autocomplete}]`
        : ''
      const ariaPlaceholder = target.aria_placeholder
        ? ` [aria_placeholder=${target.aria_placeholder}]`
        : ''
      const ariaLabel = target.aria_label ? ` [aria_label=${target.aria_label}]` : ''
      const labelledby = target.labelledby ? ` [labelledby=${target.labelledby}]` : ''
      const describedby = target.describedby ? ` [describedby=${target.describedby}]` : ''
      const activeDescendant = target.active_descendant
        ? ` [active_descendant=${target.active_descendant}]`
        : ''
      const errorMessage = target.errormessage
        ? ` [errormessage=${target.errormessage}]`
        : ''
      const keyshortcuts = target.keyshortcuts
        ? ` [keyshortcuts=${target.keyshortcuts}]`
        : ''
      const roledescription = target.roledescription
        ? ` [roledescription=${target.roledescription}]`
        : ''
      const grabbed =
        typeof target.grabbed !== 'undefined' ? ` [grabbed=${target.grabbed}]` : ''
      const dropeffect = target.dropeffect ? ` [dropeffect=${target.dropeffect}]` : ''
      const busy =
        typeof target.busy !== 'undefined' ? ` [busy=${target.busy}]` : ''
      const live = target.live ? ` [live=${target.live}]` : ''
      const atomic =
        typeof target.atomic !== 'undefined' ? ` [atomic=${target.atomic}]` : ''
      const relevant = target.relevant ? ` [relevant=${target.relevant}]` : ''
      const owns = target.owns ? ` [owns=${target.owns}]` : ''
      const flowto = target.flowto ? ` [flowto=${target.flowto}]` : ''
      const details = target.details ? ` [details=${target.details}]` : ''
      const orientation = target.orientation ? ` [orientation=${target.orientation}]` : ''
      const sort = target.sort ? ` [sort=${target.sort}]` : ''
      const level = target.level ? ` [level=${target.level}]` : ''
      const posinset = target.posinset ? ` [posinset=${target.posinset}]` : ''
      const setsize = target.setsize ? ` [setsize=${target.setsize}]` : ''
      const valuemin = target.valuemin ? ` [valuemin=${target.valuemin}]` : ''
      const valuemax = target.valuemax ? ` [valuemax=${target.valuemax}]` : ''
      const valuenow = target.valuenow ? ` [valuenow=${target.valuenow}]` : ''
      const valuetext = target.valuetext ? ` [valuetext=${target.valuetext}]` : ''
      const group = target.group ? ` [group=${target.group}]` : ''
      const description = target.description
        ? ` [description=${target.description}]`
        : ''

      return `${id}${role}${name ? ` "${name}"` : ''}${actions}${state}${cacheKey}${htmlId}${href}${hreflang}${referrerpolicy}${blockedReason}${required}${readonly}${inert}${linkTarget}${rel}${download}${inputType}${value}${nameAttr}${accept}${capture}${multiple}${selectedValues}${size}${autocomplete}${inputmode}${enterkeyhint}${autocapitalize}${dirname}${form}${formAction}${formMethod}${formTarget}${formEnctype}${formNoValidate}${formAcceptCharset}${formAutocomplete}${list}${popovertarget}${popovertargetaction}${commandfor}${command}${popover}${buttonType}${submitFormAction}${submitFormMethod}${submitFormEnctype}${submitFormTarget}${submitNoValidate}${accesskey}${title}${sourceRole}${testId}${spellcheck}${draggable}${placeholder}${minlength}${maxlength}${min}${max}${step}${pattern}${checked}${expanded}${pressed}${selected}${multiline}${multiselectable}${current}${controls}${haspopup}${invalid}${ariaLabel}${labelledby}${describedby}${ariaPlaceholder}${ariaAutocomplete}${activeDescendant}${errorMessage}${keyshortcuts}${roledescription}${grabbed}${dropeffect}${busy}${live}${atomic}${relevant}${owns}${flowto}${details}${orientation}${sort}${level}${posinset}${setsize}${valuemin}${valuemax}${valuenow}${valuetext}${group}${description}`
    })
    .join('\n')
}

/**
 * Create Plasmate browser tools for use with the Vercel AI SDK.
 *
 * Uses the supplied transport or starts `plasmate mcp` and returns tools
 * ready for use with `generateText`, `streamText`, etc.
 *
 * @example AI SDK 6 with @ai-sdk/openai 3 and OPENAI_API_KEY configured
 * ```ts
 * import { createPlasmateTools } from '@plasmate/ai'
 * import { generateText, stepCountIs } from 'ai'
 * import { openai } from '@ai-sdk/openai'
 *
 * const { tools, close } = await createPlasmateTools()
 * try {
 *   const { text } = await generateText({
 *     model: openai('gpt-4o'),
 *     tools,
 *     stopWhen: stepCountIs(5),
 *     prompt: 'Use fetch_page to summarize https://plasmate.app',
 *   })
 *   console.log(text)
 * } finally {
 *   await close()
 * }
 * ```
 */
export async function createPlasmateTools(
  options: CreatePlasmateToolsOptions = {}
): Promise<PlasmateTools> {
  if (options.transport && options.binary !== undefined) {
    throw new Error('Specify either transport or binary, not both')
  }
  const client = options.transport
    ? await createMCPClient({ transport: options.transport })
    : await startLocalClient(options.binary)

  const tools = await client.tools().catch(async error => {
    // Discovery failed before the caller received a close handle.
    await client.close().catch(() => {})
    throw error
  })

  return {
    tools,
    close: () => client.close(),
  }
}

function defaultBinary(): string {
  if (process.platform === 'win32') return 'plasmate'
  const { HOME, PATH, PLASMATE_INSTALL_DIR } = process.env
  if (PLASMATE_INSTALL_DIR && isAbsolute(PLASMATE_INSTALL_DIR)) {
    return join(PLASMATE_INSTALL_DIR, 'plasmate')
  }
  if (!HOME || !isAbsolute(HOME)) return 'plasmate'

  // The stdio transport inherits PATH from the parent even with a custom env.
  // Keep native command lookup when PATH already supplies an executable.
  const executable = (path: string) => {
    try {
      accessSync(path, constants.X_OK)
      return statSync(path).isFile()
    } catch {
      return false
    }
  }
  const dirs = (PATH ?? '/usr/bin:/bin').split(':')
  if (dirs.some(dir => executable(join(dir, 'plasmate')))) return 'plasmate'
  const local = join(HOME, '.local', 'bin', 'plasmate')
  if (executable(local)) return local
  const cargo = join(HOME, '.cargo', 'bin', 'plasmate')
  return executable(cargo) ? cargo : 'plasmate'
}

async function startLocalClient(binary = defaultBinary()) {
  let transport: Experimental_StdioMCPTransport

  try {
    transport = new Experimental_StdioMCPTransport({
      command: binary,
      args: ['mcp'],
    })
  } catch (err) {
    throw new Error(
      `Failed to create Plasmate MCP transport (binary: "${binary}").\n` +
        `Make sure plasmate is installed: https://docs.plasmate.app/install\n` +
        `Original error: ${err instanceof Error ? err.message : String(err)}`
    )
  }

  try {
    return await createMCPClient({ transport })
  } catch (err) {
    throw new Error(
      `Failed to start Plasmate MCP server (binary: "${binary}").\n` +
        `Make sure plasmate is installed: https://docs.plasmate.app/install\n` +
        `Original error: ${err instanceof Error ? err.message : String(err)}`
    )
  }
}
