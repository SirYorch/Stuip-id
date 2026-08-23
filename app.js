const FramedStream = require('framed-stream')
const PearRuntime = require('pear-runtime')
const ReadyResource = require('ready-resource')

module.exports = class App extends ReadyResource {
  constructor ({ dir, app, updates, version, upgrade, name }) {
    super()
    this.dir = dir
    this.app = app
    this.updates = updates
    this.version = version
    this.upgrade = upgrade
    this.name = name
    this.IPC = null
    this.pipe = null
  }

  _open () {
    this.IPC = PearRuntime.run(require.resolve('./workers/updater.js'), [
      String(this.updates), this.version, this.upgrade, this.name,
      this.dir, this.app || ''
    ])
    this.pipe = new FramedStream(this.IPC)
    this.pipe.on('data', data => this._onmessage(data))
    this.pipe.on('error', err => this.emit('error', err))
    this.IPC.on('error', err => this.emit('error', err))
  }

  _close () {
    this.pipe?.destroy()
    this.IPC?.destroy()
    this.pipe = null
    this.IPC = null
  }

  _onmessage (data) {
    const message = data.toString()
    if (message === 'updated') this.pipe?.write('pear:applyUpdate')
    console.log(`[updater] ${message}`)
  }

  async exit (code = 0) {
    Bare.exitCode = code
    await this.close()
  }
}
