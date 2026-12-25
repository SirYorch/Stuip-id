import Hyperswarm from 'hyperswarm'
import crypto from 'bare-crypto'
import process from 'bare-process'
import Readline from 'bare-readline'
import { createServer, connect as tcpConnect } from 'bare-tcp'
import b4a from 'b4a'
import path from 'bare-path'
import fs from 'bare-fs'
import { fileURLToPath } from 'bare-url'
import {
  PROTOCOL_VERSION,
  createMessageDecoder,
  encodeMessage
} from './protocol.mjs'
import { executeMinecraftAction } from './minecraft-executor.mjs'
import { StuipId } from './stuip-id.mjs'

// Tunneling state
const activeTunnels = new Map() // localPort -> { server, peerId, serverId }
const localStreams = new Map() // streamId -> { socket, peerId }
const remoteStreams = new Map() // streamId -> { socket, peerId }

function getServerPort(serverId) {
  try {
    const serversDir = fileURLToPath(new URL('./servers', import.meta.url))
    const propertiesPath = path.join(serversDir, serverId, 'server.properties')
    const content = fs.readFileSync(propertiesPath, 'utf8')
    const match = content.match(/^server-port=(\d+)/m)
    if (match) {
      return parseInt(match[1], 10)
    }
  } catch {
    // Ignore and fallback
  }
  return 25565
}

const room = process.argv[2]

if (!room) {
  console.error('Usage: bare peer.mjs <room-name>')
  process.exit(1)
}

// Same room name => same 32-byte topic
const topic = crypto
  .createHash('sha256')
  .update(room)
  .digest()

const swarm = new Hyperswarm({ maxPeers: Infinity })
const selfId = swarm.keyPair.publicKey.toString('hex')
const shortSelfId = selfId.slice(0, 8)
const roomId = topic
  .toString('hex')
  .slice(0, 8)

// Human-chosen identifier for this peer (e.g. "serverPrincipal"). It is sent
// to every peer in JOIN and can be used in commands instead of peerN or an ID.
const NAME_PATTERN = /^[A-Za-z0-9_-]{1,32}$/
const selfName = process.argv[3] ?? `Peer-${shortSelfId}`
if (!NAME_PATTERN.test(selfName)) {
  console.error('Peer name may only contain letters, numbers, _ and - (max 32)')
  process.exit(1)
}

// Deliberately unlimited: a room may contain any number of peer connections.
const connections = new Set()
const connectionsByPeerId = new Map()
const peerAliases = new Map()
const peerNames = new Map() // peerId -> unique name announced in JOIN
let shuttingDown = false
const stuip = new StuipId({
  connections: connectionsByPeerId,
  send,
  executeAction: executeMinecraftAction
})

function send(conn, message) {
  conn.write(encodeMessage({
    v: PROTOCOL_VERSION,
    ...message
  }))
}

function broadcast(message) {
  for (const conn of connections) send(conn, message)
}

async function broadcastAndFlush(message) {
  const encoded = encodeMessage({
    v: PROTOCOL_VERSION,
    ...message
  })

  await Promise.allSettled([...connections].map(conn => new Promise(resolve => {
    let finished = false
    const finish = () => {
      if (finished) return
      finished = true
      clearTimeout(timeout)
      resolve()
    }
    const timeout = setTimeout(finish, 500)

    try {
      conn.write(encoded, finish)
    } catch {
      finish()
    }
  })))
}

function showPeers() {
  console.log('\nConnected Peers:')
  for (const [alias, id] of peerAliases) {
    const you = id === selfId ? ' [YOU]' : ''
    const name = id === selfId ? selfName : peerNames.get(id)
    const label = name ? ` (${name})` : ''
    console.log(`- ${alias}${label}: ${id.slice(0, 8)}${you}`)
  }
  console.log()
}

