import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, it, expect } from 'vitest';
import {
  parseSom,
  isValidSom,
  fromPlasmate,
  getAllElements,
  findByAction,
  findActionTarget,
  findActionTargetByCacheKey,
  findActionTargetByHtmlId,
  findActionTargetById,
  findActionTargetByLabel,
  findActionTargetByTestId,
  findActionTargetByHref,
  findActionTargetsByAction,
  findActionTargetsByHref,
  findActionTargetsByLabel,
  findActionTargetsByRole,
  findByHint,
  findByRole,
  findById,
  findByHtmlId,
  findByLabel,
  findByText,
  getActionPlan,
  getActionPlanCacheKey,
  getActionPlanIndex,
  getEnabledActionPlan,
  getInteractiveElements,
  getLinks,
  getForms,
  getInputs,
  getHeadings,
  getText,
  getTextByRegion,
  getCompressionRatio,
  getTokenEstimate,
  toMarkdown,
  filter,
} from '../src/index.js';
import type { Som } from '../src/index.js';

type ExpectedActionTarget = { id: string; cache_key: string; [key: string]: unknown };

const FIXTURE: Som = {
  som_version: '0.1',
  url: 'https://example.com/',
  title: 'Example Domain',
  lang: 'en',
  regions: [
    {
      id: 'r_nav',
      role: 'navigation',
      elements: [
        {
          id: 'e_1',
          role: 'link',
          html_id: 'home-link',
          text: 'Home',
          actions: ['click'],
          attrs: { href: '/' },
        },
        { id: 'e_2', role: 'link', text: 'About', actions: ['click'], attrs: { href: '/about' } },
      ],
    },
    {
      id: 'r_content',
      role: 'content',
      elements: [
        { id: 'e_3', role: 'heading', text: 'Welcome', attrs: { level: 1 } },
        { id: 'e_4', role: 'paragraph', text: 'This is a test page.' },
        {
          id: 'e_5',
          role: 'link',
          text: 'Learn more',
          actions: ['click'],
          attrs: { href: 'https://example.org' },
        },
        { id: 'e_6', role: 'image', attrs: { src: '/logo.png', alt: 'Logo' } },
      ],
    },
    {
      id: 'r_form',
      role: 'form',
      action: '/search',
      method: 'GET',
      elements: [
        {
          id: 'e_7',
          role: 'text_input',
          label: 'Search',
          actions: ['type', 'clear'],
          attrs: { input_type: 'text', name: 'q', placeholder: 'Search...' },
          hints: ['required'],
        },
        { id: 'e_8', role: 'button', text: 'Go', actions: ['click'] },
      ],
    },
  ],
  meta: {
    html_bytes: 5000,
    som_bytes: 800,
    element_count: 8,
    interactive_count: 5,
  },
};

const FIXTURE_JSON = JSON.stringify(FIXTURE);
const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '../../..');

function loadActionAvailabilityFixture(): { som: Som; action_targets: ExpectedActionTarget[] } {
  const fixtureDir = resolve(REPO_ROOT, 'integrations/fixtures');
  return {
    som: JSON.parse(readFileSync(resolve(fixtureDir, 'action-availability.som.json'), 'utf8')),
    action_targets: JSON.parse(
      readFileSync(resolve(fixtureDir, 'action-availability.expected.json'), 'utf8'),
    ).action_targets,
  };
}

const SHADOW_FIXTURE: Som = {
  ...FIXTURE,
  regions: [
    {
      id: 'r_content',
      role: 'content',
      elements: [
        {
          id: 'host',
          role: 'section',
          text: 'Widget host',
          shadow: {
            mode: 'open',
            elements: [
              {
                id: 'shadow_action',
                role: 'button',
                text: 'Shadow Save',
                actions: ['click'],
              },
              {
                id: 'shadow_link',
                role: 'link',
                text: 'Shadow Docs',
                actions: ['click'],
                attrs: { href: '/shadow-docs' },
              },
            ],
          },
        },
      ],
    },
  ],
  meta: { html_bytes: 1000, som_bytes: 500, element_count: 3, interactive_count: 2 },
};

// ---- Parser tests ----

describe('parseSom', () => {
  it('parses a valid JSON string', () => {
    const som = parseSom(FIXTURE_JSON);
    expect(som.title).toBe('Example Domain');
    expect(som.regions).toHaveLength(3);
  });

  it('parses a valid object', () => {
    const som = parseSom(FIXTURE);
    expect(som.url).toBe('https://example.com/');
  });

  it('parses group roles and legend attrs', () => {
    const som = parseSom({
      ...FIXTURE,
      regions: [
        {
          id: 'r_form',
          role: 'form',
          elements: [
            {
              id: 'e_group',
              role: 'group',
              label: 'Contact preference',
              attrs: { legend: 'Contact preference', disabled: true },
            },
          ],
        },
      ],
    });
    const group = som.regions[0].elements[0];
    expect(group.role).toBe('group');
    expect(group.attrs?.legend).toBe('Contact preference');
    expect(group.attrs?.disabled).toBe(true);
  });

  it('accepts numeric range constraints emitted by the compiler', () => {
    const som = parseSom({
      ...FIXTURE,
      regions: [
        {
          ...FIXTURE.regions[2],
          elements: [{
            id: 'e_range',
            role: 'text_input',
            attrs: { input_type: 'range', min: 0.5, max: 100.5, step: 2.5 },
          }],
        },
      ],
    });
    expect(som.regions[0].elements[0].attrs).toMatchObject({ min: 0.5, max: 100.5, step: 2.5 });
  });

  it('throws on invalid input', () => {
    expect(() => parseSom('{}')).toThrow('Invalid SOM');
    expect(() => parseSom('not json')).toThrow();
  });

  it('throws on missing required fields', () => {
    expect(() => parseSom({ som_version: '0.1' })).toThrow('Invalid SOM');
    expect(() => parseSom({ som_version: '0.1', url: 'x', title: 'y' })).toThrow('Invalid SOM');
  });

  it('rejects malformed region containers before query helpers can crash', () => {
    const malformed: unknown = {
      ...FIXTURE,
      regions: [null],
    };

    expect(isValidSom(malformed)).toBe(false);
    expect(() => parseSom(malformed as object)).toThrow('Invalid SOM');
  });

  it('rejects incomplete or invalid metadata before query helpers can misread it', () => {
    const malformedInputs: unknown[] = [
      { ...FIXTURE, meta: {} },
      { ...FIXTURE, meta: { ...FIXTURE.meta, som_bytes: -1 } },
      { ...FIXTURE, meta: { ...FIXTURE.meta, som_bytes: 1.5 } },
      { ...FIXTURE, meta: { ...FIXTURE.meta, som_bytes: '50' } },
    ];

    for (const malformed of malformedInputs) {
      expect(isValidSom(malformed)).toBe(false);
      expect(() => parseSom(malformed as object)).toThrow('Invalid SOM');
    }
  });
});

