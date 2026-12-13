import assert from 'node:assert/strict'
import { readFile } from 'node:fs/promises'

import {
  extractPlasmateActionTargets,
  findPlasmateActionTarget,
  findPlasmateActionTargetsByAccessKey,
  findPlasmateActionTargetsByAction,
  findPlasmateActionTargetsByRole,
  formatPlasmateActionPlan,
  getPlasmateActionTargetCacheKey,
  indexPlasmateActionTargets,
  isPlasmateActionTargetAvailable,
  normalizePlasmateActionTarget,
  preparePlasmateActionPlan,
} from '../dist/index.js'

const fixtureUrl = new URL(
  '../../fixtures/action-availability.som.json',
  import.meta.url
)
const expectationsUrl = new URL(
  '../../fixtures/action-availability.expected.json',
  import.meta.url
)
const fixture = JSON.parse(await readFile(fixtureUrl, 'utf8'))
const expectations = JSON.parse(await readFile(expectationsUrl, 'utf8'))
const expectedTargets = expectations.action_targets
const targets = extractPlasmateActionTargets(fixture)

const emptyLabelTarget = extractPlasmateActionTargets({
  regions: [
    {
      elements: [
        {
          id: 'e_empty_label',
          role: 'button',
          label: '',
          text: 'Use fallback text',
          actions: ['click'],
        },
      ],
    },
  ],
})
assert.equal(emptyLabelTarget[0].label, 'Use fallback text')

const whitespaceLabelTarget = extractPlasmateActionTargets({
  regions: [
    {
      elements: [
        {
          id: 'e_whitespace_label',
          role: 'button',
          label: '  ',
          text: 'Use trimmed fallback text',
          actions: ['click'],
        },
      ],
    },
  ],
})
assert.equal(whitespaceLabelTarget[0].label, 'Use trimmed fallback text')

const numericStepTarget = extractPlasmateActionTargets({
  regions: [
    {
      elements: [
        {
          id: 'e_numeric_step',
          role: 'text_input',
          actions: ['type'],
          attrs: { input_type: 'range', min: 0.5, max: 10.5, step: 2.5 },
        },
      ],
    },
  ],
})
assert.equal(numericStepTarget[0].step, 2.5)
assert.match(formatPlasmateActionPlan(numericStepTarget), /\[e_numeric_step\].*\[step=2\.5\]/)

const ariaDisabledTargets = extractPlasmateActionTargets({
  regions: [
    {
      elements: [
        {
          id: 'e_nested_aria_disabled',
          role: 'button',
          actions: ['click'],
          attrs: { aria: { disabled: true } },
        },
        {
          id: 'e_compiled_aria_disabled',
          role: 'button',
          actions: ['click'],
          attrs: { aria_disabled: true },
        },
      ],
    },
  ],
})
assert.equal(ariaDisabledTargets[0].enabled, false)
assert.equal(ariaDisabledTargets[0].disabled, true)
assert.equal(ariaDisabledTargets[0].blocked_reason, 'disabled')
assert.equal(ariaDisabledTargets[1].enabled, false)
assert.equal(ariaDisabledTargets[1].aria_disabled, true)
assert.equal(ariaDisabledTargets[1].blocked_reason, 'aria-disabled')

const attributeHtmlIdTarget = extractPlasmateActionTargets({
  regions: [
    {
      elements: [
        {
          id: 'e_attribute_html_id',
          role: 'button',
          label: 'Attribute id',
          actions: ['click'],
          attrs: { html_id: 'attribute-button' },
        },
      ],
    },
  ],
})
assert.equal(attributeHtmlIdTarget[0].html_id, 'attribute-button')
assert.equal(
  findPlasmateActionTarget(attributeHtmlIdTarget, 'attribute-button', {
    by: 'html_id',
  })?.id,
  'e_attribute_html_id',
)

