import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, renameSync, rmSync, symlinkSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { createPlasmateTools } from '../dist/index.js'

// Windows cannot spawn a shebang script directly with shell disabled.
if (process.platform === 'win32') process.exit(0)

const binary = fileURLToPath(
  new URL('./fixtures/reject-tools.cjs', import.meta.url)
)
await assert.rejects(createPlasmateTools({ binary }), /Discovery failed/)

// Simulate a fresh shell with only Node on PATH and the engine in HOME.
const home = mkdtempSync(join(tmpdir(), 'plasmate home '))
const original = process.env
try {
  const local = join(home, '.local', 'bin')
  mkdirSync(local, { recursive: true })
  symlinkSync(process.execPath, join(home, 'node'))
  writeFileSync(join(local, 'plasmate'), `#!/usr/bin/env node
const lines = require('node:readline').createInterface({ input: process.stdin })
lines.on('line', line => {
  const { id, method, params } = JSON.parse(line)
  if (id === undefined) return
  const result = method === 'initialize'
    ? { protocolVersion: params.protocolVersion, capabilities: { tools: {} },
        serverInfo: { name: 'home', version: '1' } }
    : { tools: [{ name: 'fetch_page', inputSchema: { type: 'object' } }] }
  console.log(JSON.stringify({ jsonrpc: '2.0', id, result }))
})
`, { mode: 0o755 })
  process.env = { HOME: home, PATH: home }
  const cargo = join(home, '.cargo', 'bin')
  mkdirSync(cargo, { recursive: true })
  symlinkSync(binary, join(cargo, 'plasmate'))
  const { tools, close } = await createPlasmateTools()
  try {
    assert.ok(tools.fetch_page)
    assert.equal(process.env.PATH, home)
  } finally {
    await close()
  }
  // A Cargo-only install must also work when Node starts outside a login shell.
  renameSync(join(local, 'plasmate'), join(cargo, 'plasmate'))
  const client = await createPlasmateTools()
  try {
    assert.ok(client.tools.fetch_page)
  } finally {
    await client.close()
  }
  await assert.rejects(createPlasmateTools({ binary }), /Discovery failed/)
  symlinkSync(binary, join(home, 'plasmate'))
  await assert.rejects(createPlasmateTools(), /Discovery failed/)

  // An exported installer directory should select the new engine over stale PATH entries.
  const custom = join(home, 'custom install')
  mkdirSync(custom)
  renameSync(join(cargo, 'plasmate'), join(custom, 'plasmate'))
  process.env.PLASMATE_INSTALL_DIR = custom
  const installed = await createPlasmateTools()
  try {
    assert.ok(installed.tools.fetch_page)
  } finally {
    await installed.close()
  }
  await assert.rejects(createPlasmateTools({ binary }), /Discovery failed/)
  process.env.PLASMATE_INSTALL_DIR = relative(process.cwd(), custom)
  await assert.rejects(createPlasmateTools(), /Discovery failed/)
} finally {
  process.env = original
  rmSync(home, { recursive: true, force: true })
}

// A leaked stdio child keeps this process alive after the rejection.
setTimeout(() => {
  console.error('MCP transport still open after failed discovery')
  process.exit(1)
}, 3000).unref()
