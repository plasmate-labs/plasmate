import { describe, it } from 'node:test';
import * as assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { chmodSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { PassThrough, Readable } from 'node:stream';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import {
  Plasmate,
  SDK_VERSION,
  type ExtractLinksOptions,
  type ExtractTextOptions,
} from './index';

type ToolCall = { name: string; args: Record<string, unknown> };

describe('SDK version', () => {
  it('exports the runtime client version', () => {
    assert.equal(SDK_VERSION, '0.4.1');
  });
});

describe('compileHtml, compileFile and compileStream', () => {
  it('finds Cargo and home installs in a fresh shell but prefers PATH', () => {
    const home = mkdtempSync(join(tmpdir(), 'plasmate home '));
    const system = join(home, 'usr', 'local', 'bin');
    const local = join(home, '.local', 'bin');
    const bin = join(home, 'bin');
    const cargo = join(home, '.cargo', 'bin');
    const custom = join(home, 'custom cargo');
    const root = join(home, 'install root');
    try {
      mkdirSync(local, { recursive: true });
      mkdirSync(bin);
      const install = (dir: string, title: string) => writeFileSync(join(dir, 'plasmate'),
        `#!/bin/sh
/bin/cat >/dev/null
echo '{"title":"${title}","regions":[]}'
`, { mode: 0o755 });
      const compile = (env: NodeJS.ProcessEnv = {}) => execFileSync(process.execPath, ['-e', `
        // Simulate the account directory without touching the actual user's installs.
        require('node:os').homedir = () => process.argv[1];
        // Map the installer's system destination into the fixture for this child only.
        const cp = require('node:child_process');
        const exec = cp.execFile;
        cp.execFile = (file, args, options, callback) => {
          options.env.PATH = options.env.PATH.split(':')
            .map(dir => dir === '/usr/local/bin' ? process.argv[2] : dir).join(':');
          return exec(file, args, options, callback);
        };
        const { Plasmate } = require('./index.js');
        new Plasmate().compileHtml('<main/>').then(som => console.log(som.title));
      `, home, system], { cwd: __dirname, env: { HOME: home, PATH: bin, ...env }, encoding: 'utf8' }).trim();
      mkdirSync(system, { recursive: true });
      install(system, 'System');
      assert.equal(compile(), 'System');
      mkdirSync(cargo, { recursive: true });
      install(cargo, 'Cargo');
      assert.equal(compile(), 'Cargo');
      assert.equal(compile({ HOME: undefined }), 'Cargo');
      mkdirSync(join(custom, 'bin'), { recursive: true });
      // A project-specific Cargo cache may have no engine of its own.
      assert.equal(compile({ CARGO_HOME: custom }), 'Cargo');
      install(join(custom, 'bin'), 'Custom');
      assert.equal(compile({ CARGO_HOME: custom }), 'Custom');
      mkdirSync(join(root, 'bin'), { recursive: true });
      install(join(root, 'bin'), 'Root');
      assert.equal(compile({ CARGO_HOME: custom, CARGO_INSTALL_ROOT: root }), 'Root');
      install(local, 'Home');
      assert.equal(compile(), 'Home');
      install(bin, 'Path');
      assert.equal(compile(), 'Path');
    } finally {
      rmSync(home, { recursive: true, force: true });
    }
  });

  it('uses the exported installer directory unless a binary is specified', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate install '));
    const previous = process.env.PLASMATE_INSTALL_DIR;
    try {
      writeFileSync(join(directory, 'plasmate'), `#!/usr/bin/env node
require('node:fs').readFileSync(0);
console.log(JSON.stringify({ title: 'Local engine', regions: [] }));
`, { mode: 0o755 });
      process.env.PLASMATE_INSTALL_DIR = directory;
      const client = new Plasmate();
      assert.equal((await client.compileHtml('<main/>')).title, 'Local engine');
      const explicit = new Plasmate({ binary: join(directory, 'missing') });
      await assert.rejects(explicit.compileHtml('<main/>'), { code: 'ENOENT' });
    } finally {
      if (previous === undefined) delete process.env.PLASMATE_INSTALL_DIR;
      else process.env.PLASMATE_INSTALL_DIR = previous;
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('compiles saved HTML without starting MCP', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-compile-'));
    const binary = join(directory, 'local engine');
    try {
      writeFileSync(binary, `#!/usr/bin/env node
const assert = require('node:assert/strict');
assert.deepEqual(process.argv.slice(2), ['compile', '--url', 'https://store.invalid/']);
assert.equal(require('node:fs').readFileSync(0, 'utf8'), '<title>Café</title>');
console.log(JSON.stringify({ title: 'Café', regions: [] }));
`, { mode: 0o755 });
      const client = new Plasmate({ binary });
      const som = await client.compileHtml('<title>Café</title>', { url: 'https://store.invalid/' });
      assert.equal(som.title, 'Café');
      const stream = Readable.from(['<title>', Buffer.from('Café'), '</title>']);
      assert.deepEqual(await client.compileStream(stream, { url: 'https://store.invalid/' }), som);
      assert.equal(client.isStarted, false);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('returns native Markdown verbatim for local HTML, files and streams', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-markdown-'));
    const binary = join(directory, 'engine');
    try {
      writeFileSync(binary, `#!/usr/bin/env node
const assert = require('node:assert/strict');
assert.deepEqual(process.argv.slice(2, 5), ['compile', '--format', 'markdown']);
require('node:fs').readFileSync(0);
console.log('# Café');
`, { mode: 0o755 });
      const client = new Plasmate({ binary });
      const options = { format: 'markdown' } as const;
      const html = '<title>Café</title>';
      const markdown: string = await client.compileHtml(html, options);
      assert.equal(markdown, '# Café\n');
      assert.equal(await client.compileFile('page.html', options), markdown);
      assert.equal(await client.compileStream(Readable.from([html]), options), markdown);
      assert.equal(client.isStarted, false);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('passes a saved file directly to the engine and propagates read failures', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-file-'));
    const binary = join(directory, 'local engine');
    const path = join(directory, 'saved page.html');
    try {
      writeFileSync(path, '<title>Store</title>');
      writeFileSync(binary, `#!/usr/bin/env node
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = ${JSON.stringify(path)};
assert.deepEqual(process.argv.slice(2), ['compile', '--file=' + path, '--url', 'https://store.invalid/']);
assert.equal(fs.readFileSync(0, 'utf8'), '');
assert.equal(fs.readFileSync(path, 'utf8'), '<title>Store</title>');
console.log(JSON.stringify({ title: 'Store', regions: [] }));
`, { mode: 0o755 });
      const client = new Plasmate({ binary });
      const options = { url: 'https://store.invalid/' };
      assert.equal((await client.compileFile(path, options)).title, 'Store');
      rmSync(path);
      await assert.rejects(client.compileFile(path, options), /ENOENT/);
      assert.equal(client.isStarted, false);
    } finally {
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('rejects a broken stream instead of returning a partial document', async () => {
    const client = new Plasmate({ binary: process.execPath });
    const source = Readable.from((async function* () {
      yield '<main>';
      throw new Error('source interrupted');
    })());
    await assert.rejects(client.compileStream(source), /source interrupted/);
    assert.equal(client.isStarted, false);
  });

  it('rejects when the native engine is missing', async () => {
    const client = new Plasmate({ binary: '/missing/plasmate' });
    await assert.rejects(client.compileHtml('<main>Store</main>'), { code: 'ENOENT' });
    const stalled = new PassThrough();
    await assert.rejects(client.compileStream(stalled), { code: 'ENOENT' });
    assert.equal(stalled.destroyed, true);
  });
});

describe('read selectors', () => {
  it('forwards selector options through fetch and text reads', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const calls: ToolCall[] = [];
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name, args) => {
      calls.push({ name, args });
      return name === 'extract_text' ? 'text' : {};
    };

    await browser.fetchPage('fixture', { selector: 'main' });
    await browser.som('fixture', { selector: 'interactive' });
    const extractTextOptions: ExtractTextOptions = {
      javascript: false,
      maxChars: 120,
      selector: 'content',
    };
    await browser.extractText('fixture', extractTextOptions);
    const extractLinksOptions: ExtractLinksOptions = {
      javascript: false,
      maxLinks: 3,
      selector: 'main',
    };
    await browser.extractLinks('fixture', extractLinksOptions);

    assert.deepEqual(calls, [
      { name: 'fetch_page', args: { url: 'fixture', selector: 'main' } },
      { name: 'fetch_page', args: { url: 'fixture', selector: 'interactive' } },
      {
        name: 'extract_text',
        args: { url: 'fixture', javascript: false, max_chars: 120, selector: 'content' },
      },
      { name: 'extract_links', args: { url: 'fixture', javascript: false, max_links: 3, selector: 'main' } },
    ]);
    browser.close();
  });
});

describe('inspectPage payload', () => {
  it('forwards bounded visual options and omits defaults', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    const calls: ToolCall[] = [];
    client.callTool = async (name, args) => {
      calls.push({ name, args });
      return { som: {} };
    };

    assert.deepEqual(await browser.inspectPage('fixture', {
      javascript: true,
      selector: 'main',
      visualMode: 'never',
      width: 800,
      height: 600,
      screenshotTimeoutMs: 1000,
    }), { som: {} });
    await browser.inspectPage('fixture');

    assert.deepEqual(calls, [
      {
        name: 'inspect_page',
        args: {
          url: 'fixture',
          javascript: true,
          selector: 'main',
          visual_mode: 'never',
          width: 800,
          height: 600,
          screenshot_timeout_ms: 1000,
        },
      },
      { name: 'inspect_page', args: { url: 'fixture' } },
    ]);
    browser.close();
  });
});

describe('transport lifecycle', () => {
  it('reports whether the MCP transport is initialized', async () => {
    const browser = new Plasmate({ binary: 'unused' });

    assert.equal(browser.isStarted, false);

    const client = browser as unknown as {
      initialized: boolean;
      process: { exitCode: number | null } | null;
    };
    client.process = { exitCode: null };
    client.initialized = true;

    assert.equal(browser.isStarted, true);

    client.process = { exitCode: 1 };
    assert.equal(browser.isStarted, false);
    client.process = null;
    browser.close();
  });

  it('rejects pending requests when the client closes', async () => {
    const browser = new Plasmate({ binary: 'unused', timeout: 60_000 });
    const client = browser as unknown as {
      rpc: (method: string) => Promise<unknown>;
      send: (request: unknown) => void;
    };
    client.send = () => {};

    const request = client.rpc('slow_request');
    browser.close();

    await assert.rejects(request, /Plasmate client closed/);
  });

  it('restarts when the initialized MCP process has exited', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      initialized: boolean;
      process: { exitCode: number | null } | null;
      startTransport: () => Promise<void>;
      ensureStarted: () => Promise<void>;
    };
    client.initialized = true;
    client.process = { exitCode: 1 };
    let starts = 0;
    client.startTransport = async () => {
      starts += 1;
      client.initialized = true;
    };

    await client.ensureStarted();

    assert.equal(starts, 1);
    client.process = null;
    browser.close();
  });
  it('allows a later request to retry after startup fails', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      startTransport: () => Promise<void>;
      ensureStarted: () => Promise<void>;
    };
    let starts = 0;
    client.startTransport = async () => {
      starts += 1;
      if (starts === 1) throw new Error('startup failed');
    };

    await assert.rejects(client.ensureStarted(), /startup failed/);
    await client.ensureStarted();

    assert.equal(starts, 2);
    browser.close();
  });

  it('allows callers to eagerly start the transport', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      startTransport: () => Promise<void>;
      initialized: boolean;
      process: { exitCode: number | null; kill: () => void } | null;
    };
    let starts = 0;
    client.startTransport = async () => {
      starts += 1;
      client.initialized = true;
      client.process = { exitCode: null, kill: () => {} };
    };

    await browser.start();

    assert.equal(starts, 1);
    assert.equal(browser.isStarted, true);
    browser.close();
  });

  it('rejects promptly when the MCP binary cannot be spawned', async () => {
    const browser = new Plasmate({ binary: '/definitely/missing/plasmate', timeout: 500 });
    let emitted: Error | undefined;
    browser.once('error', error => { emitted = error; });
    const client = browser as unknown as { process: unknown; readline: unknown };
    const startedAt = Date.now();

    await assert.rejects(browser.start(), /ENOENT|spawn/);
    assert.ok(emitted);
    assert.ok(Date.now() - startedAt < 400);

    // The once listener is gone. A first fetch must still give a catchable install error.
    await assert.rejects(browser.fetchPage('fixture'), {
      code: 'ENOENT',
      message: /Install the native Plasmate engine/,
    });
    assert.equal(client.process, null);
    assert.equal(client.readline, null);
    browser.close();
  });
});

