@echo off
rem Prepara gli strumenti di Visual Studio (compilatore, CMake, Ninja), poi lancia cargo.
rem   compila              compila e crea la cartella RuProx con l'app
rem   compila test         prove automatiche
rem   compila build        versione di sviluppo
rem   compila pubblica     prepara la cartella Pubblica: installatori e aggiornamenti
rem   compila carica       manda gli aggiornamenti su GitHub, ramo aggiornamenti
setlocal
if "%~1"=="carica" goto carica
if defined VSCMD_VER goto pronto
set "VSW=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
for /f "usebackq delims=" %%i in (`"%VSW%" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VS=%%i"
if not defined VS echo Servono i Build Tools di Visual Studio con C++ e CMake& exit /b 1
call "%VS%\VC\Auxiliary\Build\vcvars64.bat" >nul
:pronto
cd /d "%~dp0"
rem I programmi distribuiti non devono contenere il percorso della cartella utente.
set "CARGO_ENCODED_RUSTFLAGS=--remap-path-prefix=%USERPROFILE%=~"
if "%~1"=="pubblica" (cargo build --release -p installa --bins && cargo run --release -p installa --bin pubblica) else if "%~1"=="" (cargo build --release && cargo run --release) else cargo %*
exit /b %errorlevel%

:carica
rem Un ramo a parte con un solo commit, rifatto ogni volta: il deposito non cresce a ogni versione.
cd /d "%~dp0Pubblica\ruprox" || exit /b 1
if not exist versione.json echo Prima serve: compila pubblica& exit /b 1
for /f "delims=" %%i in ('git -C "%~dp0." remote get-url origin') do set "DOVE=%%i"
for /f "delims=" %%i in ('git -C "%~dp0." config user.name') do set "CHI=%%i"
for /f "delims=" %%i in ('git -C "%~dp0." config user.email') do set "POSTA=%%i"
set "GIT_DIR=%~dp0Pubblica\aggiornamenti.git"
set "GIT_WORK_TREE=%cd%"
if exist "%GIT_DIR%" rmdir /s /q "%GIT_DIR%"
git init -q -b aggiornamenti || exit /b 1
git config core.autocrlf false
git config user.name "%CHI%"
git config user.email "%POSTA%"
git add -A && git commit -q -m "Aggiornamenti di RuProx" && git push -f "%DOVE%" aggiornamenti:aggiornamenti
set "ESITO=%errorlevel%"
rmdir /s /q "%GIT_DIR%"
exit /b %ESITO%
