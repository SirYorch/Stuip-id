import Hyperswarm from 'hyperswarm'
import crypto from 'node:crypto'
import readline from 'node:readline'
import { createServer, connect as tcpConnect } from 'node:net'
import b4a from 'b4a'
import path from 'node:path'
import fs from 'node:fs'
import { fileURLToPath } from 'node:url'
import {
  PROTOCOL_VERSION,
  createMessageDecoder,
  encodeMessage
} from './protocol.mjs'
import { executeMinecraftAction } from './minecraft-executor.mjs'
import { StuipId } from './stuip-id.mjs'
import { SERVER_ID_PATTERN, validateActionRequest } from './stuip-actions.mjs'

// This process is driven by the Rust TUI over stdio:
//   stdin  : one JSON request per line  {"cmd": "...", "id": "...", ...}
//   stdout : one JSON event per line    {"event": "...", ...}
// Nothing else is written to stdout, so the TUI can parse every line.

const NAME_PATTERN = /^[A-Za-z0-9_-]{1,32}$/
const ANSI_PATTERN = /\x1b\[[0-9;?]*[A-Za-z]/g

function emit (event) {
  process.stdout.write(`${JSON.stringify(event)}\n`)
}

function log (text, level = 'info') {
  emit({ event: 'log', level, text })
}

function roomTopic (name) {
  return crypto.createHash('sha256').update(name).digest()
}

const room = process.argv[2]
if (!room) {
  log('Usage: node peer.mjs <room-name> [peer-name]', 'error')
  process.exit(1)
}

const swarm = new Hyperswarm({ maxPeers: Infinity })
const selfId = swarm.keyPair.publicKey.toString('hex')
const shortSelfId = selfId.slice(0, 8)
let selfName = process.argv[3] ?? `Peer-${shortSelfId}`
if (!NAME_PATTERN.test(selfName)) {
  log('Peer name may only contain letters, numbers, _ and - (max 32)', 'error')
  process.exit(1)
}

let currentRoom = room
let topic = roomTopic(room)
let roomId = topic.toString('hex').slice(0, 8)
let discovery = null

// Deliberately unlimited: a room may contain any number of peer connections.
const connections = new Set()
const connectionsByPeerId = new Map()
const peerAliases = new Map() // alias ("peer1") -> peerId
const peerNames = new Map() // peerId -> unique name announced in JOIN
const activeTunnels = new Map() // localPort -> { server, peerId, serverId }
const localStreams = new Map() // streamId -> { socket, peerId }
const remoteStreams = new Map() // streamId -> { socket, peerId }
// Data that arrives for a remote stream before its TCP connection is ready.
const pendingTunnelData = new Map() // streamId -> [Buffer]
let shuttingDown = false

const stuip = new StuipId({
  connections: connectionsByPeerId,
  send,
  executeAction: executeMinecraftAction
})

function send (conn, message) {
  conn.write(encodeMessage({
    v: PROTOCOL_VERSION,
    ...message
  }))
}

function broadcast (message) {
  for (const conn of connections) send(conn, message)
}

function addPeerAlias (peerId) {
  if ([...peerAliases.values()].includes(peerId)) return
  let number = 1
  while (peerAliases.has(`peer${number}`)) number++
  peerAliases.set(`peer${number}`, peerId)
}

function aliasOf (peerId) {
  for (const [alias, id] of peerAliases) if (id === peerId) return alias
  return null
}

function labelOf (peerId) {
  return peerNames.get(peerId) ?? aliasOf(peerId) ?? peerId.slice(0, 8)
}

function nameInUse (name, exceptPeerId) {
  if (name.toLowerCase() === selfName.toLowerCase()) return true
  for (const [peerId, existing] of peerNames) {
    if (peerId !== exceptPeerId && existing.toLowerCase() === name.toLowerCase()) return true
  }
  return false
}

// ---------- state events for the TUI ----------

function emitRoom () {
  emit({
    event: 'room',
    room: currentRoom,
    roomId,
    selfId,
    name: selfName,
    peerCount: connectionsByPeerId.size
  })
}

function emitPeers () {
  emit({
    event: 'peers',
    peers: [...connectionsByPeerId.keys()].map(id => ({
      id,
      short: id.slice(0, 8),
      alias: aliasOf(id),
      name: peerNames.get(id) ?? null
    }))
  })
}

function emitTunnels () {
  emit({
    event: 'tunnels',
    tunnels: [...activeTunnels].map(([port, tunnel]) => ({
      port,
      peerId: tunnel.peerId,
      peer: labelOf(tunnel.peerId),
      serverId: tunnel.serverId
    }))
  })
}

function respond (id, ok, message, extra = {}) {
  if (!id) return
  emit({ event: 'response', id, ok, message, ...extra })
}

// ---------- tunnels ----------

function closeStreamsFor (peerId) {
  for (const [streamId, info] of localStreams) {
    if (info.peerId === peerId) {
      info.socket.destroy()
      localStreams.delete(streamId)
    }
  }
  for (const [streamId, info] of remoteStreams) {
    if (info.peerId === peerId) {
      info.socket.destroy()
      remoteStreams.delete(streamId)
    }
  }
}

function closeTunnel (port) {
  const tunnel = activeTunnels.get(port)
  if (!tunnel) return false
  tunnel.server.close()
  activeTunnels.delete(port)
  for (const [streamId, info] of localStreams) {
    if (info.peerId === tunnel.peerId) {
      info.socket.destroy()
      localStreams.delete(streamId)
    }
  }
  emitTunnels()
  return true
}

function closeTunnelsFor (peerId) {
  for (const [port, tunnel] of activeTunnels) {
    if (tunnel.peerId === peerId) closeTunnel(port)
  }
}

function getServerPort (serverId) {
  try {
    const serversDir = fileURLToPath(new URL('./servers', import.meta.url))
    const content = fs.readFileSync(path.join(serversDir, serverId, 'server.properties'), 'utf8')
    const match = content.match(/^server-port=(\d+)/m)
    if (match) return parseInt(match[1], 10)
  } catch {
    // Missing server.properties: fall back to the Minecraft default.
  }
  return 25565
}

// target is { serverId } (port taken from the server's server.properties) or
// { targetPort } (any local port on the remote machine, no server needed).
function startTunnel (peerId, target, localPort) {
  return new Promise((resolve, reject) => {
    if (activeTunnels.has(localPort)) {
      reject(new Error(`Port ${localPort} is already used by a tunnel`))
      return
    }

    const server = createServer(socket => {
      const streamId = crypto.randomBytes(16).toString('hex')
      localStreams.set(streamId, { socket, peerId })

      const peerConn = connectionsByPeerId.get(peerId)
      if (!peerConn) {
        socket.destroy()
        localStreams.delete(streamId)
        return
      }

      send(peerConn, { type: 'TUNNEL_OPEN', streamId, serverId: target.serverId, targetPort: target.targetPort })

      socket.on('data', chunk => {
        const conn = connectionsByPeerId.get(peerId)
        if (conn) send(conn, { type: 'TUNNEL_DATA', streamId, data: b4a.toString(chunk, 'base64') })
      })
      socket.on('close', () => {
        localStreams.delete(streamId)
        const conn = connectionsByPeerId.get(peerId)
        if (conn) send(conn, { type: 'TUNNEL_CLOSE', streamId })
      })
      socket.on('error', error => {
        log(`[TUNNEL] socket error: ${error.message}`, 'error')
        socket.destroy()
      })
    })

    server.on('error', error => {
      log(`[TUNNEL] server error on port ${localPort}: ${error.message}`, 'error')
      reject(error)
    })

    server.listen(localPort, '127.0.0.1', () => {
      const label = target.serverId ?? `port ${target.targetPort}`
      activeTunnels.set(localPort, { server, peerId, serverId: label })
      emitTunnels()
      resolve(`Tunnel open: localhost:${localPort}`)
    })
  })
}

// ---------- wire protocol between peers ----------

function handleWire (message, peerId, conn) {
  const shortPeerId = peerId.slice(0, 8)

  if (message.type === 'EXEC_ACTION' || message.type === 'ACTION_RESULT') {
    stuip.handleMessage(message, peerId, conn).catch(error => {
      log(`[ACTION ERROR] ${error.message}`, 'error')
    })
  } else if (message.type === 'HELLO') {
    log(`[PROTOCOL] ${shortPeerId} uses version ${message.v}`)
  } else if (message.type === 'JOIN') {
    if (message.playerId !== peerId) {
      log(`[PROTOCOL ERROR] ${shortPeerId}: invalid identity`, 'error')
      conn.destroy()
      return
    }
    const name = message.payload?.name
    if (typeof name === 'string' && NAME_PATTERN.test(name) && !nameInUse(name, peerId)) {
      peerNames.set(peerId, name)
      log(`[SESSION] ${shortPeerId} joined as ${name}`)
    } else {
      log(`[SESSION] ${shortPeerId} joined without a usable name`)
    }
    emitPeers()
  } else if (message.type === 'TUNNEL_OPEN') {
    const { streamId, serverId, targetPort } = message
    if (typeof streamId !== 'string') return

    let port
    if (Number.isInteger(targetPort) && targetPort > 0 && targetPort <= 65535) {
      port = targetPort
    } else if (typeof serverId === 'string' && SERVER_ID_PATTERN.test(serverId)) {
      port = getServerPort(serverId)
    } else {
      return
    }
    pendingTunnelData.set(streamId, [])
    const socket = tcpConnect(port, '127.0.0.1', () => {
      remoteStreams.set(streamId, { socket, peerId })
      const queued = pendingTunnelData.get(streamId) ?? []
      pendingTunnelData.delete(streamId)
      for (const buffer of queued) socket.write(buffer)
      socket.on('data', chunk => {
        const peerConn = connectionsByPeerId.get(peerId)
        if (peerConn) send(peerConn, { type: 'TUNNEL_DATA', streamId, data: b4a.toString(chunk, 'base64') })
      })
      socket.on('close', () => {
        remoteStreams.delete(streamId)
        const peerConn = connectionsByPeerId.get(peerId)
        if (peerConn) send(peerConn, { type: 'TUNNEL_CLOSE', streamId })
      })
      socket.on('error', error => {
        log(`[TUNNEL] remote socket error: ${error.message}`, 'error')
        socket.destroy()
      })
    })
    socket.on('error', error => {
      pendingTunnelData.delete(streamId)
      log(`[TUNNEL] cannot reach local port ${port} (${serverId ?? 'target port'}): ${error.message}`, 'error')
      const peerConn = connectionsByPeerId.get(peerId)
      if (peerConn) send(peerConn, { type: 'TUNNEL_CLOSE', streamId })
    })
  } else if (message.type === 'TUNNEL_DATA') {
    const { streamId, data } = message
    if (typeof streamId !== 'string' || typeof data !== 'string') return
    const stream = localStreams.get(streamId) ?? remoteStreams.get(streamId)
    if (stream) {
      stream.socket.write(b4a.from(data, 'base64'))
    } else if (pendingTunnelData.has(streamId)) {
      pendingTunnelData.get(streamId).push(b4a.from(data, 'base64'))
    }
  } else if (message.type === 'TUNNEL_CLOSE') {
    const { streamId } = message
    if (typeof streamId !== 'string') return
    const local = localStreams.get(streamId)
    if (local) {
      local.socket.destroy()
      localStreams.delete(streamId)
      return
    }
    const remote = remoteStreams.get(streamId)
    if (remote) {
      remote.socket.destroy()
      remoteStreams.delete(streamId)
    }
  } else if (message.type === 'CHAT') {
    const text = message.payload?.text
    if (typeof text !== 'string') {
      log(`[PROTOCOL ERROR] ${shortPeerId}: CHAT payload.text must be a string`, 'error')
      conn.destroy()
      return
    }
    emit({ event: 'chat', from: labelOf(peerId), text })
  } else {
    log(`[PROTOCOL] Ignoring unknown message type: ${message.type}`)
  }
}

function onPeerConnected (conn, info) {
  const peerId = conn.remotePublicKey.toString('hex')
  connections.add(conn)
  connectionsByPeerId.set(peerId, conn)
  addPeerAlias(peerId)
  log(`[PEER] ${peerId.slice(0, 8)} connected (${info.client ? 'outgoing' : 'incoming'})`)
  emitRoom()
  emitPeers()

  const decode = createMessageDecoder({
    onMessage: message => handleWire(message, peerId, conn),
    onError: error => {
      log(`[PROTOCOL ERROR] ${peerId.slice(0, 8)}: ${error.message}`, 'error')
      conn.destroy()
    }
  })
  conn.on('data', decode)

  send(conn, { type: 'HELLO', payload: { role: 'player', peerId: selfId, roomId } })
  send(conn, { type: 'JOIN', playerId: selfId, payload: { name: selfName } })

  conn.on('close', () => onPeerClosed(conn, peerId))
  conn.on('error', error => log(`[ERROR] ${peerId.slice(0, 8)}: ${error.message}`, 'error'))
}

function onPeerClosed (conn, peerId) {
  connections.delete(conn)
  // A newer connection from the same peer may already have replaced this one.
  if (connectionsByPeerId.get(peerId) !== conn) return

  const label = labelOf(peerId)
  connectionsByPeerId.delete(peerId)
  peerNames.delete(peerId)
  for (const [alias, id] of peerAliases) {
    if (id === peerId) peerAliases.delete(alias)
  }
  stuip.peerDisconnected(peerId)
  closeStreamsFor(peerId)
  closeTunnelsFor(peerId)

  log(`[DISCONNECT] ${label}`)
  emitRoom()
  emitPeers()
  emitTunnels()
}

// ---------- actions ----------

function parseServerList (stdout) {
  const lines = stdout.replace(ANSI_PATTERN, '').split('\n')
  const separator = lines.findIndex(line => line.startsWith('---'))
  if (separator === -1) return []
  return lines
    .slice(separator + 1)
    .map(line => line.trim().split(/\s+/)[0])
    .filter(Boolean)
}

async function runAction (request) {
  const { peer, action, serverId, payload } = request
  const validated = validateActionRequest({ action, serverId, payload })

  let result
  if (peer === selfId) {
    result = await executeMinecraftAction(validated)
  } else {
    if (!connectionsByPeerId.has(peer)) throw new Error('Peer is not connected')
    result = await stuip.sendAction(peer, validated)
  }

  return {
    ok: result.success,
    message: result.success ? 'Acción completada' : 'Acción fallida',
    exitCode: result.exitCode,
    stdout: result.stdout,
    stderr: result.stderr,
    servers: validated.action === 'SERVER_LIST' ? parseServerList(result.stdout) : undefined
  }
}

// ---------- room and identity ----------

function renameSelf (name) {
  if (!NAME_PATTERN.test(name)) {
    throw new Error('Name may only contain letters, numbers, _ and - (max 32)')
  }
  if (name === selfName) return
  if (nameInUse(name, null)) throw new Error(`Name already in use: ${name}`)

  selfName = name
  broadcast({ type: 'JOIN', playerId: selfId, payload: { name } })
  emitRoom()
  emitPeers()
}

async function joinRoom (newRoom) {
  const name = typeof newRoom === 'string' ? newRoom.trim() : ''
  if (!name) throw new Error('Room name is required')
  if (name === currentRoom) return

  const oldTopic = topic
  for (const conn of connections) conn.destroy()
  for (const port of [...activeTunnels.keys()]) closeTunnel(port)

  await swarm.leave(oldTopic)

  currentRoom = name
  topic = roomTopic(name)
  roomId = topic.toString('hex').slice(0, 8)
  discovery = swarm.join(topic, { client: true, server: true })
  discovery.flushed()
    .then(() => log('[DISCOVERY] Room announced'))
    .catch(error => log(`[DISCOVERY ERROR] ${error.message}`, 'error'))

  emitRoom()
  emitPeers()
  emitTunnels()
}

// ---------- request dispatch ----------

async function handleRequest (request) {
  const id = typeof request.id === 'string' ? request.id : null

  try {
    switch (request.cmd) {
      case 'hello':
        emitRoom()
        emitPeers()
        emitTunnels()
        respond(id, true, 'ready')
        break

      case 'action': {
        const result = await runAction(request)
        const { ok, message, ...rest } = result
        respond(id, ok, message, rest)
        break
      }

      case 'tunnel': {
        const peer = request.peer
        const port = Number(request.port ?? 25565)
        if (!connectionsByPeerId.has(peer)) throw new Error('Peer is not connected')
        if (!Number.isInteger(port) || port <= 0 || port > 65535) {
          throw new Error('Invalid local port')
        }
        let target
        if (request.serverId !== undefined) {
          if (typeof request.serverId !== 'string' || !SERVER_ID_PATTERN.test(request.serverId)) {
            throw new Error('Invalid server id')
          }
          target = { serverId: request.serverId }
        } else {
          const targetPort = Number(request.targetPort)
          if (!Number.isInteger(targetPort) || targetPort <= 0 || targetPort > 65535) {
            throw new Error('Invalid remote port')
          }
          target = { targetPort }
        }
        respond(id, true, await startTunnel(peer, target, port))
        break
      }

      case 'untunnel': {
        const port = Number(request.port)
        if (!closeTunnel(port)) throw new Error(`No tunnel on port ${port}`)
        respond(id, true, `Tunnel on port ${port} closed`)
        break
      }

      case 'rename':
        renameSelf(String(request.name ?? ''))
        respond(id, true, `Name set to ${selfName}`)
        break

      case 'join':
        await joinRoom(request.room)
        respond(id, true, `Joined room ${currentRoom}`)
        break

      case 'chat': {
        const text = String(request.text ?? '').trim()
        if (!text) throw new Error('Message is empty')
        broadcast({ type: 'CHAT', playerId: selfId, payload: { text } })
        emit({ event: 'chat', from: selfName, text })
        respond(id, true, 'Sent')
        break
      }

      case 'quit':
        respond(id, true, 'Bye')
        await shutdown()
        break

      default:
        throw new Error(`Unknown command: ${request.cmd}`)
    }
  } catch (error) {
    respond(id, false, error.message)
  }
}

// ---------- startup ----------

// No output stream: prompts and echo are never written, the TUI owns the terminal.
const rl = readline.createInterface({ input: process.stdin, terminal: false })

rl.on('line', line => {
  let request
  try {
    request = JSON.parse(line)
  } catch {
    log('Ignoring a request that is not valid JSON', 'error')
    return
  }
  if (!request || typeof request !== 'object' || Array.isArray(request)) return
  handleRequest(request)
})

rl.on('close', () => {
  shutdown()
})

swarm.on('connection', onPeerConnected)
swarm.on('error', error => log(`[SWARM ERROR] ${error.message}`, 'error'))

discovery = swarm.join(topic, { client: true, server: true })
discovery.flushed()
  .then(() => log('[DISCOVERY] Room announced'))
  .catch(error => log(`[DISCOVERY ERROR] ${error.message}`, 'error'))

emit({
  event: 'ready',
  room: currentRoom,
  roomId,
  selfId,
  name: selfName,
  protocol: PROTOCOL_VERSION
})
emitRoom()

async function shutdown () {
  if (shuttingDown) return
  shuttingDown = true

  for (const port of [...activeTunnels.keys()]) closeTunnel(port)
  for (const [, info] of localStreams) info.socket.destroy()
  localStreams.clear()
  for (const [, info] of remoteStreams) info.socket.destroy()
  remoteStreams.clear()

  rl.close()
  await swarm.destroy()
  process.exit(0)
}

process.on('SIGINT', shutdown)