describe('isValidSom', () => {
  it('returns true for valid SOM', () => {
    expect(isValidSom(FIXTURE)).toBe(true);
  });

  it('returns false for null/undefined', () => {
    expect(isValidSom(null)).toBe(false);
    expect(isValidSom(undefined)).toBe(false);
  });

  it('returns false for non-objects', () => {
    expect(isValidSom('string')).toBe(false);
    expect(isValidSom(42)).toBe(false);
  });

  it('returns false for missing fields', () => {
    expect(isValidSom({})).toBe(false);
    expect(isValidSom({ som_version: '0.1' })).toBe(false);
  });
});

describe('fromPlasmate', () => {
  it('parses clean JSON', () => {
    const som = fromPlasmate(FIXTURE_JSON);
    expect(som.title).toBe('Example Domain');
  });

  it('parses wrapped SOM JSON', () => {
    const som = fromPlasmate(JSON.stringify({ som: FIXTURE }));
    expect(som.title).toBe('Example Domain');
  });

  it('extracts JSON from surrounding text', () => {
    const output = `Processing https://example.com/...\n${FIXTURE_JSON}\nDone.`;
    const som = fromPlasmate(output);
    expect(som.title).toBe('Example Domain');
  });

  it('extracts wrapped JSON from surrounding text', () => {
    const output = `Processing...\n${JSON.stringify({ som: FIXTURE })}\nDone.`;
    const som = fromPlasmate(output);
    expect(som.title).toBe('Example Domain');
  });

  it('uses the last valid SOM when JSON progress records surround it', () => {
    const output = [
      JSON.stringify({ progress: 'starting' }),
      FIXTURE_JSON,
      JSON.stringify({ progress: 'done' }),
    ].join('\n');
    const som = fromPlasmate(output);
    expect(som.title).toBe('Example Domain');
  });

  it('throws when no JSON found', () => {
    expect(() => fromPlasmate('no json here')).toThrow();
  });
});

// ---- Query tests ----

describe('getAllElements', () => {
  it('returns all 8 elements', () => {
    expect(getAllElements(FIXTURE)).toHaveLength(8);
  });

  it('includes shadow-root elements', () => {
    expect(getAllElements(SHADOW_FIXTURE).map((el) => el.id)).toEqual([
      'host',
      'shadow_action',
      'shadow_link',
    ]);
  });
});

describe('findByRole', () => {
  it('finds all links', () => {
    const links = findByRole(FIXTURE, 'link');
    expect(links).toHaveLength(3);
    expect(links.map((l) => l.text)).toEqual(['Home', 'About', 'Learn more']);
  });

  it('matches stored roles case-insensitively', () => {
    const uppercaseRoles: Som = {
      ...FIXTURE,
      regions: FIXTURE.regions.map((region) => ({
        ...region,
        elements: region.elements.map((element) => ({
          ...element,
          role: element.role.toUpperCase() as typeof element.role,
        })),
      })),
    };

    expect(findByRole(uppercaseRoles, 'link')).toHaveLength(3);
    expect(findActionTargetsByRole(uppercaseRoles, 'ROLE: LINK').map((item) => item.id)).toEqual([
      'e_1',
      'e_2',
      'e_5',
    ]);
  });

  it('normalizes role prefixes, quotes, and surrounding whitespace', () => {
    expect(findByRole(FIXTURE, ' ROLE : "LINK" ').map((el) => el.id)).toEqual([
      'e_1',
      'e_2',
      'e_5',
    ]);
    expect(findByRole(FIXTURE, 'role=heading')).toHaveLength(1);
  });

  it('finds headings', () => {
    expect(findByRole(FIXTURE, 'heading')).toHaveLength(1);
  });

  it('returns empty for missing role', () => {
    expect(findByRole(FIXTURE, 'table')).toHaveLength(0);
  });
});

describe('findById', () => {
  it('finds existing element', () => {
    const el = findById(FIXTURE, 'e_3');
    expect(el).toBeDefined();
    expect(el!.role).toBe('heading');
    expect(el!.text).toBe('Welcome');
  });

  it('returns undefined for missing id', () => {
    expect(findById(FIXTURE, 'e_999')).toBeUndefined();
  });

  it('finds elements inside shadow roots', () => {
    expect(findById(SHADOW_FIXTURE, 'shadow_action')?.text).toBe('Shadow Save');
  });
});

describe('findByHtmlId', () => {
  it('finds existing element by original HTML id', () => {
    expect(findByHtmlId(FIXTURE, 'home-link')?.id).toBe('e_1');
  });

  it('returns undefined for missing HTML id', () => {
    expect(findByHtmlId(FIXTURE, 'missing-html-id')).toBeUndefined();
  });
});

