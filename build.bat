@echo off
cd /d "%~dp0"
echo Compilazione di Casual Singer Studio in corso...
cargo build --release --bin CasualSingerStudio
if errorlevel 1 goto fine
echo Fatto: target\release\CasualSingerStudio.exe
echo Accanto servono onnxruntime.dll e DirectML.dll (pacchetto onnxruntime-directml 1.24.4).
:fine
pause
