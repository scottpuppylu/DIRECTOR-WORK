'use strict'
if (process.env.DW_CACHE) require('node:module').enableCompileCache(process.env.DW_CACHE)
const fs = require('node:fs')
let code = 2, words = '[NOT_CHECKED] dw could not do its work\n'
try {
  const { open } = require('./host.cjs')
  const t = process.env.DW_TIME ? [performance.now()] : null
  const bytes = fs.readFileSync(__dirname + '/dwb.wasm')
  const mod = new WebAssembly.Module(bytes); t?.push(performance.now())
  const judge = open(mod, null, true)
  const text = fs.readFileSync(0, 'utf8')
  ;[code, words] = judge(text, process.argv[2] || ''); t?.push(performance.now())
  if (t) words += JSON.stringify(t.map(x => +x.toFixed(1))) + '\n'
} catch (e) { words += String(e.stack || e).slice(0, 300) + '\n' }
if (words) fs.writeSync(2, words)
process.exitCode = code