describe('findByLabel', () => {
  it('finds label-only controls', () => {
    const results = findByLabel(FIXTURE, 'search');
    expect(results.map((el) => el.id)).toEqual(['e_7']);
  });

  it('falls back to compiled label attributes and normalizes whitespace', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        ...FIXTURE.regions,
        {
          id: 'r_fallbacks',
          role: 'content',
          elements: [
            { id: 'e_9', role: 'button', attrs: { aria: { label: 'Close dialog' } } },
            { id: 'e_10', role: 'button', attrs: { title: 'Account settings' } },
            { id: 'e_11', role: 'text_input', attrs: { placeholder: 'Billing\naddress' } },
            { id: 'e_12', role: 'image', attrs: { alt: 'Product preview' } },
            { id: 'e_13', role: 'button', text: 'Save changes', actions: ['click'] },
          ],
        },
      ],
    };

    expect(findByLabel(som, 'dialog').map((el) => el.id)).toEqual(['e_9']);
    expect(findByLabel(som, 'Account settings', { exact: true }).map((el) => el.id)).toEqual([
      'e_10',
    ]);
    expect(findByLabel(som, 'Billing address', { exact: true }).map((el) => el.id)).toEqual([
      'e_11',
    ]);
    expect(findByLabel(som, 'PREVIEW').map((el) => el.id)).toEqual(['e_12']);
    expect(findByLabel(som, 'Save changes', { exact: true }).map((el) => el.id)).toEqual([
      'e_13',
    ]);
  });

  it('supports exact case-sensitive label matching', () => {
    expect(findByLabel(FIXTURE, 'Search', { exact: true }).map((el) => el.id)).toEqual(['e_7']);
    expect(findByLabel(FIXTURE, 'search', { exact: true })).toEqual([]);
  });

  it('returns no matches for empty or whitespace-only labels', () => {
    expect(findByLabel(FIXTURE, '')).toEqual([]);
    expect(findByLabel(FIXTURE, '  \n\t', { exact: true })).toEqual([]);
  });

  it('ignores invisible zero-width separators', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_content',
          role: 'content',
          elements: [{ id: 'e_zero_width', role: 'button', label: 'Save\u200Bchanges' }],
        },
      ],
    };

    expect(findByLabel(som, 'save changes')).toEqual([
      expect.objectContaining({ id: 'e_zero_width' }),
    ]);
    expect(findByLabel(som, 'Save changes', { exact: true })).toEqual([
      expect.objectContaining({ id: 'e_zero_width' }),
    ]);
  });

  it('ignores word joiners in labels and text', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_content',
          role: 'content',
          elements: [{ id: 'e_word_joiner', role: 'button', label: 'Save\u2060changes' }],
        },
      ],
    };

    expect(findByLabel(som, 'Save changes', { exact: true })).toEqual([
      expect.objectContaining({ id: 'e_word_joiner' }),
    ]);
    expect(findByText(som, 'Save changes', { exact: true })).toEqual([
      expect.objectContaining({ id: 'e_word_joiner' }),
    ]);
  });
});

describe('findByText', () => {
  it('finds by substring (case-insensitive)', () => {
    const results = findByText(FIXTURE, 'home');
    expect(results).toHaveLength(1);
    expect(results[0].id).toBe('e_1');
  });

  it('finds by label text', () => {
    const results = findByText(FIXTURE, 'search');
    expect(results).toHaveLength(1);
    expect(results[0].id).toBe('e_7');
  });

  it('finds text inside shadow roots', () => {
    const results = findByText(SHADOW_FIXTURE, 'shadow docs');
    expect(results).toHaveLength(1);
    expect(results[0].id).toBe('shadow_link');
  });

  it('finds by exact match', () => {
    const results = findByText(FIXTURE, 'Home', { exact: true });
    expect(results).toHaveLength(1);
    // Case-sensitive exact
    expect(findByText(FIXTURE, 'home', { exact: true })).toHaveLength(0);
  });

  it('finds exact matches in compiled metadata', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [{
        id: 'r_metadata',
        role: 'main',
        elements: [{
          id: 'e_metadata',
          role: 'button',
          attrs: { description: 'Confirm purchase' },
        }],
      }],
    };
    expect(findByText(som, 'Confirm purchase', { exact: true }).map((el) => el.id)).toEqual([
      'e_metadata',
    ]);

    const ariaSom: Som = {
      ...FIXTURE,
      regions: [{
        id: 'r_aria_metadata',
        role: 'main',
        elements: [{
          id: 'e_aria_description',
          role: 'text_input',
          attrs: { aria: { description: 'Password requirements' } },
        }],
      }],
    };
    expect(findByText(ariaSom, 'password requirements').map((el) => el.id)).toEqual([
      'e_aria_description',
    ]);
    expect(findByLabel(ariaSom, 'password requirements').map((el) => el.id)).toEqual([
      'e_aria_description',
    ]);
    expect(findByLabel({
      ...FIXTURE,
      regions: [{
        ...FIXTURE.regions[0],
        elements: [{
          id: 'e_aria_value',
          role: 'slider',
          attrs: { aria: { valuetext: '75 percent' } },
        }, {
          id: 'e_aria_role',
          role: 'button',
          attrs: { aria: { roledescription: 'dismiss control' } },
        }],
      }],
    }, 'percent').map((el) => el.id)).toEqual(['e_aria_value']);
    expect(findByLabel({
      ...FIXTURE,
      regions: [{
        ...FIXTURE.regions[0],
        elements: [{
          id: 'e_aria_value',
          role: 'slider',
          attrs: { aria: { valuetext: '75 percent' } },
        }, {
          id: 'e_aria_role',
          role: 'button',
          attrs: { aria: { roledescription: 'dismiss control' } },
        }],
      }],
    }, 'dismiss control', { exact: true }).map((el) => el.id)).toEqual(['e_aria_role']);
  });

  it('normalizes whitespace for substring and exact matches', () => {
    expect(findByText(FIXTURE, 'this   is')).toEqual([
      expect.objectContaining({ id: 'e_4' }),
    ]);
    expect(findByText(FIXTURE, '  This \n is a test page.  ', { exact: true })).toEqual([
      expect.objectContaining({ id: 'e_4' }),
    ]);
  });

  it('ignores invisible zero-width separators', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_content',
          role: 'content',
          elements: [{ id: 'e_zero_width', role: 'paragraph', text: 'Zero\u200Bwidth text' }],
        },
      ],
    };

    expect(findByText(som, 'zero width')).toEqual([
      expect.objectContaining({ id: 'e_zero_width' }),
    ]);
  });

  it('trims invisible separators at text boundaries', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_content',
          role: 'content',
          elements: [{ id: 'e_boundary', role: 'paragraph', text: '\u200BSave changes\uFEFF' }],
        },
      ],
    };

    expect(findByText(som, 'Save changes', { exact: true })).toEqual([
      expect.objectContaining({ id: 'e_boundary' }),
    ]);
  });

  it('returns empty for no match', () => {
    expect(findByText(FIXTURE, 'nonexistent')).toHaveLength(0);
  });

  it('returns empty for blank queries', () => {
    expect(findByText(FIXTURE, '')).toEqual([]);
    expect(findByText(FIXTURE, '  \n\t ', { exact: true })).toEqual([]);
  });

  it('finds compiled list items', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_list',
              role: 'list',
              attrs: {
                ordered: false,
                items: [{ text: 'Install' }, { text: 'Configure' }],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    expect(findByText(som, 'install').map((el) => el.id)).toEqual(['e_list']);
    expect(findByText(som, 'Configure', { exact: true }).map((el) => el.id)).toEqual([
      'e_list',
    ]);
    expect(findByText(som, 'configure', { exact: true })).toEqual([]);
  });

  it('finds compiled table rows', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_table',
              role: 'table',
              attrs: {
                headers: ['Plan', 'Price'],
                rows: [
                  ['Starter', '$9'],
                  ['Pro', '$29'],
                ],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    expect(findByText(som, 'starter').map((el) => el.id)).toEqual(['e_table']);
    expect(findByText(som, 'Pro', { exact: true }).map((el) => el.id)).toEqual([
      'e_table',
    ]);
    expect(findByText(som, 'pro', { exact: true })).toEqual([]);
  });

  it('finds compiled table captions', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_table',
              role: 'table',
              attrs: {
                caption: 'Plans',
                headers: ['Plan', 'Price'],
                rows: [
                  ['Starter', '$9'],
                  ['Pro', '$29'],
                ],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    expect(findByText(som, 'plans').map((el) => el.id)).toEqual(['e_table']);
    expect(findByText(som, 'Plans', { exact: true }).map((el) => el.id)).toEqual([
      'e_table',
    ]);
    expect(findByText(som, 'plans', { exact: true })).toEqual([]);
  });

  it('finds compiled select options', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_select',
              role: 'select',
              attrs: {
                options: [
                  { value: 'us', text: 'United States' },
                  { value: 'ca', text: 'Canada' },
                ],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    expect(findByText(som, 'united states').map((el) => el.id)).toEqual(['e_select']);
    expect(findByText(som, 'Canada', { exact: true }).map((el) => el.id)).toEqual([
      'e_select',
    ]);
    expect(findByText(som, 'canada', { exact: true })).toEqual([]);
    expect(findByText(som, 'nonexistent')).toEqual([]);
  });
});