function nameInUse(name, exceptPeerId) {
  if (name === selfName) return true
  for (const [peerId, existing] of peerNames) {
    if (peerId !== exceptPeerId && existing.toLowerCase() === name.toLowerCase()) return true
  }
  return false
}

function addPeerAlias(peerId) {
  if ([...peerAliases.values()].includes(peerId)) return
  let number = 1
  while (peerAliases.has(`peer${number}`)) number++
  peerAliases.set(`peer${number}`, peerId)
}

function resolvePeer(nameOrPrefix) {
  if (!nameOrPrefix) return { error: 'Peer is required' }
  for (const [peerId, name] of peerNames) {
    if (name.toLowerCase() === nameOrPrefix.toLowerCase() && connectionsByPeerId.has(peerId)) {
      return { peerId }
    }
  }
  const aliased = peerAliases.get(nameOrPrefix.toLowerCase())
  if (aliased && connectionsByPeerId.has(aliased)) return { peerId: aliased }

  const matches = [...connectionsByPeerId.keys()]
    .filter(peerId => peerId.startsWith(nameOrPrefix))
  if (matches.length !== 1) {
    return { error: `Peer must match one connection (matches: ${matches.length})` }
  }
  return { peerId: matches[0] }
}

console.log()
console.log('=== STUIP-ID P2P SERVER MANAGER ===')
console.log()
console.log(`[ROOM] ${room}`)
console.log(`[ROOM ID] ${roomId}`)
console.log(`[SELF] ${shortSelfId}`)
console.log(`[NAME] ${selfName}`)
console.log('[SWARM] Joining room...')
console.log('[DISCOVERY] Searching for peers...')
console.log()