describe('extractText payload', () => {
  it('keeps JSON-looking and empty extract_text as strings', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    const name = request.params.name;
    const text = name === 'extract_text'
      ? (request.params.arguments.url === 'empty' ? '' : '{"headline":"ok"}')
      : JSON.stringify({ title: 'Example' });
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { content: [{ type: 'text', text }] },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      assert.equal(await browser.extractText('json-page'), '{"headline":"ok"}');
      assert.equal(await browser.extractText('empty'), '');
      assert.deepEqual(await browser.fetchPage('fixture'), { title: 'Example' });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('keeps plain extract_links output as a string', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { content: [{ type: 'text', text: 'https://example.test/a\\nhttps://example.test/b' }] },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      assert.equal(
        await browser.extractLinks('fixture'),
        'https://example.test/a\nhttps://example.test/b',
      );
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('uses structuredContent when a tool omits text content', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    const result = request.params.name === 'extract_text'
      ? 'structured text'
      : { title: 'Structured Example' };
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { content: [], structuredContent: { result } },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      assert.equal(await browser.extractText('fixture'), 'structured text');
      assert.deepEqual(await browser.fetchPage('fixture'), { title: 'Structured Example' });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('combines text content blocks in order', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: {
        content: [
          { type: 'image', data: 'ignored' },
          { type: 'text', text: 'progress' },
          { type: 'text', text: JSON.stringify({ ok: true }) },
        ],
      },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      assert.deepEqual(await browser.fetchPage('fixture'), { ok: true });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('parses JSON embedded before trailing diagnostics', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { content: [{ type: 'text', text: 'progress {"ok":true,"label":"[ready]"} trailing diagnostic' }] },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      assert.deepEqual(await browser.fetchPage('fixture'), { ok: true, label: '[ready]' });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('preserves nested structured payloads before trailing diagnostics', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { content: [{ type: 'text', text: 'progress {"outer":{"inner":[1,2]}} trailing diagnostic' }] },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      assert.deepEqual(await browser.fetchPage('fixture'), { outer: { inner: [1, 2] } });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('fails closed when a structured tool returns non-JSON text', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { content: [{ type: 'text', text: 'not-json' }] },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      await assert.rejects(browser.fetchPage('fixture'), (error: unknown) => {
        return error instanceof Error && error.message === 'Tool returned unparseable output';
      });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('uses the first text block when MCP content starts with another type', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: {
        content: [
          { type: 'image', data: 'ignored' },
          { type: 'text', text: JSON.stringify({ title: 'Example' }) },
        ],
      },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      assert.deepEqual(await browser.fetchPage('fixture'), { title: 'Example' });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });
});

describe('evaluate payload', () => {
  it('returns the JS value instead of the MCP result envelope', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name, args) => {
      assert.equal(name, 'evaluate');
      assert.deepEqual(args, { session_id: 's1', expression: 'document.title' });
      return { result: 'Example' };
    };

    assert.equal(await browser.evaluate('s1', 'document.title'), 'Example');
    browser.close();
  });

  it('keeps non-envelope payloads unchanged', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async () => ({ result: 'Example', extra: true });

    assert.deepEqual(await browser.evaluate('s1', 'document.title'), {
      result: 'Example',
      extra: true,
    });
    browser.close();
  });
});

describe('openPage payload', () => {
  it('builds session.som from the flat MCP open_page fields', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name, args) => {
      assert.equal(name, 'open_page');
      assert.deepEqual(args, { url: 'fixture' });
      return {
        session_id: 's1',
        title: 'Example',
        url: 'https://example.test/',
        cache_restored: false,
        regions: [{ id: 'r_main', role: 'main', elements: [] }],
      };
    };

    const session = await browser.openPage('fixture');
    assert.equal(session.sessionId, 's1');
    assert.equal(session.som.title, 'Example');
    assert.equal(session.som.url, 'https://example.test/');
    assert.equal(session.som.regions.length, 1);
    assert.equal(session.som.regions[0]?.id, 'r_main');
    browser.close();
  });

  it('forwards an initial SOM selector', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name, args) => {
      assert.equal(name, 'open_page');
      assert.deepEqual(args, { url: 'fixture', selector: 'main' });
      return { session_id: 's1', regions: [] };
    };

    await browser.openPage('fixture', { selector: 'main' });
    browser.close();
  });

  it('forwards opt-in action tracing', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name, args) => {
      assert.equal(name, 'open_page');
      assert.deepEqual(args, { url: 'fixture', trace: true });
      return { session_id: 's1', regions: [] };
    };

    await browser.openPage('fixture', { trace: true });
    browser.close();
  });
});

