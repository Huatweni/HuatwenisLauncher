@echo off
rem Builds mods\HuatweniPresence.asi (ViceHook plugin). Needs the MSVC Build Tools.
setlocal
call "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" >nul || exit /b 1
cd /d "%~dp0"
if not exist out mkdir out
rem The import library is made from ViceHook.def (kept out of git).
if not exist lib\ViceHook.lib lib /nologo /def:lib\ViceHook.def /machine:x64 /out:lib\ViceHook.lib || exit /b 1
cl /nologo /std:c++17 /O2 /MT /EHsc /W4 /utf-8 /DNOMINMAX /DWIN32_LEAN_AND_MEAN /D_CRT_SECURE_NO_WARNINGS /Isrc src\presence.cpp /LD /Fo:out\ /Fe:out\HuatweniPresence.asi /link lib\ViceHook.lib user32.lib || exit /b 1
echo built out\HuatweniPresence.asi
