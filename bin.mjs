import fs from 'bare-fs'
import path from 'bare-path'
import process from 'bare-process'
import { persistent } from 'bare-storage'
import { fileURLToPath } from 'bare-url'
import { isWindows } from 'which-runtime'
import pkg from './package.json'
import assets from './assets.js'
import App from './app.js'

const appName = pkg.productName || pkg.name
const isDev = path.basename(Bare.argv[0]) === (isWindows ? 'bare.exe' : 'bare')
const args = Bare.argv.slice(isDev ? 2 : 1)
const updates = !args.includes('--no-updates')
const room = args.find(arg => !arg.startsWith('-'))

if (args.includes('--version') || args.includes('-v')) {
  console.log(`${appName} v${pkg.version}`)
  Bare.exit()
}
if (!room) {
  console.error(`Usage: ${appName} [--no-updates] <room-name>`)
  Bare.exit(1)
}

const root = isDev ? fileURLToPath(new URL('.', import.meta.url)) : path.join(persistent(), appName)
const runtimeDir = path.join(root, 'runtime')
const managerPath = isDev ? fileURLToPath(new URL('./mc-manager.sh', import.meta.url)) : path.join(runtimeDir, 'mc-manager.sh')

if (!fs.existsSync(root)) fs.mkdirSync(root)
if (!fs.existsSync(runtimeDir)) fs.mkdirSync(runtimeDir)
if (!isDev) {
  const bundledManager = assets.manager.startsWith('file:') ? fileURLToPath(assets.manager) : assets.manager
  fs.copyFileSync(bundledManager, managerPath)
  fs.chmodSync(managerPath, 0o755)
}

process.env.STUIP_DATA_DIR = root
process.env.STUIP_MANAGER_SCRIPT = managerPath
process.env.STUIP_ROOM = room

const app = new App({
  dir: path.join(root, 'updater'),
  app: isDev ? null : process.execPath,
  updates,
  version: pkg.version,
  upgrade: pkg.upgrade,
  name: isWindows ? `${appName}.exe` : appName
})

if (updates) {
  process.on('SIGHUP', () => app.exit(129))
  process.on('SIGINT', () => app.exit(130))
  process.on('SIGQUIT', () => app.exit(131))
  process.on('SIGTERM', () => app.exit(143))
}

try {
  if (updates) await app.ready()
  await import('./peer.mjs')
} catch (error) {
  console.error(`[${appName}]`, error)
  if (updates) await app.close()
  Bare.exit(1)
}