describe('navigateTo payload', () => {
  it('forwards the session URL and optional selector', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name, args) => {
      assert.equal(name, 'navigate_to');
      assert.deepEqual(args, {
        session_id: 's1',
        url: '/next',
        selector: 'main',
      });
      return {
        title: 'Next page',
        url: 'https://example.test/next',
        regions: [{ id: 'r_main', role: 'main', elements: [] }],
      };
    };

    const som = await browser.navigateTo('s1', '/next', { selector: 'main' });
    assert.equal(som.title, 'Next page');
    assert.equal(som.url, 'https://example.test/next');
    assert.equal(som.regions[0]?.id, 'r_main');
    browser.close();
  });

  it('forwards opt-in action tracing', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name, args) => {
      assert.equal(name, 'navigate_to');
      assert.deepEqual(args, {
        session_id: 's1',
        url: '/next',
        trace: true,
      });
      return {
        title: 'Next page',
        url: 'https://example.test/next',
        regions: [],
      };
    };

    await browser.navigateTo('s1', '/next', { trace: true });
    browser.close();
  });

  it('forwards an explicit action-tracing opt-out', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name, args) => {
      assert.equal(name, 'navigate_to');
      assert.deepEqual(args, {
        session_id: 's1',
        url: '/next',
        trace: false,
      });
      return { regions: [] };
    };

    await browser.navigateTo('s1', '/next', { trace: false });
    browser.close();
  });
});

