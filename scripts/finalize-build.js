const fs = require('fs')
const path = require('path')

const directory = path.resolve(__dirname, '..', 'out', 'linux-x64', 'STUIP-ID')
const source = path.join(directory, 'stuip-id')
const target = path.join(directory, 'STUIP-ID')

if (fs.existsSync(source)) fs.renameSync(source, target)
if (!fs.existsSync(target)) throw new Error(`Build executable not found: ${target}`)
fs.chmodSync(target, 0o755)
