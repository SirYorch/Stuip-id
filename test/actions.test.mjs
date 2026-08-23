import assert from 'node:assert/strict'
import test from 'node:test'
import { actionArguments, validateActionRequest } from '../stuip-actions.mjs'

test('normalizes safe template aliases', () => {
  assert.deepEqual(actionArguments({
    action: 'SERVER_CREATE',
    serverId: 'demo-1',
    payload: { template: 'minecraft' }
  }), ['crear_servidor', 'demo-1', 'minecraft-1.21.1.jar'])
})

test('rejects shell-like server IDs and template paths', () => {
  assert.throws(() => validateActionRequest({
    action: 'SERVER_STATUS', serverId: '../demo'
  }), /serverId/)
  assert.throws(() => validateActionRequest({
    action: 'SERVER_CREATE', serverId: 'demo', payload: { template: '../x.jar' }
  }), /safe/)
})

test('allows only explicitly approved Minecraft commands', () => {
  assert.deepEqual(actionArguments({
    action: 'SERVER_COMMAND',
    serverId: 'demo',
    payload: { command: 'say hello' }
  }), ['command', 'demo', 'say hello'])
  assert.throws(() => validateActionRequest({
    action: 'SERVER_COMMAND',
    serverId: 'demo',
    payload: { command: 'stop' }
  }), /not allowed/)
})
