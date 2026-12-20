import assert from 'node:assert/strict'
import { createPlasmateTools } from '../dist/index.js'

// Exercise the SDK's HTTP transport without a server or installed executable.
const url = 'http://127.0.0.1:9272/mcp'
const methods = []
const transport = {
  type: 'http',
  url,
  async fetch(input, init) {
    assert.equal(String(input), url)
    if (init.method === 'DELETE') {
      methods.push('DELETE')
      return new Response(null, { status: 204 })
    }
    if (init.method !== 'POST') return new Response(null, { status: 405 })
    const { id, method, params } = JSON.parse(init.body)
    if (method !== 'initialize') {
      assert.equal(new Headers(init.headers).get('mcp-session-id'), 'fixture')
    }
    methods.push(method)
    let result
    switch (method) {
      case 'initialize':
        result = {
          protocolVersion: params.protocolVersion,
          capabilities: { tools: {} },
          serverInfo: { name: 'plasmate', version: 'fixture' },
        }
        break
      case 'notifications/initialized':
        return new Response(null, { status: 202 })
      case 'tools/list':
        result = { tools: [{ name: 'extract_text', inputSchema: { type: 'object' } }] }
        break
      case 'tools/call':
        assert.equal(params.name, 'extract_text')
        result = { content: [{ type: 'text', text: 'Books' }] }
        break
      default:
        assert.fail(method)
    }
    return Response.json({ jsonrpc: '2.0', id, result }, {
      headers: { 'mcp-session-id': 'fixture' },
    })
  },
}
await assert.rejects(
  createPlasmateTools({ transport, binary: 'unused' }),
  /either transport or binary/
)
const { tools, close } = await createPlasmateTools({ transport })
try {
  const result = await tools.extract_text.execute({}, { toolCallId: '1', messages: [] })
  assert.equal(result.content[0].text, 'Books')
} finally {
  await close()
}
assert.deepEqual(methods, ['initialize', 'notifications/initialized', 'tools/list', 'tools/call', 'DELETE'])