swarm.on('connection', (conn, info) => {
  const peerId = conn.remotePublicKey.toString('hex')
  const shortPeerId = peerId.slice(0, 8)

  connections.add(conn)
  connectionsByPeerId.set(peerId, conn)
  addPeerAlias(peerId)
  const peerAlias = [...peerAliases].find(([, id]) => id === peerId)?.[0]

  console.log(`[PEER] ${shortPeerId} discovered`)
  console.log(`[ALIAS] ${peerAlias}`)
  console.log(`[DIRECTION] ${info.client ? 'outgoing' : 'incoming'}`)
  console.log(`[CONNECTION] Successful ✓`)
  console.log(`[NETWORK] ${connections.size} peer(s) connected`)
  console.log()

  const decode = createMessageDecoder({
    onMessage: message => {
      if (message.type === 'EXEC_ACTION' || message.type === 'ACTION_RESULT') {
        stuip.handleMessage(message, peerId, conn).catch(error => {
          console.error(`[ACTION ERROR] ${error.message}`)
        })
      } else if (message.type === 'HELLO') {
        console.log(`[PROTOCOL] ${shortPeerId} uses version ${message.v}`)
      } else if (message.type === 'JOIN') {
        if (message.playerId !== peerId) {
          console.log(`[PROTOCOL ERROR] ${shortPeerId}: invalid identity`)
          conn.destroy()
          return
        }
        const name = message.payload?.name
        if (typeof name === 'string' && NAME_PATTERN.test(name) && !nameInUse(name, peerId)) {
          peerNames.set(peerId, name)
          console.log(`[SESSION] ${shortPeerId} joined as ${name}`)
        } else {
          console.log(`[SESSION] ${shortPeerId} joined (name missing, invalid or already in use)`)
        }
      } else if (message.type === 'TUNNEL_OPEN') {
        const { streamId, serverId } = message
        if (typeof streamId !== 'string' || typeof serverId !== 'string') {
          console.log(`[TUNNEL ERROR] Invalid TUNNEL_OPEN message from ${shortPeerId}`)
          return
        }

        const port = getServerPort(serverId)
        console.log(`\n[TUNNEL] Peer ${shortPeerId} requested tunnel connection to Minecraft server ${serverId} (port ${port})`)
        process.stdout.write('> ')

        const socket = tcpConnect(port, '127.0.0.1', () => {
          remoteStreams.set(streamId, { socket, peerId })

          socket.on('data', chunk => {
            const peerConn = connectionsByPeerId.get(peerId)
            if (peerConn) {
              send(peerConn, {
                type: 'TUNNEL_DATA',
                streamId,
                data: b4a.toString(chunk, 'base64')
              })
            }
          })

          socket.on('close', () => {
            remoteStreams.delete(streamId)
            const peerConn = connectionsByPeerId.get(peerId)
            if (peerConn) {
              send(peerConn, {
                type: 'TUNNEL_CLOSE',
                streamId
              })
            }
          })

          socket.on('error', err => {
            console.error(`[TUNNEL Remote Socket Error] ${err.message}`)
            socket.destroy()
          })
        })

        socket.on('error', err => {
          console.error(`\n[TUNNEL ERROR] Failed to connect to local Minecraft server ${serverId} (port ${port}): ${err.message}`)
          process.stdout.write('> ')
          const peerConn = connectionsByPeerId.get(peerId)
          if (peerConn) {
            send(peerConn, {
              type: 'TUNNEL_CLOSE',
              streamId
            })
          }
        })
      } else if (message.type === 'TUNNEL_DATA') {
        const { streamId, data } = message
        if (typeof streamId !== 'string' || typeof data !== 'string') {
          return
        }

        const localStream = localStreams.get(streamId)
        if (localStream) {
          localStream.socket.write(b4a.from(data, 'base64'))
        } else {
          const remoteStream = remoteStreams.get(streamId)
          if (remoteStream) {
            remoteStream.socket.write(b4a.from(data, 'base64'))
          }
        }
      } else if (message.type === 'TUNNEL_CLOSE') {
        const { streamId } = message
        if (typeof streamId !== 'string') {
          return
        }

        const localStream = localStreams.get(streamId)
        if (localStream) {
          localStream.socket.destroy()
          localStreams.delete(streamId)
        } else {
          const remoteStream = remoteStreams.get(streamId)
          if (remoteStream) {
            remoteStream.socket.destroy()
            remoteStreams.delete(streamId)
          }
        }
      } else if (message.type === 'CHAT') {
        const text = message.payload?.text

        if (typeof text !== 'string') {
          console.log(`[PROTOCOL ERROR] ${shortPeerId}: CHAT payload.text must be a string`)
          conn.destroy()
          return
        }

        console.log(`\n[${shortPeerId}] ${text}`)
        process.stdout.write('> ')
      } else {
        console.log(`[PROTOCOL] Ignoring unknown message type: ${message.type}`)
      }
    },
    onError: error => {
      console.log(`[PROTOCOL ERROR] ${shortPeerId}: ${error.message}`)
      conn.destroy()
    }
  })

  conn.on('data', decode)

  send(conn, {
    type: 'HELLO',
    payload: {
      role: 'player',
      peerId: selfId,
      roomId
    }
  })

  send(conn, {
    type: 'JOIN',
    playerId: selfId,
    payload: { name: selfName }
  })

  conn.on('close', () => {
    connections.delete(conn)
    if (connectionsByPeerId.get(peerId) === conn) connectionsByPeerId.delete(peerId)
    const peerAlias = [...peerAliases].find(([, id]) => id === peerId)?.[0]
    const peerName = peerNames.get(peerId)
    peerNames.delete(peerId)
    for (const [alias, id] of peerAliases) {
      if (id === peerId) peerAliases.delete(alias)
    }
    stuip.peerDisconnected(peerId)

    // Close local streams and servers for this peerId
    for (const [streamId, info] of localStreams) {
      if (info.peerId === peerId) {
        info.socket.destroy()
        localStreams.delete(streamId)
      }
    }
    for (const [port, info] of activeTunnels) {
      if (info.peerId === peerId) {
        info.server.close()
        activeTunnels.delete(port)
        console.log(`[TUNNEL] Closed tunnel on port ${port} because peer disconnected`)
      }
    }
    // Close remote streams for this peerId
    for (const [streamId, info] of remoteStreams) {
      if (info.peerId === peerId) {
        info.socket.destroy()
        remoteStreams.delete(streamId)
      }
    }

    console.log()
    console.log(`[DISCONNECT] ${peerName || peerAlias || shortPeerId}`)
    console.log(`[NETWORK] ${connections.size} peer(s) connected`)
    console.log()
  })

  conn.on('error', err => {
    console.log(`[ERROR] ${shortPeerId}: ${err.message}`)
  })
})

