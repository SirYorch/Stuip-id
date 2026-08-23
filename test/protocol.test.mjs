import assert from 'node:assert/strict'
import test from 'node:test'
import { createMessageDecoder, encodeMessage } from '../protocol.mjs'

test('decodes fragmented protocol messages', () => {
  const messages = []
  const errors = []
  const decode = createMessageDecoder({
    onMessage: message => messages.push(message),
    onError: error => errors.push(error)
  })
  const encoded = encodeMessage({ v: 1, type: 'HELLO', payload: {} })
  decode(encoded.subarray(0, 5))
  decode(encoded.subarray(5))
  assert.equal(errors.length, 0)
  assert.deepEqual(messages, [{ v: 1, type: 'HELLO', payload: {} }])
})

test('rejects unsupported protocol versions', () => {
  const errors = []
  const decode = createMessageDecoder({
    onMessage: () => assert.fail('message must not be accepted'),
    onError: error => errors.push(error)
  })
  decode(encodeMessage({ v: 99, type: 'HELLO' }))
  assert.match(errors[0].message, /Unsupported protocol version/)
})
