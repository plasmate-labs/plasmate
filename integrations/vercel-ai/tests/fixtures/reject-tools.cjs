#!/usr/bin/env node
const lines = require('node:readline').createInterface({ input: process.stdin })
lines.on('line', line => {
  const { id, method, params } = JSON.parse(line)
  if (method === 'initialize') {
    const result = {
      protocolVersion: params.protocolVersion,
      capabilities: { tools: {} },
      serverInfo: { name: 'fixture', version: '1' },
    }
    console.log(JSON.stringify({ jsonrpc: '2.0', id, result }))
  } else if (method === 'tools/list') {
    const error = { code: -32603, message: 'Discovery failed' }
    console.log(JSON.stringify({ jsonrpc: '2.0', id, error }))
  }
})
