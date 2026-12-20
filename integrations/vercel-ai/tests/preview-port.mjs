import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'

const example = fileURLToPath(new URL('../examples/extract-http.mjs', import.meta.url))
function preview(port) {
  // Capture the first connection attempt without opening a socket.
  const hook = 'globalThis.fetch = url => { console.log(String(url)); process.exit(0) }'
  const env = { PLASMATE_MCP_HTTP_TOKEN: 'fixture' }
  if (port !== undefined) env.PLASMATE_MCP_HTTP_PORT = port
  return spawnSync(process.execPath, [
    '--import', 'data:text/javascript,' + encodeURIComponent(hook), example,
  ], { env, encoding: 'utf8' })
}

assert.equal(preview().stdout.trim(), 'http://127.0.0.1:9272/mcp')
assert.equal(preview('19272').stdout.trim(), 'http://127.0.0.1:19272/mcp')
for (const port of ['', '0', '65536', '80@other.example', '1e3']) {
  const result = preview(port)
  assert.equal(result.stdout, '')
  assert.match(result.stderr, /PLASMATE_MCP_HTTP_PORT/)
}
