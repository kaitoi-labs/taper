@echo off
setlocal
rem Use a native x64 or ARM64 Visual Studio developer prompt and matching MSVC Rust toolchain.
pushd "%~dp0..\..\.."
set "CARGO_TARGET_DIR=%CD%\target"
cargo build --release --locked --example file_preview || exit /b 1
pushd target\release
cl /nologo /std:c++17 /EHsc /MT /utf-8 /O2 /LD /D_WIN32_WINNT=0x0A00 "..\..\tools\files\windows\Preview.cpp" examples\file_preview.lib /link /def:"..\..\tools\files\windows\Preview.def" /OUT:Preview.dll gdi32.lib comctl32.lib shlwapi.lib uuid.lib ole32.lib user32.lib opengl32.lib ws2_32.lib ntdll.lib userenv.lib bcrypt.lib advapi32.lib synchronization.lib || exit /b 1
popd
popd
