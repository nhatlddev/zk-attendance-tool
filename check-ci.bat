@echo off
setlocal enabledelayedexpansion

cd /d "%~dp0"

set "RUST_ONLY=0"
set "NO_PAUSE=0"

for %%A in (%*) do (
    if /I "%%~A"=="--rust-only" set "RUST_ONLY=1"
    if /I "%%~A"=="--no-pause" set "NO_PAUSE=1"
)

echo ==================================================
echo  zk-attendance-tool - Pre-push CI Check
echo ==================================================

rem Ensure MSVC linker (link.exe) is available on PATH.
where link.exe >nul 2>&1
if errorlevel 1 (
    set "VCVARS="
    set "VSWHERE=%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe"
    if exist "!VSWHERE!" (
        for /f "usebackq tokens=*" %%I in (`"!VSWHERE!" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do (
            if exist "%%I\VC\Auxiliary\Build\vcvars64.bat" set "VCVARS=%%I\VC\Auxiliary\Build\vcvars64.bat"
        )
    )
    if "!VCVARS!"=="" if exist "C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat" set "VCVARS=C:\Program Files\Microsoft Visual Studio\18\Community\VC\Auxiliary\Build\vcvars64.bat"
    if "!VCVARS!"=="" if exist "C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat" set "VCVARS=C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Auxiliary\Build\vcvars64.bat"
    if "!VCVARS!"=="" if exist "C:\Program Files\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat" set "VCVARS=C:\Program Files\Microsoft Visual Studio\2022\BuildTools\VC\Auxiliary\Build\vcvars64.bat"
    if "!VCVARS!"=="" if exist "C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars64.bat" set "VCVARS=C:\Program Files (x86)\Microsoft Visual Studio\2019\BuildTools\VC\Auxiliary\Build\vcvars64.bat"

    if "!VCVARS!"=="" (
        echo [WARN] Could not find vcvars64.bat. If Cargo fails with missing link.exe, run from Developer Command Prompt.
    ) else (
        echo [INFO] Loading MSVC environment: !VCVARS!
        call "!VCVARS!" >nul
        if errorlevel 1 (
            echo [FAIL] Failed to load vcvars64.bat
            goto :fail
        )
    )
)

if "%RUST_ONLY%"=="0" (
    echo.
    echo [1/4] Frontend checks ^(web/^)...
    pushd web || goto :fail
    if not exist node_modules (
        echo [INFO] web\node_modules missing, running npm ci...
        call npm ci --no-audit --no-fund || (popd & goto :fail)
    )
    call npm run lint || (popd & goto :fail)
    call npm test || (popd & goto :fail)
    call npm run check-i18n || (popd & goto :fail)
    call npm run build || (popd & goto :fail)
    popd
) else (
    echo.
    echo [1/4] Frontend checks skipped ^(--rust-only^).
)

echo.
echo [2/4] Rust format ^(cargo fmt^)...
cargo fmt --all || goto :fail
cargo fmt --all -- --check || goto :fail

echo.
echo [3/4] Rust clippy ^(cargo clippy --workspace --all-targets^)...
cargo clippy --workspace --all-targets || goto :fail

echo.
echo [4/4] Rust tests ^(cargo test --workspace^)...
cargo test --workspace || goto :fail

echo.
git status -s -- crates/zk-api/assets/web > "%TEMP%\zk_web_status.txt" 2>nul
for %%F in ("%TEMP%\zk_web_status.txt") do set "WEB_STATUS_SIZE=%%~zF"
if not "!WEB_STATUS_SIZE!"=="0" (
    echo [WARN] Built web assets changed. Remember to commit crates/zk-api/assets/web before pushing:
    type "%TEMP%\zk_web_status.txt"
)
del "%TEMP%\zk_web_status.txt" >nul 2>&1

echo.
echo ==================================================
echo  [PASS] All checks passed!
echo ==================================================
if "%NO_PAUSE%"=="0" pause
exit /b 0

:fail
echo.
echo ==================================================
echo  [FAIL] Check failed! See error output above.
echo ==================================================
if "%NO_PAUSE%"=="0" pause
exit /b 1
