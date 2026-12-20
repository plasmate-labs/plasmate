import { createPlasmateTools } from '../dist/index.js'

const target = process.argv[2] ?? 'https://docs.plasmate.app/install'
if (!URL.canParse(target) || process.argv.length > 3) {
  throw new Error('Usage: node examples/extract-http.mjs [https://example.com/]')
}
const page = new URL(target)
if (page.protocol !== 'https:' || page.username || page.password) {
  throw new Error('Use a public HTTPS page URL without embedded credentials')
}

const port = process.env.PLASMATE_MCP_HTTP_PORT ?? '9272'
if (!/^[1-9][0-9]{0,4}$/.test(port) || Number(port) > 65535) {
  throw new Error('Set PLASMATE_MCP_HTTP_PORT to a port from 1 to 65535')
}

const token = process.env.PLASMATE_MCP_HTTP_TOKEN
if (!token) throw new Error('Set PLASMATE_MCP_HTTP_TOKEN first')

const { tools, close } = await createPlasmateTools({
  transport: {
    type: 'http',
    url: `http://127.0.0.1:${port}/mcp`,
    headers: { Authorization: `Bearer ${token}` },
    redirect: 'error',
  },
})

try {
  const result = await tools.extract_text.execute(
    { url: page.href, selector: 'main', javascript: false, max_chars: 600 },
    { toolCallId: 'preview', messages: [] }
  )
  const text = result.content?.find(part => part.type === 'text')?.text
  if (result.isError || !text?.trim()) {
    throw new Error('Plasmate could not extract text from this page')
  }
  console.log(text)
} finally {
  await close()
}
