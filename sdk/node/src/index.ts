/**
 * Plasmate - Agent-native headless browser SDK for Node.js
 *
 * Communicates with the `plasmate mcp` process over stdio using JSON-RPC 2.0.
 *
 * @example
 * ```typescript
 * import { Plasmate } from 'plasmate';
 *
 * const browser = new Plasmate();
 *
 * // One-shot: fetch a page as SOM
 * const som = await browser.fetchPage('https://example.com');
 * console.log(som.title, som.regions.length);
 *
 * // Interactive: open, click, evaluate, close
 * const session = await browser.openPage('https://news.ycombinator.com');
 * const titles = await browser.evaluate(session.sessionId, 'document.title');
 * await browser.closePage(session.sessionId);
 *
 * // Clean up
 * browser.close();
 * ```
 */

import { ChildProcess, execFile, spawn } from 'child_process';
import { homedir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { createInterface, Interface } from 'readline';
import type { Readable } from 'node:stream';
import { pipeline } from 'node:stream/promises';
import { EventEmitter } from 'events';

/** Runtime version reported to the Plasmate MCP server and available to integrations. */
export const SDK_VERSION = '0.4.1';

// ---- SOM types (from specs/som-schema.json) ----

export type {
  Som,
  SomRegion,
  SomElement,
  SomElementAttrs,
  SomMeta,
  StructuredData,
  RegionRole,
  ElementRole,
  ElementAction,
  SemanticHint,
  SelectOption,
  ListItem,
  LinkElement,
  AriaState,
  SomShadowRoot,
} from './types';

// ---- SOM query helpers ----

export {
  findActionTarget,
  findByRole,
  findActionTargetByCacheKey,
  findActionTargetByHtmlId,
  findActionTargetById,
  findActionTargetByLabel,
  findActionTargetByTestId,
  findActionTargetByAccessKey,
  findActionTargetByHref,
  findActionTargetsByAction,
  findActionTargetsByHref,
  findActionTargetsByLabel,
  findActionTargetsByAccessKey,
  findActionTargetsByRole,
  findById,
  findByHtmlId,
  findByTestId,
  findByLabel,
  findByPlaceholder,
  findByAccessKey,
  findByTag,
  findInteractive,
  findByText,
  flatElements,
  getActionPlan,
  getActionPlanCacheKey,
  getActionPlanIndex,
  getEnabledActionPlan,
  getCompressionRatio,
  getTokenEstimate,
} from './query.js';

import type { Som } from './types';

type SomCompileOptions = { url?: string; format?: 'json' };
type MarkdownCompileOptions = { url?: string; format: 'markdown' };
type CompileOptions = SomCompileOptions | MarkdownCompileOptions;

export interface PageSession {
  sessionId: string;
  som: Som;
}

/** A compact inventory entry for one persistent browser session. */
export interface SessionSummary {
  sessionId: string;
  url: string | null;
  title: string | null;
  ageMs: number;
  idleMs: number;
  hasPage: boolean;
  hasStructuredData: boolean;
  hasEffectiveHtml: boolean;
  nodeCount: number;
  htmlBytes: number | null;
  effectiveHtmlBytes: number | null;
  somBytes: number | null;
  elementCount: number | null;
  interactiveCount: number | null;
  disabledCount: number | null;
  readonlyCount: number | null;
}

/** Capacity and page-state inventory for persistent browser sessions. */
export interface SessionStatus {
  activeSessions: number;
  maxSessions: number;
  availableSessions: number;
  oldestSessionAgeMs: number;
  longestIdleMs: number;
  sessions: SessionSummary[];
}

/** Bounded, privacy-safe tracing status for one browser session. */
export interface TraceStatus {
  schema: string;
  enabled: boolean;
  traceId: string;
  retainedEvents: number;
  retainedBytes: number;
  maxEvents: number;
  maxBytes: number;
  nextSequence: number;
  evictedEvents: number;
  oversizedEvents: number;
  clearedEvents: number;
  retention: string;
}

/** Options for the initial SOM returned by openPage. */
export interface OpenPageOptions {
  selector?: string;
  /** Opt in to bounded, privacy-safe in-memory action tracing for this session. */
  trace?: boolean;
}

/** Options for the SOM returned by navigateTo. */
export interface NavigateToOptions {
  selector?: string;
  /** Opt in to bounded, privacy-safe in-memory action tracing for this session. */
  trace?: boolean;
}

/** Screenshot behavior for bounded structured-first inspection. */
export type VisualMode = 'never' | 'auto' | 'always';

/** Options for bounded structured-first inspection with optional pixels. */
export interface InspectPageOptions {
  javascript?: boolean;
  selector?: string;
  visualMode?: VisualMode;
  width?: number;
  height?: number;
  screenshotTimeoutMs?: number;
}

/** Options for extracting bounded readable text from a page. */
export interface ExtractTextOptions {
  javascript?: boolean;
  maxChars?: number;
  selector?: string;
}

/** Options for extracting bounded, deduplicated links from a page. */
export interface ExtractLinksOptions {
  javascript?: boolean;
  maxLinks?: number;
  selector?: string;
}

interface OpenPagePayload {
  session_id?: string;
  som?: Som;
  title?: string;
  url?: string;
  lang?: string;
  som_version?: string;
  regions?: Som['regions'];
  meta?: Som['meta'];
  structured_data?: Som['structured_data'];
}

function emptySomMeta(): Som['meta'] {
  return {
    html_bytes: 0,
    som_bytes: 0,
    element_count: 0,
    interactive_count: 0,
  };
}

function somFromOpenPage(result: OpenPagePayload): Som {
  if (result.som && typeof result.som === 'object') {
    return result.som;
  }
  return {
    som_version: result.som_version ?? '1.0',
    url: result.url ?? '',
    title: result.title ?? '',
    lang: result.lang ?? '',
    regions: Array.isArray(result.regions) ? result.regions : [],
    meta: result.meta ?? emptySomMeta(),
    ...(result.structured_data ? { structured_data: result.structured_data } : {}),
  };
}

interface SessionStatusPayload {
  active_sessions?: number;
  max_sessions?: number;
  available_sessions?: number;
  oldest_session_age_ms?: number;
  longest_idle_ms?: number;
  sessions?: Array<{
    session_id?: string;
    url?: string | null;
    title?: string | null;
    age_ms?: number;
    idle_ms?: number;
    has_page?: boolean;
    has_structured_data?: boolean;
    has_effective_html?: boolean;
    node_count?: number;
    html_bytes?: number | null;
    effective_html_bytes?: number | null;
    som_bytes?: number | null;
    element_count?: number | null;
    interactive_count?: number | null;
    disabled_count?: number | null;
    readonly_count?: number | null;
  }>;
}

interface TraceStatusPayload {
  schema?: string;
  enabled?: boolean;
  trace_id?: string;
  retained_events?: number;
  retained_bytes?: number;
  max_events?: number;
  max_bytes?: number;
  next_sequence?: number;
  evicted_events?: number;
  oversized_events?: number;
  cleared_events?: number;
  retention?: string;
}

function statusRecord(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
    ? value as Record<string, unknown>
    : {};
}

function statusText(value: unknown): string {
  return typeof value === 'string' ? value : '';
}

function statusBool(value: unknown): boolean {
  return typeof value === 'boolean' ? value : false;
}

function statusInt(value: unknown): number {
  return typeof value === 'number' && Number.isInteger(value) ? value : 0;
}

function statusOptionalInt(value: unknown): number | null {
  return typeof value === 'number' && Number.isInteger(value) ? value : null;
}

function traceStatusFromPayload(result: unknown): TraceStatus {
  const payload = statusRecord(result);
  return {
    schema: statusText(payload.schema),
    enabled: statusBool(payload.enabled),
    traceId: statusText(payload.trace_id),
    retainedEvents: statusInt(payload.retained_events),
    retainedBytes: statusInt(payload.retained_bytes),
    maxEvents: statusInt(payload.max_events),
    maxBytes: statusInt(payload.max_bytes),
    nextSequence: statusInt(payload.next_sequence),
    evictedEvents: statusInt(payload.evicted_events),
    oversizedEvents: statusInt(payload.oversized_events),
    clearedEvents: statusInt(payload.cleared_events),
    retention: statusText(payload.retention),
  };
}

function sessionStatusFromPayload(result: unknown): SessionStatus {
  const payload = statusRecord(result);
  const sessions = Array.isArray(payload.sessions) ? payload.sessions : [];
  return {
    activeSessions: statusInt(payload.active_sessions),
    maxSessions: statusInt(payload.max_sessions),
    availableSessions: statusInt(payload.available_sessions),
    oldestSessionAgeMs: statusInt(payload.oldest_session_age_ms),
    longestIdleMs: statusInt(payload.longest_idle_ms),
    sessions: sessions.map((rawSession) => {
      const session = statusRecord(rawSession);
      return {
        sessionId: statusText(session.session_id),
        url: typeof session.url === 'string' ? session.url : null,
        title: typeof session.title === 'string' ? session.title : null,
        ageMs: statusInt(session.age_ms),
        idleMs: statusInt(session.idle_ms),
        hasPage: statusBool(session.has_page),
        hasStructuredData: statusBool(session.has_structured_data),
        hasEffectiveHtml: statusBool(session.has_effective_html),
        nodeCount: statusInt(session.node_count),
        htmlBytes: statusOptionalInt(session.html_bytes),
        effectiveHtmlBytes: statusOptionalInt(session.effective_html_bytes),
        somBytes: statusOptionalInt(session.som_bytes),
        elementCount: statusOptionalInt(session.element_count),
        interactiveCount: statusOptionalInt(session.interactive_count),
        disabledCount: statusOptionalInt(session.disabled_count),
        readonlyCount: statusOptionalInt(session.readonly_count),
      };
    }),
  };
}

function evaluateResult(payload: unknown): unknown {
  if (
    payload !== null &&
    typeof payload === 'object' &&
    !Array.isArray(payload) &&
    Object.keys(payload).length === 1 &&
    Object.prototype.hasOwnProperty.call(payload, 'result')
  ) {
    return (payload as { result: unknown }).result;
  }
  return payload;
}

export interface PlasmateOptions {
  /** Engine path. Defaults to plasmate in an absolute PLASMATE_INSTALL_DIR, then PATH, then ~/.local/bin, Cargo bin directories and /usr/local/bin on macOS and Linux. */
  binary?: string;
  /** Maximum time to wait for a response, in milliseconds. Default: 30000 */
  timeout?: number;
}

// ---- JSON-RPC ----

interface JsonRpcRequest {
  jsonrpc: '2.0';
  id?: number;
  method: string;
  params?: unknown;
}

interface JsonRpcResponse {
  jsonrpc: '2.0';
  id: number | null;
  result?: unknown;
  error?: { code: number; message: string; data?: unknown };
}

const MAX_TOOL_ERROR_CHARS = 200;

function boundedToolError(text: unknown): string {
  if (typeof text !== 'string' || text.length === 0) return 'Unknown error';
  const characters = Array.from(text);
  if (characters.length <= MAX_TOOL_ERROR_CHARS) return text;
  return `${characters.slice(0, MAX_TOOL_ERROR_CHARS - 1).join('')}…`;
}

function parseStructuredToolText(text: string): unknown {
  const stripped = text.trim();
  if (!stripped) return null;

  try {
    return JSON.parse(stripped);
  } catch {
    // Continue below for progress lines or diagnostics emitted before JSON.
  }

  for (const line of stripped.split(/\r?\n/).reverse()) {
    if (!line.trim()) continue;
    try {
      return JSON.parse(line.trim());
    } catch {
      // Try the next candidate line.
    }
  }

  for (let position = stripped.length - 1; position >= 0; position -= 1) {
    if (stripped[position] !== '{' && stripped[position] !== '[') continue;
    const end = findJsonValueEnd(stripped, position);
    if (end === null) continue;
    try {
      // The right-most opener may be a nested value. Prefer enclosing
      // objects/arrays so a diagnostic suffix cannot truncate a structured
      // payload.
      let payloadStart = position;
      let payloadEnd = end;
      for (let enclosing = position - 1; enclosing >= 0; enclosing -= 1) {
        if (stripped[enclosing] !== '{' && stripped[enclosing] !== '[') continue;
        const enclosingEnd = findJsonValueEnd(stripped, enclosing);
        if (enclosingEnd === null || enclosingEnd < payloadEnd) continue;
        try {
          JSON.parse(stripped.slice(enclosing, enclosingEnd));
          payloadStart = enclosing;
          payloadEnd = enclosingEnd;
        } catch {
          // Ignore unrelated delimiters in progress text.
        }
      }
      return JSON.parse(stripped.slice(payloadStart, payloadEnd));
    } catch {
      // Try the next object or array start from the right.
    }
  }

  throw new Error('Tool returned unparseable output');
}

/** Find the end of one balanced JSON object or array, ignoring quoted delimiters. */
function findJsonValueEnd(text: string, start: number): number | null {
  const expectedClosers: string[] = [];
  let inString = false;
  let escaped = false;

  for (let position = start; position < text.length; position += 1) {
    const character = text[position];

    if (inString) {
      if (escaped) {
        escaped = false;
      } else if (character === '\\') {
        escaped = true;
      } else if (character === '"') {
        inString = false;
      }
      continue;
    }

    if (character === '"') {
      inString = true;
    } else if (character === '{') {
      expectedClosers.push('}');
    } else if (character === '[') {
      expectedClosers.push(']');
    } else if (character === '}' || character === ']') {
      if (expectedClosers.pop() !== character) return null;
      if (expectedClosers.length === 0) return position + 1;
    }
  }

  return null;
}

function toolText(result: { content?: Array<{ type: string; text?: string }> }): string {
  return (result.content ?? [])
    .filter((item) => item.type === 'text' && typeof item.text === 'string')
    .map((item) => item.text as string)
    .join('\n');
}

function hasToolText(result: { content?: Array<{ type: string; text?: string }> }): boolean {
  return (result.content ?? []).some(
    (item) => item.type === 'text' && typeof item.text === 'string',
  );
}

function structuredToolError(result: { structuredContent?: unknown }): string {
  const structured = result.structuredContent;
  if (!structured || typeof structured !== 'object') return '';
  const error = (structured as { error?: unknown }).error;
  if (typeof error === 'string' && error) return error;
  if (error && typeof error === 'object') {
    const message = (error as { message?: unknown }).message;
    if (typeof message === 'string' && message) return message;
  }
  const message = (structured as { message?: unknown }).message;
  return typeof message === 'string' && message ? message : '';
}

// ---- Client ----

export class Plasmate extends EventEmitter {
  private process: ChildProcess | null = null;
  private readline: Interface | null = null;
  private nextId = 1;
  private pending = new Map<number, {
    resolve: (value: unknown) => void;
    reject: (error: Error) => void;
    timer: ReturnType<typeof setTimeout>;
  }>();
  private initialized = false;
  private initPromise: Promise<void> | null = null;
  private binary: string;
  private readonly useHomeFallback: boolean;
  private timeout: number;

  constructor(options: PlasmateOptions = {}) {
    super();
    const installDir = process.env.PLASMATE_INSTALL_DIR;
    this.binary = options.binary ?? (
      installDir && isAbsolute(installDir) ? join(installDir, 'plasmate') : 'plasmate'
    );
    this.useHomeFallback = options.binary === undefined && this.binary === 'plasmate';
    this.timeout = options.timeout ?? 30000;
  }

  private engineEnv(): NodeJS.ProcessEnv {
    if (!this.useHomeFallback || process.platform === 'win32') return process.env;
    const { PATH, CARGO_HOME, CARGO_INSTALL_ROOT } = process.env;
    let home = process.env.HOME;
    if (home === undefined) {
      try {
        home = homedir();
      } catch {
        // Containers without an OS account can still use PATH or explicit Cargo roots.
      }
    }
    const roots = [
      home && join(home, '.local'),
      CARGO_INSTALL_ROOT,
      CARGO_HOME,
      home && join(home, '.cargo'),
    ];
    // Keep each fallback a single absolute PATH entry in the child only.
    const bins = roots
      .filter((root): root is string => !!root && isAbsolute(root) && !root.includes(':'))
      .map(root => join(root, 'bin'));
    // install.sh prefers this directory when writable, even on a minimal PATH.
    bins.push('/usr/local/bin');
    const path = PATH ?? '/usr/bin:/bin';
    return { ...process.env, PATH: [path, ...bins].filter(Boolean).join(':') };
  }

  /** Whether the MCP transport is currently initialized and running. */
  get isStarted(): boolean {
    return this.initialized && this.process?.exitCode === null;
  }

  private rejectPending(error: Error): void {
    for (const [, entry] of this.pending) {
      clearTimeout(entry.timer);
      entry.reject(error);
    }
    this.pending.clear();
  }

  private clearTransport(child: ChildProcess): boolean {
    if (this.process !== child) return false;
    this.process = null;
    this.readline?.close();
    this.readline = null;
    return true;
  }

  // ---- Lifecycle ----

  private async ensureStarted(): Promise<void> {
    if (this.initialized && this.process && this.process.exitCode === null) return;
    if (this.initialized) this.initialized = false;
    if (this.initPromise) return this.initPromise;

    const initPromise = this.startTransport();
    this.initPromise = initPromise;
    try {
      await initPromise;
    } catch (error) {
      // A spawn or initialize failure must not make every later call reuse the
      // same rejected promise. The next request should be able to retry.
      if (this.initPromise === initPromise) this.initPromise = null;
      this.initialized = false;
      throw error;
    }
  }

  private async startTransport(): Promise<void> {
    const child = spawn(this.binary, ['mcp'], {
      env: this.engineEnv(),
      stdio: ['pipe', 'pipe', 'pipe'],
    });
    this.process = child;

    child.on('error', (err) => {
      if (!this.clearTransport(child)) return;
      this.initialized = false;
      this.initPromise = null;
      if ((err as NodeJS.ErrnoException).code === 'ENOENT') {
        err.message += '. Install the native Plasmate engine and check PATH or set the binary option.';
      }
      this.rejectPending(err);
      // An unhandled EventEmitter error would crash before callers can catch the rejection.
      if (this.listenerCount('error') > 0) this.emit('error', err);
    });

    child.on('exit', (code) => {
      if (!this.clearTransport(child)) return;
      this.initialized = false;
      this.initPromise = null;
      this.rejectPending(new Error(`Plasmate process exited with code ${code}`));
    });

    // Capture stderr for debugging
    child.stderr?.on('data', (data: Buffer) => {
      this.emit('log', data.toString());
    });

    // Parse stdout as newline-delimited JSON
    this.readline = createInterface({ input: child.stdout! });
    this.readline.on('line', (line: string) => {
      if (!line.trim()) return;
      try {
        const response: JsonRpcResponse = JSON.parse(line);
        if (response.id != null && this.pending.has(response.id)) {
          const entry = this.pending.get(response.id)!;
          this.pending.delete(response.id);
          clearTimeout(entry.timer);
          if (response.error) {
          const message = typeof response.error?.message === 'string' ? response.error.message : '';
          entry.reject(new Error(boundedToolError(message)));
          } else {
            entry.resolve(response.result);
          }
        }
      } catch {
        // Ignore non-JSON lines (e.g. tracing output)
      }
    });

    // Send initialize
    await this.rpc('initialize', {
      protocolVersion: '2024-11-05',
      capabilities: {},
      clientInfo: { name: 'plasmate-node-sdk', version: SDK_VERSION },
    });

    // Send initialized notification (no response expected)
    this.send({
      jsonrpc: '2.0',
      method: 'notifications/initialized',
    });

    this.initialized = true;
  }

  /** Start the MCP transport without sending a tool request. */
  async start(): Promise<void> {
    await this.ensureStarted();
  }

  /** Shut down the plasmate process. */
  close(): void {
    for (const [, entry] of this.pending) {
      clearTimeout(entry.timer);
      entry.reject(new Error('Plasmate client closed'));
    }
    this.pending.clear();
    if (this.process) {
      this.process.kill();
      this.process = null;
    }
    this.readline?.close();
    this.readline = null;
    this.initialized = false;
    this.initPromise = null;
  }

  // ---- Transport ----

  private send(request: JsonRpcRequest): void {
    if (!this.process?.stdin?.writable) {
      throw new Error('Plasmate process is not running');
    }
    this.process.stdin.write(JSON.stringify(request) + '\n');
  }

  private rpc(method: string, params?: unknown): Promise<unknown> {
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new Error(`Timeout waiting for response to ${method} (${this.timeout}ms)`));
      }, this.timeout);

      this.pending.set(id, { resolve, reject, timer });
      this.send({ jsonrpc: '2.0', id, method, params });
    });
  }

  private async callTool(name: string, args: Record<string, unknown>): Promise<unknown> {
    await this.ensureStarted();
    const result = await this.rpc('tools/call', { name, arguments: args }) as {
      content?: Array<{ type: string; text?: string }>;
      structuredContent?: { result?: unknown };
      isError?: boolean;
    };

    if (result.isError) {
      throw new Error(
        boundedToolError(toolText(result) || structuredToolError(result)),
      );
    }

    const hasText = hasToolText(result);
    const text = toolText(result);
    if (!hasText) return result.structuredContent?.result ?? null;
    if (name === 'extract_text' || name === 'extract_links') return text;
    if (!text) return result.structuredContent?.result ?? null;
    return parseStructuredToolText(text);
  }

  // ---- Stateless Tools ----

  /** Compile local HTML via stdin. The optional URL seeds IDs and is never fetched. */
  compileHtml(html: string, options: MarkdownCompileOptions): Promise<string>;
  compileHtml(html: string, options?: SomCompileOptions): Promise<Som>;
  compileHtml(html: string, options?: CompileOptions): Promise<Som | string>;
  compileHtml(html: string, options?: CompileOptions): Promise<Som | string> {
    return this.runCompile({ html }, options);
  }

  /** Compile a local HTML file directly in the native engine, without fetching the URL. */
  compileFile(path: string, options: MarkdownCompileOptions): Promise<string>;
  compileFile(path: string, options?: SomCompileOptions): Promise<Som>;
  compileFile(path: string, options?: CompileOptions): Promise<Som | string>;
  compileFile(path: string, options?: CompileOptions): Promise<Som | string> {
    return this.runCompile({ path }, options);
  }

  /** Pipe a UTF-8 HTML stream to the native compiler without buffering it in Node. */
  compileStream(stream: Readable, options: MarkdownCompileOptions): Promise<string>;
  compileStream(stream: Readable, options?: SomCompileOptions): Promise<Som>;
  compileStream(stream: Readable, options?: CompileOptions): Promise<Som | string>;
  compileStream(stream: Readable, options?: CompileOptions): Promise<Som | string> {
    return this.runCompile({ stream }, options);
  }

  private runCompile(
    input: { html: string } | { path: string } | { stream: Readable },
    { url, format }: CompileOptions = {},
  ): Promise<Som | string> {
    const args = ['compile'];
    if (format === 'markdown') args.push('--format', 'markdown');
    if ('path' in input) args.push(`--file=${input.path}`);
    if (url !== undefined) args.push('--url', url);

    return new Promise((resolve, reject) => {
      let sent: Promise<void> = Promise.resolve();
      const child = execFile(this.binary, args, {
        env: this.engineEnv(),
        timeout: this.timeout,
        maxBuffer: 16 * 1024 * 1024,
        encoding: 'utf8',
      }, (error, stdout) => {
        if (error) {
          reject(error);
          if ('stream' in input) input.stream.destroy();
          return;
        }
        try {
          const result = format === 'markdown' ? stdout : JSON.parse(stdout);
          resolve(sent.then(() => result));
        } catch {
          reject(new Error('plasmate compile returned invalid JSON'));
        }
      });
      if ('stream' in input) {
        sent = pipeline(input.stream, child.stdin!);
        sent.catch(error => {
          reject(error);
          child.kill();
        });
        return;
      }
      child.stdin!.on('error', reject);
      child.stdin!.end('html' in input ? input.html : undefined);
    });
  }

  /**
   * Convenience alias for `fetchPage` — fetch a page and return its typed SOM.
   *
   * @param url - URL to fetch
   * @param options.budget - Maximum output tokens (SOM will be truncated)
   * @param options.javascript - Enable JS execution (default: true)
   * @param options.selector - Optional SOM region, role, action, or element-id filter
   */
  async som(url: string, options?: {
    budget?: number;
    javascript?: boolean;
    selector?: string;
  }): Promise<Som> {
    return this.fetchPage(url, options);
  }

  /**
   * Fetch a page and return its Semantic Object Model.
   *
   * @param url - URL to fetch
   * @param options.budget - Maximum output tokens (SOM will be truncated)
   * @param options.javascript - Enable JS execution (default: true)
   * @param options.selector - Optional SOM region, role, action, or element-id filter
   */
  async fetchPage(url: string, options?: {
    budget?: number;
    javascript?: boolean;
    selector?: string;
  }): Promise<Som> {
    const args: Record<string, unknown> = { url };
    if (options?.budget != null) args.budget = options.budget;
    if (options?.javascript != null) args.javascript = options.javascript;
    if (options?.selector != null) args.selector = options.selector;
    return await this.callTool('fetch_page', args) as Som;
  }

  /**
   * Fetch a page and return clean, readable text only.
   *
   * @param url - URL to fetch
   * @param options.javascript - Enable JS execution (default: true)
   * @param options.maxChars - Maximum characters to return
   * @param options.selector - Optional SOM region, role, action, or element-id filter
   */
  async extractText(url: string, options?: ExtractTextOptions): Promise<string> {
    const args: Record<string, unknown> = { url };
    if (options?.javascript != null) args.javascript = options.javascript;
    if (options?.maxChars != null) args.max_chars = options.maxChars;
    if (options?.selector != null) args.selector = options.selector;
    return await this.callTool('extract_text', args) as string;
  }

  /**
   * Fetch a page and return deduplicated outbound URLs, one per line.
   *
   * @param url - URL to fetch
   * @param options.javascript - Enable JS execution (default: true)
   * @param options.maxLinks - Maximum number of URLs to return
   * @param options.selector - Optional SOM region, role, action, or element-id filter
   */
  async extractLinks(url: string, options?: ExtractLinksOptions): Promise<string> {
    const args: Record<string, unknown> = { url };
    if (options?.javascript != null) args.javascript = options.javascript;
    if (options?.maxLinks != null) args.max_links = options.maxLinks;
    if (options?.selector != null) args.selector = options.selector;
    return await this.callTool('extract_links', args) as string;
  }

  /**
   * Inspect a page as a bounded SOM report with optional screenshot data.
   * JavaScript is disabled and visual mode defaults to `auto` unless opted in.
   */
  async inspectPage(url: string, options?: InspectPageOptions): Promise<Record<string, unknown>> {
    const args: Record<string, unknown> = { url };
    if (options?.javascript === true) args.javascript = true;
    if (options?.selector != null) args.selector = options.selector;
    if (options?.visualMode != null && options.visualMode !== 'auto') {
      args.visual_mode = options.visualMode;
    }
    if (options?.width != null) args.width = options.width;
    if (options?.height != null) args.height = options.height;
    if (options?.screenshotTimeoutMs != null) {
      args.screenshot_timeout_ms = options.screenshotTimeoutMs;
    }
    return await this.callTool('inspect_page', args) as Record<string, unknown>;
  }

  // ---- Stateful Tools ----

  /**
   * Open a page in a persistent browser session.
   * Returns a session ID and the initial SOM.
   *
   * @param url - URL to open
   * @param options.selector - Optional SOM region, role, action, or element-id filter
   * @param options.trace - Opt in to bounded, privacy-safe in-memory action tracing
   */
  async openPage(url: string, options?: OpenPageOptions): Promise<PageSession> {
    const args: Record<string, unknown> = { url };
    if (options?.selector != null) args.selector = options.selector;
    if (options?.trace != null) args.trace = options.trace;
    const result = await this.callTool('open_page', args) as OpenPagePayload;
    return {
      sessionId: result.session_id ?? '',
      som: somFromOpenPage(result),
    };
  }

  /**
   * Navigate within an existing browser session.
   *
   * @param sessionId - Session ID from openPage
   * @param url - Absolute or session-relative URL
   * @param options.selector - Optional SOM region, role, action, or element-id filter
   * @param options.trace - Opt in to bounded, privacy-safe in-memory action tracing
   */
  async navigateTo(
    sessionId: string,
    url: string,
    options?: NavigateToOptions,
  ): Promise<Som> {
    const args: Record<string, unknown> = {
      session_id: sessionId,
      url,
    };
    if (options?.selector != null) args.selector = options.selector;
    if (options?.trace != null) args.trace = options.trace;
    return somFromOpenPage(
      await this.callTool('navigate_to', args) as OpenPagePayload,
    );
  }

  /**
   * Return capacity and page-state details for persistent browser sessions.
   */
  async sessionStatus(): Promise<SessionStatus> {
    return sessionStatusFromPayload(
      await this.callTool('session_status', {}) as SessionStatusPayload,
    );
  }

  /** Return bounded, privacy-safe action-tracing status for a browser session. */
  async traceStatus(sessionId: string): Promise<TraceStatus> {
    return traceStatusFromPayload(
      await this.callTool('trace_status', { session_id: sessionId }) as TraceStatusPayload,
    );
  }

  /**
   * Execute JavaScript in the page context.
   *
   * @param sessionId - Session ID from openPage
   * @param expression - JavaScript expression to evaluate
   */
  async evaluate(sessionId: string, expression: string): Promise<unknown> {
    return evaluateResult(
      await this.callTool('evaluate', {
        session_id: sessionId,
        expression,
      }),
    );
  }

  /**
   * Click an element by its SOM element ID.
   * Returns the updated SOM after the click.
   *
   * @param sessionId - Session ID from openPage
   * @param elementId - Element ID from SOM (e.g. 'e5')
   */
  async click(sessionId: string, elementId: string): Promise<Som> {
    return await this.callTool('click', {
      session_id: sessionId,
      element_id: elementId,
    }) as Som;
  }

  /**
   * Close a browser session and free resources.
   *
   * @param sessionId - Session ID to close
   */
  async closePage(sessionId: string): Promise<void> {
    await this.callTool('close_page', { session_id: sessionId });
  }
}

export default Plasmate;
