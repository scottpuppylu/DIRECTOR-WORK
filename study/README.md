# Study: which ways to judge an action still work where only signed programs may run

Not part of any release. The workflow is `.github/workflows/only_signed.yml`; it puts Windows' own Smart App Control policy
(without its cloud reputation) on a throw-away GitHub machine, runs `try.cmd`, and takes the policy off again.
Do not run `policy.ps1` output on your own computer.

- `rust/`: the judging part of dw 7.0.0 (unreleased) with a small entry, `mini`. NOTICE names the parts of others.
- `run/`: the same code as WASM for Node. `dwb.wasm` is `dw.wasm` with its memory prepared by `bake.cjs`, which answers
  every question of the program from a made-up world, so nothing of the computer it was made on can be in it.
  To make it again: build `mini` for `wasm32-wasip1`, then `node bake.cjs dw.wasm dwb.wasm`.
- `mod/`: the same WASM inside Claude Code, as a plugin function.
- `guard/`: the batch file that starts `dw.exe`, with its fallback list.
