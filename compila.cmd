@echo off
rem Prepara gli strumenti di Visual Studio (compilatore, CMake, Ninja), poi lancia cargo.
rem   compila              compila e crea la cartella RuProx con l'app
rem   compila test         prove automatiche
rem   compila build        versione di sviluppo
setlocal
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