swarm.on('error', error => {
  console.error(`[SWARM ERROR] ${error.message}`)
})

const discovery = swarm.join(topic, {
  client: true,
  server: true
})

discovery.flushed()
  .then(() => {
    console.log('[DISCOVERY] Room announced ✓')
  })
  .catch(error => {
    console.error(`[DISCOVERY ERROR] ${error.message}`)
  })

console.log('[SWARM] Started ✓')
console.log('[INPUT] <peer> = peer name (e.g. serverPrincipal), peerN alias, or ID prefix')
console.log('[INPUT] /status|/start|/stop|/restart <peer> <server>')
console.log('[INPUT] /create <peer> <server> <template.jar>')
console.log('[INPUT] /list <peer> | /delete <peer> <server>')
console.log('[INPUT] /config <peer> <server> <key> <value>')
console.log('[INPUT] /command <peer> <server> <minecraft-command>')
console.log('[INPUT] /tunnel <peer> <server> [localPort] (Default: 25565)')
console.log('[INPUT] /tunnels (List tunnels) | /untunnel <port>')
console.log('[INPUT] /peers (List connected peers)')
console.log()

function startTunnel(peerId, serverId, localPort) {
  if (activeTunnels.has(localPort)) {
    console.log(`[TUNNEL] Port ${localPort} is already being used for a tunnel.`)
    return
  }

  const server = createServer(socket => {
    const streamId = crypto.randomBytes(16).toString('hex')
    localStreams.set(streamId, { socket, peerId })

    const peerConn = connectionsByPeerId.get(peerId)
    if (!peerConn) {
      console.log(`[TUNNEL] Peer ${peerId.slice(0, 8)} disconnected. Closing tunnel stream.`)
      socket.destroy()
      localStreams.delete(streamId)
      return
    }

    // Request the remote peer to open a tunnel connection
    send(peerConn, {
      type: 'TUNNEL_OPEN',
      streamId,
      serverId
    })

    socket.on('data', chunk => {
      const peerConn = connectionsByPeerId.get(peerId)
      if (peerConn) {
        send(peerConn, {
          type: 'TUNNEL_DATA',
          streamId,
          data: b4a.toString(chunk, 'base64')
        })
      }
    })

    socket.on('close', () => {
      localStreams.delete(streamId)
      const peerConn = connectionsByPeerId.get(peerId)
      if (peerConn) {
        send(peerConn, {
          type: 'TUNNEL_CLOSE',
          streamId
        })
      }
    })

    socket.on('error', err => {
      console.error(`[TUNNEL Socket Error] ${err.message}`)
      socket.destroy()
    })
  })

  server.listen(localPort, '127.0.0.1', () => {
    console.log(`\n[TUNNEL] Direct connection tunnel established!`)
    console.log(`[TUNNEL] You can now connect your Minecraft client to: localhost:${localPort}`)
    activeTunnels.set(localPort, { server, peerId, serverId })
    rl.prompt()
  })

  server.on('error', err => {
    console.error(`\n[TUNNEL Error] Failed to start local server on port ${localPort}: ${err.message}`)
    activeTunnels.delete(localPort)
    rl.prompt()
  })
}

const rl = new Readline({
  input: process.stdin,
  output: process.stdout,
  prompt: '> '
})

rl.prompt()