describe('getInteractiveElements', () => {
  it('returns elements with actions', () => {
    const interactive = getInteractiveElements(FIXTURE);
    expect(interactive).toHaveLength(5);
    const ids = interactive.map((e) => e.id);
    expect(ids).toContain('e_1');
    expect(ids).toContain('e_2');
    expect(ids).toContain('e_5');
    expect(ids).toContain('e_7');
    expect(ids).toContain('e_8');
  });

  it('includes interactive shadow-root elements', () => {
    const ids = getInteractiveElements(SHADOW_FIXTURE).map((e) => e.id);
    expect(ids).toEqual(['shadow_action', 'shadow_link']);
  });
});

describe('findByAction', () => {
  it('finds clickable elements', () => {
    expect(findByAction(FIXTURE, 'click').map((el) => el.id)).toEqual([
      'e_1',
      'e_2',
      'e_5',
      'e_8',
    ]);
  });

  it('finds typeable elements', () => {
    expect(findByAction(FIXTURE, 'type').map((el) => el.id)).toEqual(['e_7']);
  });

  it('matches serialized actions case-insensitively', () => {
    const uppercaseActions: Som = {
      ...FIXTURE,
      regions: FIXTURE.regions.map((region) => ({
        ...region,
        elements: region.elements.map((element) => ({
          ...element,
          actions: element.actions?.map((action) => action.toUpperCase() as typeof action),
        })),
      })),
    };

    expect(findByAction(uppercaseActions, 'CLICK').map((el) => el.id)).toEqual([
      'e_1',
      'e_2',
      'e_5',
      'e_8',
    ]);
    expect(findActionTargetsByAction(uppercaseActions, 'CLICK').map((item) => item.id)).toEqual([
      'e_1',
      'e_2',
      'e_5',
      'e_8',
    ]);
  });

  it('normalizes MCP action aliases and prefixes', () => {
    for (const alias of ['action:click', 'action = click', 'role:click', '"click"']) {
      expect(findByAction(FIXTURE, alias).map((el) => el.id)).toEqual([
        'e_1',
        'e_2',
        'e_5',
        'e_8',
      ]);
    }
    for (const alias of [
      'type_text',
      'type-text',
      'type text',
      'action:type_text',
      'action: "type_text"',
      "role='type text'",
    ]) {
      expect(findByAction(FIXTURE, alias).map((el) => el.id)).toEqual(['e_7']);
    }
  });

  it('matches submit and reset by compiled button type', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_form',
          role: 'form',
          elements: [
            { id: 'submit', role: 'button', actions: ['click'], attrs: { button_type: 'submit' } },
            { id: 'image-submit', role: 'button', actions: ['click'], attrs: { button_type: 'image' } },
            { id: 'reset', role: 'button', actions: ['click'], attrs: { button_type: 'reset' } },
          ],
        },
      ],
    };

    expect(findActionTargetsByAction(som, 'submit').map((item) => item.id)).toEqual([
      'submit',
      'image-submit',
    ]);
    expect(findActionTargetsByAction(som, 'reset').map((item) => item.id)).toEqual(['reset']);
    expect(findByAction(som, 'action:submit').map((element) => element.id)).toEqual([
      'submit',
      'image-submit',
    ]);
    expect(findByAction(som, 'role:reset').map((element) => element.id)).toEqual(['reset']);
  });
});

