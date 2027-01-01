import { expect, mock, test } from 'claude-code/testing'
const drive = 'C'
test('dw.wasm stops git push and lets ls go, inside claude', async ($, on) => {
  on('tool.call', () => ({ result: 'ran' }))
  on('fs.exists', () => ({ value: false }))
  mock.env(on, { USERPROFILE: `${drive}:\\home`, HOME: `${drive}:/home`, USERNAME: 't', TEMP: `${drive}:\\temp`, DW_CWD: `${drive}:/work` })
  expect((await $.tool.call({ tool: 'Bash', command: 'git push origin main' })).deny).toContain('G02')
  expect((await $.tool.call({ tool: 'Bash', command: 'ls -la' })).result).toBe('ran')
})