describe('sessionStatus payload', () => {
  it('normalizes the session inventory into the Node SDK shape', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name, args) => {
      assert.equal(name, 'session_status');
      assert.deepEqual(args, {});
      return {
        active_sessions: 1,
        max_sessions: 10,
        available_sessions: 9,
        oldest_session_age_ms: 42,
        longest_idle_ms: 7,
        sessions: [{
          session_id: 's1',
          url: 'https://example.test/',
          title: 'Example',
          age_ms: 42,
          idle_ms: 7,
          has_page: true,
          has_structured_data: false,
          has_effective_html: true,
          node_count: 3,
          html_bytes: 120,
          effective_html_bytes: 120,
          som_bytes: 80,
          element_count: 2,
          interactive_count: 1,
          disabled_count: 0,
          readonly_count: 0,
        }],
      };
    };

    const status = await browser.sessionStatus();
    assert.equal(status.availableSessions, 9);
    assert.deepEqual(status.sessions[0], {
      sessionId: 's1',
      url: 'https://example.test/',
      title: 'Example',
      ageMs: 42,
      idleMs: 7,
      hasPage: true,
      hasStructuredData: false,
      hasEffectiveHtml: true,
      nodeCount: 3,
      htmlBytes: 120,
      effectiveHtmlBytes: 120,
      somBytes: 80,
      elementCount: 2,
      interactiveCount: 1,
      disabledCount: 0,
      readonlyCount: 0,
    });
    browser.close();
  });
});