rl.on('line', line => {
  const message = line.trim()

  if (!message) {
    rl.prompt()
    return
  }

  if (message === '/peers') {
    showPeers()
  } else if (message === '/tunnels') {
    if (activeTunnels.size === 0) {
      console.log('[TUNNEL] No active tunnels')
    } else {
      console.log('[TUNNEL] Active tunnels:')
      for (const [port, info] of activeTunnels) {
        const alias = [...peerAliases].find(([, peerId]) => peerId === info.peerId)?.[0] || info.peerId.slice(0, 8)
        console.log(`- localhost:${port} -> ${alias}:${info.serverId}`)
      }
    }
  } else if (message.startsWith('/untunnel ')) {
    const [, portStr] = message.split(/\s+/)
    const port = parseInt(portStr, 10)
    if (isNaN(port)) {
      console.log('[TUNNEL] Usage: /untunnel <port>')
    } else if (!activeTunnels.has(port)) {
      console.log(`[TUNNEL] No active tunnel on port ${port}`)
    } else {
      const { server, peerId } = activeTunnels.get(port)
      server.close()
      activeTunnels.delete(port)
      console.log(`[TUNNEL] Closed tunnel on port ${port}`)

      // Close all local streams for this peerId
      for (const [streamId, info] of localStreams) {
        if (info.peerId === peerId) {
          info.socket.destroy()
          localStreams.delete(streamId)
        }
      }
    }
  } else if (message.startsWith('/tunnel ')) {
    const [, peerPrefix, serverId, localPortStr] = message.split(/\s+/)
    const resolved = resolvePeer(peerPrefix)
    const localPort = localPortStr ? parseInt(localPortStr, 10) : 25565

    if (!peerPrefix || !serverId) {
      console.log('[TUNNEL] Usage: /tunnel <peer> <server> [localPort]')
    } else if (resolved.error) {
      console.log(`[TUNNEL] ${resolved.error}`)
    } else if (isNaN(localPort) || localPort <= 0 || localPort > 65535) {
      console.log('[TUNNEL] Invalid local port')
    } else {
      startTunnel(resolved.peerId, serverId, localPort)
    }
  } else if (message.startsWith('/command ')) {
    const parts = message.split(/\s+/)
    const peerPrefix = parts[1]
    const serverId = parts[2]
    const commandText = parts.slice(3).join(' ')
    const resolved = resolvePeer(peerPrefix)

    if (!peerPrefix || !serverId || !commandText) {
      console.log('[ACTION] Usage: /command <peer> <server-id> <minecraft-command>')
    } else if (resolved.error) {
      console.log(`[ACTION] ${resolved.error}`)
    } else {
      console.log(`[ACTION] Sending command to ${serverId} on ${peerPrefix}...`)
      stuip.sendAction(resolved.peerId, {
        action: 'SERVER_COMMAND',
        serverId,
        payload: { command: commandText }
      }).then(showActionResult).catch(showActionError)
    }
  } else if (message.startsWith('/delete ')) {
    const [, peerPrefix, serverId] = message.split(/\s+/)
    const resolved = resolvePeer(peerPrefix)

    if (!peerPrefix || !serverId) {
      console.log('[ACTION] Usage: /delete <peer> <server-id>')
    } else if (resolved.error) {
      console.log(`[ACTION] ${resolved.error}`)
    } else {
      console.log(`[ACTION] Deleting server ${serverId} on ${peerPrefix}...`)
      stuip.sendAction(resolved.peerId, {
        action: 'SERVER_DELETE',
        serverId
      }).then(showActionResult).catch(showActionError)
    }
  } else if (message.startsWith('/config ')) {
    const [, peerPrefix, serverId, key, value] = message.split(/\s+/)
    const resolved = resolvePeer(peerPrefix)

    if (!peerPrefix || !serverId || !key || !value) {
      console.log('[ACTION] Usage: /config <peer> <server-id> <key> <value>')
    } else if (resolved.error) {
      console.log(`[ACTION] ${resolved.error}`)
    } else {
      console.log(`[ACTION] Setting config ${key}=${value} on ${serverId} at ${peerPrefix}...`)
      stuip.sendAction(resolved.peerId, {
        action: 'SERVER_UPDATE_CONFIG',
        serverId,
        payload: { key, value }
      }).then(showActionResult).catch(showActionError)
    }
  } else if (message.startsWith('/list ')) {
    const [, peerPrefix] = message.split(/\s+/)
    const resolved = resolvePeer(peerPrefix)

    if (!peerPrefix) {
      console.log('[ACTION] Usage: /list <peer>')
    } else if (resolved.error) {
      console.log(`[ACTION] ${resolved.error}`)
    } else {
      console.log(`[ACTION] Listing servers on ${peerPrefix}...`)
      stuip.sendAction(resolved.peerId, {
        action: 'SERVER_LIST'
      }).then(showActionResult).catch(showActionError)
    }
  } else if (message.startsWith('/create ')) {
    const [, peerPrefix, serverId, template] = message.split(/\s+/)
    const resolved = resolvePeer(peerPrefix)

    if (!peerPrefix || !serverId || !template) {
      console.log('[ACTION] Usage: /create <peer-or-alias> <server-id> <template-or-alias>')
    } else if (resolved.error) {
      console.log(`[ACTION] ${resolved.error}`)
    } else {
      console.log(`[ACTION] Creating ${serverId} on ${peerPrefix} from ${template}...`)
      stuip.sendAction(resolved.peerId, {
        action: 'SERVER_CREATE',
        serverId,
        payload: { template }
      }).then(showActionResult).catch(showActionError)
    }
  } else if (/^\/(status|start|stop|restart)\s/.test(message)) {
    const [command, peerPrefix, serverId] = message.split(/\s+/)
    const resolved = resolvePeer(peerPrefix)

    if (!peerPrefix || !serverId) {
      console.log(`[ACTION] Usage: ${command} <peer-id-or-prefix> <server-id>`)
    } else if (resolved.error) {
      console.log(`[ACTION] ${resolved.error}`)
    } else {
      const action = {
        '/status': 'SERVER_STATUS',
        '/start': 'SERVER_START',
        '/stop': 'SERVER_STOP',
        '/restart': 'SERVER_RESTART'
      }[command]

      stuip.sendAction(resolved.peerId, {
        action,
        serverId,
        payload: {}
      }).then(showActionResult).catch(showActionError)
    }
  } else if (message === '/quit') {
    process.emit('SIGINT')
    return
  } else {
    broadcast({
      type: 'CHAT',
      playerId: selfId,
      payload: { text: message }
    })

    console.log(`[YOU] ${message}`)
  }

  rl.prompt()
})

function showActionResult(result) {
  console.log(`\n[ACTION RESULT] ${result.success ? 'SUCCESS' : 'FAILED'} (exit ${result.exitCode})`)
  if (result.stdout) process.stdout.write(`${result.stdout}\n`)
  if (result.stderr) process.stderr.write(`${result.stderr}\n`)
  rl.prompt()
}

function showActionError(error) {
  console.error(`[ACTION ERROR] ${error.message}`)
  rl.prompt()
}

async function shutdown() {
  if (shuttingDown) return
  shuttingDown = true

  // Close all active local tunnel servers
  for (const [port, info] of activeTunnels) {
    info.server.close()
  }
  activeTunnels.clear()

  // Destroy all active client/server stream sockets
  for (const [, info] of localStreams) {
    info.socket.destroy()
  }
  localStreams.clear()

  for (const [, info] of remoteStreams) {
    info.socket.destroy()
  }
  remoteStreams.clear()

  console.log()
  console.log('[SWARM] Leaving network...')

  rl.close()

  await swarm.destroy()

  process.exit(0)
}

process.on('SIGINT', shutdown)
process.on('SIGTSTP', shutdown)
