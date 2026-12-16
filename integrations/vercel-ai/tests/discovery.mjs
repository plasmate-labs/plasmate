import assert from 'node:assert/strict'
import { fileURLToPath } from 'node:url'
import { createPlasmateTools } from '../dist/index.js'

// Windows cannot spawn a shebang script directly with shell disabled.
if (process.platform === 'win32') process.exit(0)

const binary = fileURLToPath(
  new URL('./fixtures/reject-tools.cjs', import.meta.url)
)
await assert.rejects(createPlasmateTools({ binary }), /Discovery failed/)

// A leaked stdio child keeps this process alive after the rejection.
setTimeout(() => {
  console.error('MCP transport still open after failed discovery')
  process.exit(1)
}, 3000).unref()