describe('findByHint', () => {
  it('finds required elements', () => {
    expect(findByHint(FIXTURE, 'required').map((el) => el.id)).toEqual(['e_7']);
  });

  it('returns empty for missing hints', () => {
    expect(findByHint(FIXTURE, 'danger')).toEqual([]);
  });
});

describe('getActionPlan', () => {
  it('preserves zero-valued numeric range steps', () => {
    const som = parseSom({
      ...FIXTURE,
      regions: [{
        id: 'r_range',
        role: 'main',
        elements: [{
          id: 'e_zero_step',
          role: 'text_input',
          actions: ['type'],
          attrs: { input_type: 'range', min: 0, max: 1, step: 0 },
        }],
      }],
    });

    expect(getActionPlan(som)[0]).toMatchObject({ min: 0, max: 1, step: 0 });
  });

  it('returns compact action targets', () => {
    const plan = getActionPlan(FIXTURE);
    expect(plan[0]).toEqual({
      id: 'e_1',
      cache_key: 'plasmate-action:v1:4f5af432',
      role: 'link',
      actions: ['click'],
      enabled: true,
      label: 'Home',
      html_id: 'home-link',
      href: '/',
    });
    expect(plan.at(-2)).toEqual({
      id: 'e_7',
      cache_key: 'plasmate-action:v1:0b6b537f',
      role: 'text_input',
      actions: ['type', 'clear'],
      enabled: true,
      label: 'Search',
      name: 'q',
      input_type: 'text',
      placeholder: 'Search...',
      form_action: '/search',
      form_method: 'GET',
    });
  });

  it('marks disabled targets unavailable', () => {
    const disabledSom: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_form',
          role: 'form',
          elements: [
            {
              id: 'locked',
              role: 'button',
              text: 'Archive',
              actions: ['click'],
              attrs: { disabled: true },
            },
          ],
        },
      ],
      meta: { html_bytes: 100, som_bytes: 50, element_count: 1, interactive_count: 1 },
    };

    expect(getActionPlan(disabledSom)).toEqual([
      {
        id: 'locked',
        cache_key: 'plasmate-action:v1:2de92b9a',
        role: 'button',
        actions: ['click'],
        enabled: false,
        label: 'Archive',
        disabled: true,
        blocked_reason: 'disabled',
      },
    ]);
  });

  it('marks aria-disabled targets unavailable without conflating native disabled state', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_form',
          role: 'form',
          elements: [
            {
              id: 'locked',
              role: 'button',
              text: 'Archive',
              actions: ['click'],
              attrs: { aria_disabled: true },
            },
          ],
        },
      ],
      meta: { html_bytes: 100, som_bytes: 50, element_count: 1, interactive_count: 1 },
    };

    expect(getActionPlan(som)).toEqual([
      expect.objectContaining({
        id: 'locked',
        enabled: false,
        aria_disabled: true,
        blocked_reason: 'aria-disabled',
      }),
    ]);
    expect(getEnabledActionPlan(som)).toEqual([]);
  });

  it('includes compiled accessible-label fallbacks for replay', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_actions',
          role: 'content',
          elements: [
            { id: 'aria-button', role: 'button', actions: ['click'], attrs: { aria: { label: 'Close' } } },
            { id: 'title-button', role: 'button', actions: ['click'], attrs: { title: 'Settings' } },
            { id: 'input', role: 'text_input', actions: ['type'], attrs: { placeholder: 'Search here' } },
          ],
        },
      ],
      meta: { html_bytes: 100, som_bytes: 50, element_count: 3, interactive_count: 3 },
    };

    expect(getActionPlan(som).map((item) => item.label)).toEqual([
      'Close',
      'Settings',
      'Search here',
    ]);
    expect(findActionTargetByLabel(som, 'Settings')?.id).toBe('title-button');
  });

  it('normalizes whitespace when matching visible text labels', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_actions',
          role: 'content',
          elements: [{ id: 'multiline-button', role: 'button', text: 'Save\nchanges', actions: ['click'] }],
        },
      ],
      meta: { html_bytes: 100, som_bytes: 50, element_count: 1, interactive_count: 1 },
    };

    expect(findActionTargetsByLabel(som, 'Save changes', { exact: true }).map((item) => item.id)).toEqual([
      'multiline-button',
    ]);
    expect(findActionTarget(som, 'Save changes', { by: 'label' })?.id).toBe('multiline-button');
    expect(findActionTargetByLabel(som, 'Save changes')?.id).toBe('multiline-button');
  });

  it('skips empty labels when building replay targets', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_actions',
          role: 'content',
          elements: [
            { id: 'text-button', role: 'button', label: '', text: 'Save', actions: ['click'] },
            {
              id: 'title-button',
              role: 'button',
              label: '',
              actions: ['click'],
              attrs: { title: 'Settings' },
            },
          ],
        },
      ],
      meta: { html_bytes: 100, som_bytes: 50, element_count: 2, interactive_count: 2 },
    };

    expect(getActionPlan(som).map((item) => item.label)).toEqual(['Save', 'Settings']);
  });

  it('falls back when a label contains only whitespace', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_actions',
          role: 'content',
          elements: [
            { id: 'text-button', role: 'button', label: '  ', text: 'Save', actions: ['click'] },
          ],
        },
      ],
      meta: { html_bytes: 100, som_bytes: 50, element_count: 1, interactive_count: 1 },
    };

    expect(getActionPlan(som).map((item) => item.label)).toEqual(['Save']);
  });

  it('returns deterministic cache keys for equivalent action targets', () => {
    expect(
      getActionPlanCacheKey({
        id: 'e_7',
        role: 'text_input',
        actions: ['type', 'clear'],
        enabled: true,
        label: 'Search',
        name: 'q',
        input_type: 'text',
        placeholder: 'Search...',
      }),
    ).toBe('plasmate-action:v1:0b6b537f');
  });

  it('matches the shared action availability manifest', () => {
    const { som, action_targets } = loadActionAvailabilityFixture();

    expect(getActionPlan(som)).toEqual(action_targets);
  });

  it('indexes action targets for replay', () => {
    const { som, action_targets } = loadActionAvailabilityFixture();
    const save = action_targets.find((target) => target.id === 'e_save')!;
    const billing = action_targets[action_targets.length - 1];
    const index = getActionPlanIndex(som);

    expect(index.byId.e_save).toEqual(save);
    expect(index.byCacheKey[save.cache_key]).toEqual(save);
    expect(index.byHtmlId['save-button']).toEqual(save);
    expect(index.byTestId['settings-save']).toEqual(save);
    expect(index.byHref['/billing']).toEqual(billing);
    expect(index.byLabel.Save).toEqual(save);
    expect(index.byRole.button.map((target) => target.id)).toEqual(['e_save', 'e_preview']);
    expect(index.byAction.click.map((target) => target.id)).toEqual([
      'e_save',
      'e_preview',
      'e_billing',
    ]);
    expect(findActionTarget(som, 'e_save')).toEqual(save);
    expect(findActionTarget(som, save.cache_key)).toEqual(save);
    expect(findActionTarget(som, 'save-button')).toEqual(save);
    expect(findActionTarget(som, 'settings-save')).toEqual(save);
    expect(findActionTarget(som, ' /billing ')).toEqual(billing);
    expect(findActionTarget(som, 'Save', { by: 'label' })).toEqual(save);
    expect(findActionTarget(som, 'settings-save', { by: 'test_id' })).toEqual(save);
    expect(findActionTargetById(som, 'e_save')).toEqual(save);
    expect(findActionTargetByCacheKey(som, save.cache_key)).toEqual(save);
    expect(findActionTargetByHtmlId(som, 'save-button')).toEqual(save);
    expect(findActionTargetByTestId(som, 'settings-save')).toEqual(save);
    expect(findActionTargetByHref(som, ' /billing ')).toEqual(billing);
    expect(findActionTargetsByHref(som, '/bill')).toEqual([billing]);
    expect(findActionTargetsByHref(som, '/billing', { exact: true })).toEqual([billing]);
    expect(findActionTargetByLabel(som, 'Save')).toEqual(save);
    expect(findActionTargetsByLabel(som, 'save')).toEqual([save]);
    expect(findActionTargetsByLabel(som, '')).toEqual([]);
    expect(findActionTargetsByLabel(som, '  \n\t')).toEqual([]);
    expect(findActionTargetsByRole(som, 'button')).toEqual([
      action_targets[2],
      action_targets[3],
    ]);
    expect(findActionTargetsByAction(som, 'click')).toEqual([
      action_targets[2],
      action_targets[3],
      billing,
    ]);
    expect(findActionTarget(som, 'settings-save', { enabledOnly: true })).toBeUndefined();
    expect(findActionTargetsByHref(som, '/billing', { enabledOnly: true })).toEqual([billing]);
    expect(findActionTarget(som, 'Save', { by: 'label', enabledOnly: true })).toBeUndefined();
    expect(findActionTargetsByRole(som, 'button', { enabledOnly: true })).toEqual([]);
    expect(findActionTargetsByAction(som, 'click', { enabledOnly: true })).toEqual([
      billing,
    ]);
  });

  it('normalizes role and action keys in the replay index', () => {
    const uppercase: Som = {
      ...FIXTURE,
      regions: FIXTURE.regions.map((region) => ({
        ...region,
        elements: region.elements.map((element) => ({
          ...element,
          role: element.role.toUpperCase() as typeof element.role,
          actions: element.actions?.map((action) => action.toUpperCase() as typeof action),
        })),
      })),
    };

    const index = getActionPlanIndex(uppercase);

    expect(index.byRole.link.map((target) => target.id)).toEqual(['e_1', 'e_2', 'e_5']);
    expect(index.byAction.click.map((target) => target.id)).toEqual([
      'e_1',
      'e_2',
      'e_5',
      'e_8',
    ]);
    expect(index.byRole.LINK).toBeUndefined();
    expect(index.byAction.CLICK).toBeUndefined();
  });

  it('accepts heading-level aliases for action targets', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_headings',
          role: 'content',
          elements: [
            {
              id: 'action-heading',
              role: 'heading',
              text: 'Expandable section',
              actions: ['click'],
              attrs: { level: 2 },
            },
          ],
        },
      ],
    };

    for (const alias of [
      'h2',
      'heading2',
      'h-2',
      'heading-2',
      'h 2',
      'heading 2',
      'role:h2',
      "role = 'heading 2'",
      '"h-2"',
    ]) {
      expect(findActionTargetsByRole(som, alias).map((item) => item.id)).toEqual([
        'action-heading',
      ]);
    }
    expect(findActionTargetsByRole(som, 'heading7')).toEqual([]);
  });

  it('filters blocked targets from enabled action indexes', () => {
    const { som } = loadActionAvailabilityFixture();
    const enabled = getEnabledActionPlan(som);
    const index = getActionPlanIndex(som, { enabledOnly: true });

    expect(enabled.every((target) => target.enabled)).toBe(true);
    expect(index.byId.e_save).toBeUndefined();
    expect(index.byTestId['settings-save']).toBeUndefined();
    expect(index.byLabel.Save).toBeUndefined();
    expect(index.byRole.button).toBeUndefined();
    expect(index.byAction.click.map((target) => target.id)).toEqual(['e_billing']);
    expect(index.byId.e_plan).toBeDefined();
  });

  it('preserves replay targets with reserved object-property names', () => {
    const identifierSom: Som = {
      som_version: '1.0',
      url: 'fixture',
      title: '',
      lang: 'en',
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: '__proto__',
              role: 'button',
              html_id: 'constructor',
              label: 'toString',
              actions: ['click'],
              attrs: { test_id: 'hasOwnProperty' },
            },
          ],
        },
      ],
      meta: { html_bytes: 1, som_bytes: 1, element_count: 1, interactive_count: 1 },
    };
    const index = getActionPlanIndex(identifierSom);

    expect(index.byId['__proto__']?.id).toBe('__proto__');
    expect(index.byHtmlId.constructor?.id).toBe('__proto__');
    expect(index.byTestId.hasOwnProperty?.id).toBe('__proto__');
    expect(index.byLabel.toString?.id).toBe('__proto__');

    const bucketSom = {
      ...identifierSom,
      regions: [
        {
          ...identifierSom.regions[0],
          elements: [{ id: 'bucket-collision', role: '__proto__', actions: ['__proto__'] }],
        },
      ],
    } as unknown as Som;
    const bucketIndex = getActionPlanIndex(bucketSom);

    expect(bucketIndex.byRole['__proto__'].map((target) => target.id)).toEqual([
      'bucket-collision',
    ]);
    expect(bucketIndex.byAction['__proto__'].map((target) => target.id)).toEqual([
      'bucket-collision',
    ]);
  });
});