const normalizedTarget = normalizePlasmateActionTarget({
  id: 'e_direct_target',
  role: 'button',
  label: '  ',
  text: 'Use normalized fallback text',
  actions: ['click'],
})
assert.equal(normalizedTarget.label, 'Use normalized fallback text')
assert.equal(
  normalizedTarget.cache_key,
  getPlasmateActionTargetCacheKey(normalizedTarget)
)
assert.notEqual(
  getPlasmateActionTargetCacheKey({ ...normalizedTarget, accesskey: 'a' }),
  getPlasmateActionTargetCacheKey({ ...normalizedTarget, accesskey: 'b' }),
)

assert.equal(targets.length, expectedTargets.length)

for (const expected of expectedTargets) {
  const target = targets.find((item) => item.id === expected.id)
  assert.ok(target, `missing ${expected.id}`)

  for (const [key, value] of Object.entries(expected)) {
    assert.deepEqual(target[key], value, `${expected.id}.${key}`)
  }
}

assert.equal(
  new Set(expectedTargets.map((target) => target.cache_key)).size,
  expectedTargets.length
)

const email = targets.find((target) => target.id === 'e_email')
assert.deepEqual(email, {
  id: 'e_email',
  cache_key: 'plasmate-action:v1:b0c57191',
  role: 'text_input',
  actions: ['type'],
  enabled: false,
  label: 'Work email',
  html_id: 'work-email',
  input_type: 'email',
  name: 'email',
  value: 'ops@example.com',
  autocomplete: 'email',
  inputmode: 'email',
  enterkeyhint: 'next',
  autocapitalize: 'none',
  dirname: 'email.dir',
  form: 'settings-form',
  form_action: '/settings',
  form_method: 'POST',
  form_target: '_self',
  form_enctype: 'multipart/form-data',
  form_novalidate: true,
  form_accept_charset: 'UTF-8',
  form_autocomplete: 'off',
  list: 'email-suggestions',
  placeholder: 'name@company.com',
  spellcheck: false,
  minlength: 6,
  maxlength: 64,
  pattern: '.+@example\\.com',
  invalid: 'grammar',
  aria_label: 'Work email',
  labelledby: 'email-label',
  describedby: 'email-help',
  aria_placeholder: 'Work email address',
  aria_autocomplete: 'list',
  active_descendant: 'email-suggestion-1',
  errormessage: 'email-error',
  multiline: true,
  description: 'Use your work email',
  readonly: true,
  blocked_reason: 'readonly',
  required: true,
  group: 'Account',
})

const save = targets.find((target) => target.id === 'e_save')
assert.equal(isPlasmateActionTargetAvailable(save), false)
assert.equal(getPlasmateActionTargetCacheKey(save), save.cache_key)
assert.equal(save.enabled, false)
assert.equal(save.disabled, true)
assert.equal(save.blocked_reason, 'disabled')
assert.equal(save.popovertarget, 'save-status')
assert.equal(save.popovertargetaction, 'show')
assert.equal(save.commandfor, 'save-status')
assert.equal(save.command, 'toggle-popover')
assert.equal(save.button_type, 'submit')
assert.equal(save.formaction, '/settings/save')
assert.equal(save.formmethod, 'post')
assert.equal(save.formenctype, 'application/x-www-form-urlencoded')
assert.equal(save.formtarget, '_top')
assert.equal(save.formnovalidate, true)