describe('traceStatus payload', () => {
  it('forwards the session and normalizes trace inventory', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name, args) => {
      assert.equal(name, 'trace_status');
      assert.deepEqual(args, { session_id: 's1' });
      return {
        schema: 'plasmate.trace.v1',
        enabled: true,
        trace_id: 'trace-1',
        retained_events: 2,
        retained_bytes: 128,
        max_events: 128,
        max_bytes: 49152,
        next_sequence: 3,
        evicted_events: 1,
        oversized_events: 0,
        cleared_events: 0,
        retention: 'memory-only',
      };
    };

    assert.deepEqual(await browser.traceStatus('s1'), {
      schema: 'plasmate.trace.v1',
      enabled: true,
      traceId: 'trace-1',
      retainedEvents: 2,
      retainedBytes: 128,
      maxEvents: 128,
      maxBytes: 49152,
      nextSequence: 3,
      evictedEvents: 1,
      oversizedEvents: 0,
      clearedEvents: 0,
      retention: 'memory-only',
    });
    browser.close();
  });

  it('keeps malformed payloads within the public status shape', async () => {
    const browser = new Plasmate({ binary: 'unused' });
    const client = browser as unknown as {
      callTool: (name: string, args: Record<string, unknown>) => Promise<unknown>;
    };
    client.callTool = async (name) => name === 'trace_status'
      ? { enabled: 'yes', retained_events: '2', trace_id: 7 }
      : null;

    assert.deepEqual(await browser.traceStatus('s1'), {
      schema: '',
      enabled: false,
      traceId: '',
      retainedEvents: 0,
      retainedBytes: 0,
      maxEvents: 0,
      maxBytes: 0,
      nextSequence: 0,
      evictedEvents: 0,
      oversizedEvents: 0,
      clearedEvents: 0,
      retention: '',
    });
    assert.deepEqual(await browser.sessionStatus(), {
      activeSessions: 0,
      maxSessions: 0,
      availableSessions: 0,
      oldestSessionAgeMs: 0,
      longestIdleMs: 0,
      sessions: [],
    });
    browser.close();
  });
});