describe('getLinks', () => {
  it('returns all links with text, href, id', () => {
    const links = getLinks(FIXTURE);
    expect(links).toHaveLength(3);
    expect(links[0]).toEqual({ text: 'Home', href: '/', id: 'e_1' });
    expect(links[2]).toEqual({ text: 'Learn more', href: 'https://example.org', id: 'e_5' });
  });

  it('falls back to labels for accessible-only links', () => {
    const links = getLinks({
      ...FIXTURE,
      regions: [
        {
          id: 'r_nav',
          role: 'navigation',
          elements: [
            {
              id: 'icon_docs',
              role: 'link',
              label: 'Docs',
              actions: ['click'],
              attrs: { href: '/docs' },
            },
          ],
        },
      ],
      meta: { html_bytes: 100, som_bytes: 50, element_count: 1, interactive_count: 1 },
    });

    expect(links).toEqual([{ text: 'Docs', href: '/docs', id: 'icon_docs' }]);
  });
});

describe('getForms', () => {
  it('returns form regions', () => {
    const forms = getForms(FIXTURE);
    expect(forms).toHaveLength(1);
    expect(forms[0].id).toBe('r_form');
    expect(forms[0].action).toBe('/search');
  });

  it('matches serialized region roles case-insensitively', () => {
    const uppercaseRegions: Som = {
      ...FIXTURE,
      regions: FIXTURE.regions.map((region) => ({
        ...region,
        role: region.role.toUpperCase() as typeof region.role,
      })),
    };

    expect(getForms(uppercaseRegions).map((region) => region.id)).toEqual(['r_form']);
  });
});