const targetIndex = indexPlasmateActionTargets(targets, {
  includeUnavailable: true,
})
assert.deepEqual(targetIndex.by_id.e_save, save)
assert.deepEqual(targetIndex.by_cache_key[save.cache_key], save)
assert.deepEqual(targetIndex.by_html_id['save-button'], save)
assert.deepEqual(targetIndex.by_test_id['settings-save'], save)
assert.deepEqual(targetIndex.by_accesskey.s, save)
assert.deepEqual(findPlasmateActionTargetsByAccessKey(targets, ' S ', {
  includeUnavailable: true,
}).map((target) => target.id), ['e_save'])
assert.deepEqual(
  findPlasmateActionTarget(targets, ' S ', {
    by: 'accesskey',
    includeUnavailable: true,
  }),
  save,
)
assert.deepEqual(
  targetIndex.by_role.button.map((target) => target.id),
  ['e_save', 'e_preview']
)
assert.deepEqual(
  targetIndex.by_action.click.map((target) => target.id),
  ['e_save', 'e_preview', 'e_billing']
)
assert.deepEqual(findPlasmateActionTarget(targets, 'e_save', { includeUnavailable: true }), save)
assert.deepEqual(
  findPlasmateActionTarget(targets, '  save-button  ', { includeUnavailable: true }),
  save,
)
assert.deepEqual(
  findPlasmateActionTarget(targets, `  ${save.cache_key}  `, {
    by: 'cache_key',
    includeUnavailable: true,
  }),
  save,
)
assert.deepEqual(findPlasmateActionTarget(targets, save.cache_key, { includeUnavailable: true }), save)
assert.deepEqual(findPlasmateActionTarget(targets, 'save-button', { includeUnavailable: true }), save)
assert.deepEqual(findPlasmateActionTarget(targets, 'settings-save', { includeUnavailable: true }), save)
assert.deepEqual(
  findPlasmateActionTarget(targets, save.cache_key, {
    by: 'cache_key',
    includeUnavailable: true,
  }),
  save
)
assert.deepEqual(
  findPlasmateActionTargetsByRole(targets, 'button', { includeUnavailable: true }).map(
    (target) => target.id
  ),
  ['e_save', 'e_preview']
)
assert.deepEqual(
  findPlasmateActionTargetsByAction(targets, 'click', {
    includeUnavailable: true,
  }).map((target) => target.id),
  ['e_save', 'e_preview', 'e_billing']
)

const enabledTargetIndex = indexPlasmateActionTargets(targets)
assert.equal(enabledTargetIndex.by_id.e_save, undefined)
assert.equal(enabledTargetIndex.by_id.e_plan.id, 'e_plan')
assert.equal(enabledTargetIndex.by_role.button, undefined)
assert.deepEqual(
  enabledTargetIndex.by_action.click.map((target) => target.id),
  ['e_billing']
)
assert.equal(findPlasmateActionTarget(targets, 'settings-save'), undefined)
assert.equal(findPlasmateActionTarget(targets, 's'), undefined)
assert.deepEqual(
  findPlasmateActionTargetsByAction(targets, 'click').map((target) => target.id),
  ['e_billing']
)

const prototypeKeyTarget = {
  id: '__proto__',
  html_id: 'constructor',
  test_id: 'hasOwnProperty',
  role: 'button',
  actions: ['click'],
}
const prototypeBucketTarget = {
  id: 'e_prototype_bucket',
  role: '__proto__',
  actions: ['__proto__'],
}
const prototypeIndex = indexPlasmateActionTargets(
  [prototypeKeyTarget, prototypeBucketTarget],
  { includeUnavailable: true }
)
assert.equal(Object.hasOwn(prototypeIndex.by_id, '__proto__'), true)
assert.equal(prototypeIndex.by_id['__proto__']?.id, '__proto__')
assert.equal(Object.hasOwn(prototypeIndex.by_html_id, 'constructor'), true)
assert.equal(prototypeIndex.by_html_id.constructor?.id, '__proto__')
assert.equal(Object.hasOwn(prototypeIndex.by_test_id, 'hasOwnProperty'), true)
assert.equal(prototypeIndex.by_test_id.hasOwnProperty?.id, '__proto__')
assert.deepEqual(
  findPlasmateActionTarget(
    [prototypeKeyTarget],
    '__proto__',
    { includeUnavailable: true }
  )?.id,
  '__proto__'
)
assert.deepEqual(prototypeIndex.by_role['__proto__']?.map((target) => target.id), [
  'e_prototype_bucket',
])
assert.deepEqual(prototypeIndex.by_action['__proto__']?.map((target) => target.id), [
  'e_prototype_bucket',
])

const preview = targets.find((target) => target.id === 'e_preview')
assert.equal(isPlasmateActionTargetAvailable(preview), false)
assert.equal(preview.enabled, false)
assert.equal(preview.inert, true)
assert.equal(preview.blocked_reason, 'inert')

const availableTargets = preparePlasmateActionPlan(targets)
assert.deepEqual(
  availableTargets.map((target) => target.id),
  ['e_upload', 'e_plan', 'e_compact', 'e_annual', 'e_quota', 'e_billing']
)

