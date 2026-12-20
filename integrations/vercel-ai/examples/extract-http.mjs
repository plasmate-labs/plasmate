import { createPlasmateTools } from '../dist/index.js'

const token = process.env.PLASMATE_MCP_HTTP_TOKEN
if (!token) throw new Error('Set PLASMATE_MCP_HTTP_TOKEN first')

const { tools, close } = await createPlasmateTools({
  transport: {
    type: 'http',
    url: 'http://127.0.0.1:9272/mcp',
    headers: { Authorization: `Bearer ${token}` },
    redirect: 'error',
  },
})

try {
  const result = await tools.extract_text.execute(
    { url: 'https://docs.plasmate.app/install', selector: 'main', javascript: false, max_chars: 600 },
    { toolCallId: 'install', messages: [] }
  )
  const text = result.content?.find(part => part.type === 'text')?.text
  if (result.isError || !text?.trim()) {
    throw new Error('Plasmate could not extract the installation guide')
  }
  console.log(text)
} finally {
  await close()
}
