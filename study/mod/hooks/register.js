// Study E26: the same dw.wasm inside Claude Code. No program is started for an action.
const enc = new TextEncoder(), dec = new TextDecoder()
const bytes = b64 => Uint8Array.fromBase64 ? Uint8Array.fromBase64(b64) : Uint8Array.from(atob(b64), c => c.charCodeAt(0))
const none = () => { throw Object.assign(new Error('none'), { code: -2 }) }
function win(p, cwd) { // path.win32.resolve, the small part that is needed
  p = p.replace(/\//g, '\\')
  if (!/^[A-Za-z]:\\/.test(p) && !p.startsWith('\\\\')) p = p.startsWith('\\') ? cwd.slice(0, 2) + p : cwd.replace(/\//g, '\\') + '\\' + p
  const out = []
  for (const part of p.slice(3).split(/\\+/)) if (part === '..') out.pop(); else if (part && part !== '.') out.push(part)
  return p.slice(0, 3) + out.join('\\')
}
let ready
async function load($) {
  const mod = await $.wasm.compile('./dw.wasm')
  const env = { USERPROFILE: await $.env.get('USERPROFILE'), HOME: await $.env.get('HOME'), USERNAME: await $.env.get('USERNAME'), TEMP: await $.env.get('TEMP') }
  return { mod, env }
}
async function ask($, r, cwd, text) {
  let left = new Uint8Array(0), x, asked = 0
  const kind = s => s.isLink ? 'l' : s.kind === 'dir' ? 'd' : s.kind === 'file' ? 'f' : 'o'
  const stat = async (p, o) => { if (!(await $.fs.exists(p))) none(); return $.fs.stat(p, o) }
  const ops = {
    1: async a => { const s = await stat(a); return kind(s) + s.size },
    2: async a => (await stat(a, { resolve: true })).realPath ?? none(),
    3: async a => { const s = await stat(a, { resolve: true }); return s.isLink ? s.realPath ?? none() : none() },
    4: async a => (await $.fs.list(a)).map(d => (d.isLink ? 'l' : d.kind === 'dir' ? 'd' : d.kind === 'file' ? 'f' : 'o') + d.name).join('\0'),
    5: async a => { if (!(await $.fs.exists(a))) none(); return bytes((await $.fs.read(a, { as: 'bytes' })).base64) },
    14: async (a, b) => { const g = await $.process.run(['git', '--no-optional-locks', '-c', 'core.fsmonitor=false', '-C', a, ...dec.decode(b).split('\0')], { timeout: 10000 }); return (g.exitCode === 0 ? '0' : '1') + g.stdout },
    15: async a => r.env[a] ?? none(),
    16: async () => r.env.TEMP,
    17: async a => win(a, cwd),
    18: async a => { const s = await stat(a); return s.kind === 'dir' ? 'd' : s.kind === 'file' ? 'f' : 'o' },
  }
  const at = (p, n) => new Uint8Array(x.memory.buffer, p, n), v = () => new DataView(x.memory.buffer)
  const end = performance.now() + 20000
  const imports = {
    dw: {
      ask: new WebAssembly.Suspending(async (op, a, an, b, bn) => {
        asked++
        if (performance.now() > end) throw new Error('out of time')
        try { const o = await ops[op](dec.decode(at(a, an).slice()), at(b, bn).slice()); left = typeof o === 'string' ? enc.encode(o) : o; return left.length } catch (e) { return e.code === -2 ? -2 : -1 }
      }),
      take: to => { at(to, left.length).set(left) },
    },
    wasi_snapshot_preview1: {
      clock_time_get: (id, _, o) => { v().setBigUint64(o, BigInt(Math.round((id ? performance.now() : Date.now()) * 1e6)), true); return 0 },
      random_get: () => 0, environ_get: () => 0,
      environ_sizes_get: (a, b) => { v().setUint32(a, 0, true); v().setUint32(b, 0, true); return 0 },
      fd_write: (fd, iov, n, o) => { let all = 0; for (let i = 0; i < n; i++) all += v().getUint32(iov + 8 * i + 4, true); v().setUint32(o, all, true); return 0 },
      proc_exit: c => { throw new Error('exit ' + c) },
    },
  }
  x = (await WebAssembly.instantiate(r.mod, imports)).exports
  const t = enc.encode(text), p = x.room(t.length)
  at(p, t.length).set(t)
  const code = await WebAssembly.promising(x.judge)(p, t.length, 0, 0)
  return [code, dec.decode(at(x.said(), x.said_len()).slice()), asked]
}
export const register = on => {
  on('tool.call', async ($, e, next) => {
    const a = performance.now()
    ready ??= load($)
    const r = await ready
    const b = performance.now()
    const { tool, ...input } = e
    const cwd = (await $.env.get('DW_CWD')) ?? await $.session.cwd()
    const [code, words, asked] = await ask($, r, cwd, JSON.stringify({ session_id: 's', cwd, tool_name: tool, tool_input: input }))
    const spent = `{load ${(b - a).toFixed(1)} judge ${(performance.now() - b).toFixed(1)} asked ${asked}}`
    if (code !== 0) return { deny: words.trim() + ' ' + spent }
    return next(e)
  }).catch(($, e, next) => next.called ? next(e) : { deny: 'DW: its check failed (' + next.error?.kind + ' ' + String(next.error?.message ?? '').slice(0, 200) + ')' })
}