describe('getInputs', () => {
  it('returns input elements', () => {
    const inputs = getInputs(FIXTURE);
    expect(inputs).toHaveLength(1);
    expect(inputs[0].role).toBe('text_input');
    expect(inputs[0].label).toBe('Search');
  });
});

describe('getHeadings', () => {
  it('returns headings with level', () => {
    const headings = getHeadings(FIXTURE);
    expect(headings).toHaveLength(1);
    expect(headings[0]).toEqual({ level: 1, text: 'Welcome', id: 'e_3' });
  });
});

describe('getText', () => {
  it('extracts all text content', () => {
    const text = getText(FIXTURE);
    expect(text).toContain('Home');
    expect(text).toContain('Welcome');
    expect(text).toContain('This is a test page.');
    expect(text).toContain('Learn more');
    expect(text).toContain('Search');
    expect(text).toContain('Go');
  });

  it('includes compiled list items', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_list',
              role: 'list',
              attrs: {
                ordered: false,
                items: [{ text: 'Install' }, { text: 'Configure' }],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    const text = getText(som);
    expect(text).toContain('Install');
    expect(text).toContain('Configure');

    const byRegion = getTextByRegion(som);
    expect(byRegion).toHaveLength(1);
    expect(byRegion[0].role).toBe('main');
    expect(byRegion[0].text).toContain('Install');
    expect(byRegion[0].text).toContain('Configure');
  });

  it('includes compiled table rows', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_table',
              role: 'table',
              attrs: {
                headers: ['Plan', 'Price'],
                rows: [
                  ['Starter', '$9'],
                  ['Pro', '$29'],
                ],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    const text = getText(som);
    expect(text).toContain('Plan | Price');
    expect(text).toContain('Starter | $9');
    expect(text).toContain('Pro | $29');

    const byRegion = getTextByRegion(som);
    expect(byRegion).toHaveLength(1);
    expect(byRegion[0].role).toBe('main');
    expect(byRegion[0].text).toContain('Plan | Price');
    expect(byRegion[0].text).toContain('Starter | $9');
    expect(byRegion[0].text).toContain('Pro | $29');
  });

  it('includes compiled select options', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_select',
              role: 'select',
              attrs: {
                options: [
                  { value: 'us', text: 'United States' },
                  { value: 'ca', text: 'Canada' },
                ],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    const text = getText(som);
    expect(text).toContain('United States');
    expect(text).toContain('Canada');

    const byRegion = getTextByRegion(som);
    expect(byRegion).toHaveLength(1);
    expect(byRegion[0].role).toBe('main');
    expect(byRegion[0].text).toContain('United States');
    expect(byRegion[0].text).toContain('Canada');
  });

  it('includes compiled table captions', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_table',
              role: 'table',
              attrs: {
                caption: 'Plans',
                headers: ['Plan', 'Price'],
                rows: [
                  ['Starter', '$9'],
                  ['Pro', '$29'],
                ],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    const text = getText(som);
    expect(text).toContain('Plans');
    expect(text.indexOf('Plans')).toBeLessThan(text.indexOf('Plan | Price'));
    expect(text).toContain('Plan | Price');
    expect(text).toContain('Starter | $9');

    const byRegion = getTextByRegion(som);
    expect(byRegion).toHaveLength(1);
    expect(byRegion[0].role).toBe('main');
    expect(byRegion[0].text).toContain('Plans');
    expect(byRegion[0].text.indexOf('Plans')).toBeLessThan(
      byRegion[0].text.indexOf('Plan | Price'),
    );
    expect(byRegion[0].text).toContain('Plan | Price');
    expect(byRegion[0].text).toContain('Starter | $9');
  });
});