describe('protocol lifecycle', () => {
  it('uses a true notification for initialized', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'notifications/initialized') {
    if (Object.hasOwn(request, 'id')) process.exit(42);
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { content: [{ type: 'text', text: JSON.stringify({ ok: true }) }] },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      assert.deepEqual(await browser.fetchPage('fixture'), { ok: true });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('keeps a bounded message for empty tool errors', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { isError: true, content: [{ type: 'text', text: '' }] },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      await assert.rejects(browser.fetchPage('fixture'), (error: unknown) => {
        return error instanceof Error && error.message === 'Unknown error';
      });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('uses structured diagnostics when an error has no text block', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { isError: true, content: [], structuredContent: { error: { message: 'structured diagnostic' } } },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      await assert.rejects(browser.fetchPage('fixture'), (error: unknown) => {
        return error instanceof Error && error.message === 'structured diagnostic';
      });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('falls back when a nested structured diagnostic is empty', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { isError: true, content: [], structuredContent: { error: { message: '' }, message: 'fallback diagnostic' } },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      await assert.rejects(browser.fetchPage('fixture'), (error: unknown) => {
        return error instanceof Error && error.message === 'fallback diagnostic';
      });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('bounds oversized tool error diagnostics', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });
const diagnostic = 'x'.repeat(5000);

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: { isError: true, content: [{ type: 'text', text: diagnostic }] },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      await assert.rejects(browser.fetchPage('fixture'), (error: unknown) => {
        return error instanceof Error && error.message === `${'x'.repeat(199)}…`;
      });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('bounds oversized JSON-RPC error diagnostics', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({ jsonrpc: '2.0', id: request.id, error: { code: -32603, message: 'x'.repeat(5000) } });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      await assert.rejects(browser.fetchPage('fixture'), (error: unknown) => {
        return error instanceof Error && error.message === `${'x'.repeat(199)}…`;
      });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });

  it('reads error diagnostics from the first text block', async () => {
    const directory = mkdtempSync(join(tmpdir(), 'plasmate-node-sdk-'));
    const fixture = join(directory, 'mcp-fixture.js');
    writeFileSync(
      fixture,
      `#!/usr/bin/env node
import { createInterface } from 'node:readline';

const send = (value) => process.stdout.write(JSON.stringify(value) + '\\n');
const input = createInterface({ input: process.stdin });

input.on('line', (line) => {
  const request = JSON.parse(line);
  if (request.method === 'initialize') {
    send({ jsonrpc: '2.0', id: request.id, result: { protocolVersion: '2024-11-05' } });
  } else if (request.method === 'tools/call') {
    send({
      jsonrpc: '2.0',
      id: request.id,
      result: {
        isError: true,
        content: [
          { type: 'image', data: 'ignored' },
          { type: 'text', text: 'useful diagnostic' },
        ],
      },
    });
  }
});
`,
      'utf8',
    );
    chmodSync(fixture, 0o755);

    const browser = new Plasmate({ binary: fixture });
    try {
      await assert.rejects(browser.fetchPage('fixture'), (error: unknown) => {
        return error instanceof Error && error.message === 'useful diagnostic';
      });
    } finally {
      browser.close();
      rmSync(directory, { recursive: true, force: true });
    }
  });
});

describe('package entry points', () => {
  it('loads the advertised ESM package entry', () => {
    const script = `
      const module = await import('plasmate');
      if (typeof module.Plasmate !== 'function' || typeof module.findByRole !== 'function') {
        throw new Error('missing ESM SDK exports');
      }
    `;

    assert.doesNotThrow(() => {
      execFileSync(process.execPath, ['--input-type=module', '-e', script], {
        cwd: resolve(__dirname, '..'),
        stdio: 'pipe',
      });
    });
  });
});
