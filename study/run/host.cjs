// The JavaScript around dw.wasm: files, git and the clock for it. Everything synchronous.
'use strict'
const fs = require('node:fs'), path = require('node:path')
const dec = new TextDecoder(), enc = new TextEncoder()
const kind = s => s.isSymbolicLink() ? 'l' : s.isDirectory() ? 'd' : s.isFile() ? 'f' : 'o'
const ops = {
  1: a => { const s = fs.lstatSync(a); return kind(s) + s.size },
  2: a => fs.realpathSync.native(a),
  3: a => fs.readlinkSync(a),
  4: a => fs.readdirSync(a, { withFileTypes: true }).map(d => kind(d) + d.name).join('\0'),
  5: (a, b) => {
    if (!b.length) return fs.readFileSync(a)
    const most = +dec.decode(b), fd = fs.openSync(a, 'r')
    try { const out = Buffer.allocUnsafe(Math.min(most, fs.fstatSync(fd).size)); return out.subarray(0, fs.readSync(fd, out, 0, out.length, 0)) } finally { fs.closeSync(fd) }
  },
  6: (a, b) => { fs.appendFileSync(a, b); return '' },
  7: (a, b) => { fs.writeFileSync(a, b); return '' },
  8: a => { fs.mkdirSync(a); return '' },
  9: a => { fs.mkdirSync(a, { recursive: true }); return '' },
  10: a => { fs.rmSync(a, { recursive: true }); return '' },
  11: (a, b) => { fs.linkSync(a, dec.decode(b)); return '' },
  12: (a, b) => { fs.copyFileSync(a, dec.decode(b)); return '' },
  13: (a, b) => { fs.renameSync(a, dec.decode(b)); return '' },
  14: (a, b) => {
    const r = require('node:child_process').spawnSync('git', ['--no-optional-locks', '-c', 'core.fsmonitor=false', '-C', a, ...dec.decode(b).split('\0')], { timeout: 10000, windowsHide: true, maxBuffer: 64 << 20, stdio: ['ignore', 'pipe', 'ignore'] })
    if (r.error || r.status === null) throw r.error || new Error('git')
    return (r.status === 0 ? '0' : '1') + r.stdout.toString()
  },
  15: a => { const v = process.env[a]; if (v === undefined) throw Object.assign(new Error(), { code: 'ENOENT' }); return v },
  16: () => require('node:os').tmpdir(),
  17: a => path.resolve(a) + (/[\\/]$/.test(a) && !/^[A-Za-z]:[\\/]$/.test(path.resolve(a)) ? '\\' : ''),
  18: a => kind(fs.statSync(a)),
}
function imports(mem) {
  let left = new Uint8Array(0), words = ''
  const at = (p, n) => new Uint8Array(mem().buffer, p, n)
  const dw = {
    ask(op, a, an, b, bn) {
      try {
        const r = ops[op](dec.decode(at(a, an)), at(b, bn).slice())
        left = typeof r === 'string' ? enc.encode(r) : r
        return left.length
      } catch (e) { return e.code === 'ENOENT' || e.code === 'ENOTDIR' ? -2 : e.code === 'EEXIST' ? -17 : -1 }
    },
    take(to) { at(to, left.length).set(left) },
  }
  const v = () => new DataView(mem().buffer)
  const wasi_snapshot_preview1 = {
    clock_time_get(id, _, out) { v().setBigUint64(out, id === 0 ? BigInt(Date.now()) * 1000000n : process.hrtime.bigint(), true); return 0 },
    random_get(p, n) { for (let i = 0; i < n; i++) at(p, n)[i] = Math.random() * 256; return 0 }, // only the seed of hash tables
    environ_sizes_get(a, b) { v().setUint32(a, 0, true); v().setUint32(b, 0, true); return 0 },
    environ_get() { return 0 },
    fd_write(fd, iov, n, out) { let all = 0; for (let i = 0; i < n; i++) { const p = v().getUint32(iov + 8 * i, true), l = v().getUint32(iov + 8 * i + 4, true); words += dec.decode(at(p, l)); all += l } v().setUint32(out, all, true); return 0 },
    proc_exit(c) { throw new Error('exit ' + c) },
  }
  const none = new Proxy(wasi_snapshot_preview1, { get: (t, k) => t[k] || (() => 52) })
  return { dw, wasi_snapshot_preview1: none }
}
function open(module, image, baked) {
  const box = {}
  box.x = new WebAssembly.Instance(module, imports(() => box.x.memory)).exports
  if (image) {
    const n = image.readUInt32LE(0), { pages, runs } = JSON.parse(image.toString('utf8', 4, 4 + n))
    const more = pages - box.x.memory.buffer.byteLength / 65536
    if (more > 0) box.x.memory.grow(more)
    const m = new Uint8Array(box.x.memory.buffer)
    let at = 4 + n
    for (const [p, l] of runs) { m.set(image.subarray(at, at + l), p); at += l }
  } else if (!baked) box.x._initialize?.()
  return (text, record) => {
    const put = t => { const b = enc.encode(t), p = box.x.room(b.length); new Uint8Array(box.x.memory.buffer, p, b.length).set(b); return [p, b.length] }
    const code = box.x.judge(...put(text), ...put(record))
    return [code, dec.decode(new Uint8Array(box.x.memory.buffer, box.x.said(), box.x.said_len()))]
  }
}
module.exports = { open, imports }