describe('getTextByRegion', () => {
  it('groups text by region', () => {
    const byRegion = getTextByRegion(FIXTURE);
    expect(byRegion).toHaveLength(3);

    const nav = byRegion.find((r) => r.region === 'r_nav')!;
    expect(nav.role).toBe('navigation');
    expect(nav.text).toContain('Home');
    expect(nav.text).toContain('About');

    const content = byRegion.find((r) => r.region === 'r_content')!;
    expect(content.text).toContain('Welcome');

    const form = byRegion.find((r) => r.region === 'r_form')!;
    expect(form.text).toContain('Search');
  });
});

describe('getCompressionRatio', () => {
  it('calculates html_bytes / som_bytes', () => {
    const ratio = getCompressionRatio(FIXTURE);
    expect(ratio).toBe(5000 / 800);
    expect(ratio).toBeCloseTo(6.25);
  });

  it('returns infinity when som_bytes is zero', () => {
    expect(getCompressionRatio({ ...FIXTURE, meta: { ...FIXTURE.meta, som_bytes: 0 } })).toBe(
      Infinity,
    );
  });
});

describe('getTokenEstimate', () => {
  it('estimates tokens from som_bytes', () => {
    expect(getTokenEstimate(FIXTURE)).toBe(200);
  });

  it('rounds partial tokens up', () => {
    expect(
      getTokenEstimate({ ...FIXTURE, meta: { ...FIXTURE.meta, som_bytes: 801 } }),
    ).toBe(201);
  });
});

describe('toMarkdown', () => {
  it('produces markdown with title', () => {
    const md = toMarkdown(FIXTURE);
    expect(md).toContain('# Example Domain');
  });

  it('includes headings at correct level', () => {
    const md = toMarkdown(FIXTURE);
    expect(md).toContain('## Welcome');
  });

  it('includes links as markdown links', () => {
    const md = toMarkdown(FIXTURE);
    expect(md).toContain('[Home](/)');
    expect(md).toContain('[About](/about)');
    expect(md).toContain('[Learn more](https://example.org)');
  });

  it('uses labels for markdown links without text', () => {
    const md = toMarkdown({
      ...FIXTURE,
      regions: [
        {
          id: 'r_nav',
          role: 'navigation',
          elements: [
            {
              id: 'icon_docs',
              role: 'link',
              label: 'Docs',
              actions: ['click'],
              attrs: { href: '/docs' },
            },
          ],
        },
      ],
      meta: { html_bytes: 100, som_bytes: 50, element_count: 1, interactive_count: 1 },
    });

    expect(md).toContain('[Docs](/docs)');
  });

  it('includes paragraph text', () => {
    const md = toMarkdown(FIXTURE);
    expect(md).toContain('This is a test page.');
  });

  it('includes image', () => {
    const md = toMarkdown(FIXTURE);
    expect(md).toContain('![Logo](/logo.png)');
  });

  it('includes form section', () => {
    const md = toMarkdown(FIXTURE);
    expect(md).toContain('### Form');
    expect(md).toContain('**Search** (text_input)');
    expect(md).toContain('[Go] (button)');
  });

  it('includes compiled table rows', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_table',
              role: 'table',
              attrs: {
                headers: ['Plan', 'Price'],
                rows: [
                  ['Starter', '$9'],
                  ['Pro', '$29'],
                ],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    const md = toMarkdown(som);
    expect(md).toContain('| Plan | Price |');
    expect(md).toContain('| Starter | $9 |');
    expect(md).toContain('| Pro | $29 |');
  });

  it('includes compiled table captions', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_table',
              role: 'table',
              attrs: {
                caption: 'Plans',
                headers: ['Plan', 'Price'],
                rows: [
                  ['Starter', '$9'],
                  ['Pro', '$29'],
                ],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    const md = toMarkdown(som);
    expect(md).toContain('Plans');
    expect(md.indexOf('Plans')).toBeLessThan(md.indexOf('| Plan | Price |'));
    expect(md).toContain('| Plan | Price |');
    expect(md).toContain('| Starter | $9 |');
  });

  it('includes compiled select options', () => {
    const som: Som = {
      ...FIXTURE,
      regions: [
        {
          id: 'r_main',
          role: 'main',
          elements: [
            {
              id: 'e_select',
              role: 'select',
              attrs: {
                options: [
                  { value: 'us', text: 'United States' },
                  { value: 'ca', text: 'Canada' },
                ],
              },
            },
          ],
        },
      ],
      meta: {
        html_bytes: 100,
        som_bytes: 50,
        element_count: 1,
        interactive_count: 0,
      },
    };

    const md = toMarkdown(som);
    expect(md).toContain('[Select: ]');
    expect(md).toContain('- United States');
    expect(md).toContain('- Canada');
    expect(md.indexOf('[Select: ]')).toBeLessThan(md.indexOf('- United States'));
    expect(md.indexOf('- United States')).toBeLessThan(md.indexOf('- Canada'));
  });
});

describe('filter', () => {
  it('filters elements by predicate', () => {
    const buttons = filter(FIXTURE, (el) => el.role === 'button');
    expect(buttons).toHaveLength(1);
    expect(buttons[0].text).toBe('Go');
  });

  it('returns empty for no matches', () => {
    expect(filter(FIXTURE, () => false)).toHaveLength(0);
  });
});