const formatted = formatPlasmateActionPlan(targets, {
  includeUnavailable: true,
})
assert.match(
  formatted,
  /\[e_email\] text_input "Work email" \(type\) \[blocked\] \[cache_key=plasmate-action:v1:b0c57191\] \[html_id=work-email\] \[blocked_reason=readonly\] \[required\] \[readonly\] \[type=email\] \[value=ops@example\.com\] \[name=email\] \[autocomplete=email\] \[inputmode=email\] \[enterkeyhint=next\] \[autocapitalize=none\] \[dirname=email\.dir\] \[form=settings-form\].*\[form_action=\/settings\] \[form_method=POST\] \[form_target=_self\] \[form_enctype=multipart\/form-data\] \[form_novalidate=true\] \[form_accept_charset=UTF-8\] \[form_autocomplete=off\] \[list=email-suggestions\].*\[spellcheck=false\] \[placeholder=name@company\.com\].*\[invalid=grammar\] \[aria_label=Work email\] \[labelledby=email-label\] \[describedby=email-help\] \[aria_placeholder=Work email address\] \[aria_autocomplete=list\] \[active_descendant=email-suggestion-1\] \[errormessage=email-error\] \[group=Account\]/
)
assert.match(
  formatted,
  /\[e_upload\].*\[type=file\].*\[name=evidence\].*\[accept=image\/png,\.\pdf\].*\[capture=environment\].*\[multiple=true\]/
)
assert.match(formatted, /\[e_compact\].*\[checked=false\]/)
assert.match(formatted, /\[e_compact\].*\[pressed=false\]/)
assert.match(formatted, /\[e_compact\].*\[draggable=true\]/)
assert.match(formatted, /\[e_compact\].*\[grabbed=false\].*\[dropeffect=move\]/)
assert.match(formatted, /\[e_annual\].*\[checked=true\]/)
assert.match(formatted, /\[e_annual\].*\[selected=true\]/)
assert.match(formatted, /\[e_plan\].*\[expanded=false\]/)
assert.match(formatted, /\[e_plan\].*\[controls=plan-options\]/)
assert.match(formatted, /\[e_plan\].*\[haspopup=listbox\]/)
assert.match(formatted, /\[e_plan\].*\[multiple=true\]/)
assert.match(formatted, /\[e_plan\].*\[multiselectable=true\]/)
assert.match(formatted, /\[e_plan\].*\[level=2\].*\[posinset=1\].*\[setsize=3\]/)
assert.match(formatted, /\[e_quota\].*\[min=1\].*\[max=100\].*\[step=5\]/)
assert.match(
  formatted,
  /\[e_quota\].*\[orientation=horizontal\].*\[valuemin=1\].*\[valuemax=100\].*\[valuenow=40\].*\[valuetext=40 seats\]/
)
assert.match(formatted, /\[e_billing\].*\[current=page\]/)
assert.match(formatted, /\[e_billing\].*\[href=\/billing\].*\[hreflang=en-US\].*\[referrerpolicy=no-referrer\]/)
assert.match(formatted, /\[e_billing\].*\[target=_blank\]/)
assert.match(formatted, /\[e_billing\].*\[rel=noopener\]/)
assert.match(formatted, /\[e_billing\].*\[download=billing\.csv\]/)
assert.match(
  formatted,
  /\[e_save\] button "Save" \(click\) \[blocked\] \[cache_key=plasmate-action:v1:47511213\] \[html_id=save-button\] \[blocked_reason=disabled\].*\[popovertarget=save-status\].*\[popovertargetaction=show\].*\[commandfor=save-status\].*\[command=toggle-popover\].*\[button_type=submit\].*\[formaction=\/settings\/save\].*\[formmethod=post\].*\[formenctype=application\/x-www-form-urlencoded\].*\[formtarget=_top\].*\[formnovalidate=true\]/
)
assert.match(
  formatted,
  /\[e_preview\] button "Preview changes" \(click\) \[blocked\] \[cache_key=plasmate-action:v1:a7067d8d\] \[html_id=preview-button\] \[blocked_reason=inert\] \[inert\]/
)
