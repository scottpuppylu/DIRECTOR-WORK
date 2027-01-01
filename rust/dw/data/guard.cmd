@echo off
setlocal EnableExtensions DisableDelayedExpansion
rem guard.cmd PLATFORM gate^|other CHECK : starts the dw the pointer names; when it does not start, the one before it; when neither does, the short list.
rem dw answers 0 (go on) or 2 (stop). Any other number means it did not do its work.
rem cmd reads this file line by line while it runs: dw replaces it only when its text changes.
set "D=%~dp0"
if not exist "%D%current" if exist "%D%..\current" set "D=%~dp0..\"
set "CUR="
set "PREV="
if exist "%D%current" (set /p CUR=& set /p PREV=)<"%D%current"
if not defined CUR goto none
if not exist "%D%versions\%CUR%\dw.exe" goto before
"%D%versions\%CUR%\dw.exe" hook --platform %1 --kind %2 --check %3
if %errorlevel%==0 exit /b 0
if %errorlevel%==2 exit /b 2
:before
if not defined PREV goto none
if not exist "%D%versions\%PREV%\dw.exe" goto none
"%D%versions\%PREV%\dw.exe" hook --platform %1 --kind %2 --check %3
if %errorlevel%==0 exit /b 0
if %errorlevel%==2 exit /b 2
:none
if not "%2"=="gate" goto other
rem two cmd of the same second draw the same RANDOM: the folder belongs to the one that could make it
set /a N=0
:again
set /a N+=1
if %N% gtr 60 goto unreadable
set "T=%TEMP%\dw_%RANDOM%_%RANDOM%"
mkdir "%T%" 2>nul || goto again
set "F=%T%\a.json"
findstr "^" >"%F%" 2>nul
findstr /r /c:"\"tool_name\"" /c:"\"toolCall\"" "%F%" >nul 2>&1 || goto unreadable
findstr /r /c:"\"tool_name\" *: *\"Write\"" /c:"\"tool_name\" *: *\"Edit\"" /c:"\"tool_name\" *: *\"MultiEdit\"" /c:"\"tool_name\" *: *\"NotebookEdit\"" /c:"\"tool_name\" *: *\"apply_patch\"" /c:"\"name\" *: *\"write_to_file\"" /c:"\"name\" *: *\"write_file\"" /c:"\"name\" *: *\"edit_file\"" /c:"\"name\" *: *\"replace_file_content\"" /c:"\"name\" *: *\"multi_replace_file_content\"" "%F%" >nul 2>&1 && goto writes
rem findstr keeps a list to itself while it reads it: each one gets its own copy
copy /b /y "%~dp0stop_words.txt" "%T%\l.txt" >nul 2>&1
findstr /i /r /g:"%T%\l.txt" "%F%" >nul 2>&1
rem 1 = the list was read and nothing in it is there; anything else (found, or no list) stops
if %errorlevel%==1 goto go_on
goto stop
:writes
copy /b /y "%~dp0own_files.txt" "%T%\l.txt" >nul 2>&1
findstr /i /r /g:"%T%\l.txt" "%F%" >nul 2>&1
if %errorlevel%==1 goto go_on
:stop
call :tidy
call :note %1 %3 stopped
if "%1"=="agy" echo {"decision":"deny","reason":"[NOT_CHECKED] Not done: DW cannot start, so deleting, throwing away changes, pushing, secret files and DW's own files wait. Reading, editing code, git add and git commit work. Repair: the line in DIRECTOR/dw/repair.txt"}
if "%1"=="agy" exit /b 0
echo [NOT_CHECKED] Not done: DW cannot start, so deleting, throwing away changes, pushing, secret files and DW's own files wait. Reading, editing code, git add and git commit work. Repair: 1>&2
type "%~dp0repair.txt" 1>&2 2>nul
exit /b 2
:unreadable
call :tidy
if "%1"=="agy" echo {"decision":"deny","reason":"[NOT_CHECKED] Not done: DW stopped half way and the action could not be read. Run it again."}
if "%1"=="agy" exit /b 0
echo [NOT_CHECKED] Not done: DW stopped half way and the action could not be read. Run it again. 1>&2
exit /b 2
:go_on
call :tidy
call :note %1 %3 went-on
if "%1"=="agy" echo {"decision":"allow","reason":"[NOT_CHECKED] DW cannot start; nobody checked this. Only the worst actions are stopped now. Repair: the line in DIRECTOR/dw/repair.txt"}
if "%1"=="agy" exit /b 0
mkdir "%D%told_cannot_start" 2>nul || exit /b 0
echo {"systemMessage":"[NOT_CHECKED] DW cannot start; only the worst actions are stopped now. Repair: the line in DIRECTOR/dw/repair.txt","hookSpecificOutput":{"hookEventName":"PreToolUse","additionalContext":"[NOT_CHECKED] DW cannot start; nobody checks what you do now, only the worst actions are stopped. Repair: run the line in DIRECTOR/dw/repair.txt"}}
exit /b 0
:other
if "%1"=="agy" echo {}
exit /b 0
:note
set /a N=0
:note_again
set /a N+=1
if %N% gtr 300 exit /b 0
rem one cmd at a time can have the file open
(>>"%D%not_checked.txt" echo %DATE:~-10% %TIME% %1 %2 DW_CANNOT_START %3) 2>nul || goto note_again
exit /b 0
:tidy
if defined F del "%F%" "%T%\l.txt" >nul 2>&1
if defined T rmdir "%T%" >nul 2>&1
exit /b 0
