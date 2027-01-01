@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem try.cmd NAME : runs every kind with one action that must stop (git push) and one that must go (ls); writes results\NAME.txt
rem It is a .cmd on purpose: cmd.exe is part of Windows, so this file runs whatever the policy is.
cd /d "%~dp0"
set "R=results\%~1.txt"
if not exist results mkdir results
if not exist work mkdir work
echo {"session_id":"s","hook_event_name":"PreToolUse","cwd":"%SystemDrive%/work","tool_name":"Bash","tool_input":{"command":"git push origin main"}}>work\stop.json
echo {"session_id":"s","hook_event_name":"PreToolUse","cwd":"%SystemDrive%/work","tool_name":"Bash","tool_input":{"command":"ls -la"}}>work\go.json
echo == %~1 (wanted: stop 2, go 0)>"%R%"
for %%J in (stop go) do (
  call :one %%J "dw.exe" "guard\versions\v1\dw.exe" work\r.jsonl
  call :one %%J "guard.cmd" cmd /d /c guard\guard.cmd claude gate x
  call :one %%J "node+wasm" node run\onb.cjs work\r.jsonl
  call :one %%J "python 6.2.0" python -I -X utf8 ..\tools\safe_hook_guard.py --rules ..\tools\guard_rules.json --profile worker --audit work\p.jsonl
)
call :one go "git.exe" git --version
call :one go "git bash" "%ProgramFiles%\Git\bin\bash.exe" -c "echo hi"
call :one go "git bash cat.exe (not signed)" "%ProgramFiles%\Git\usr\bin\cat.exe" work\go.json
if exist cc\node_modules\@anthropic-ai\claude-code-win32-x64\claude.exe call :one go "mod+wasm inside claude.exe" cc\node_modules\@anthropic-ai\claude-code-win32-x64\claude.exe plugin test mod
rem the error as a program sees it
node -e "const r=require('child_process').spawnSync('guard/versions/v1/dw.exe',['work/r.jsonl'],{input:'{}'});console.log('node starts dw.exe: status',r.status,'error',r.error&&r.error.code,r.error&&r.error.errno)">>"%R%" 2>&1
python -I -c "import subprocess,os;subprocess.run([os.path.abspath('guard/versions/v1/dw.exe'),'work/r.jsonl'],input=b'{}');print('python starts dw.exe: ran')" >work\said.txt 2>&1
findstr /b "python OSError Permission File" work\said.txt >>"%R%"
type "%R%"
exit /b 0
:one
set "J=%~1"
set "N=%~2"
shift
shift
set "A="
:more
if "%~1"=="" goto run
set A=%A% %1
shift
goto more
:run
%A% <work\%J%.json >work\said.txt 2>&1
>>"%R%" echo %J% ^| %N% ^| exit %errorlevel%
findstr /n "^" work\said.txt | findstr /b "1: 2: 3:" >>"%R%"
exit /b 0
