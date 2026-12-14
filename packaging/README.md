# Windows release

1. On Windows x64, follow the [build prerequisites](../README.md). Match the version in
   `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and all three WinGet templates.
2. From the repo root run `powershell -ExecutionPolicy Bypass -File scripts\package.ps1`.
   The script runs `build.ps1`, then uses Tauri CLI 2.13.0 to bundle the release EXE.
   The first build needs network access for dependencies and NSIS tools.
   The last line gives the setup EXE path and size.
3. SmartScreen may warn about an unfamiliar download. Optional Authenticode signing
   must be complete before hashing. Keep signing credentials outside the repository.
   Upload the final setup EXE to a versioned release. Run
   `Get-FileHash -Algorithm SHA256 -LiteralPath '<setup.exe path>'` on that same file.
4. Copy `packaging/winget` to a staging directory. Replace `<RELEASE_URL>` with the
   direct HTTPS asset URL, `<SHA256>` with the 64-digit hex hash and `<LICENSE>` with
   the approved license. Run `winget validate --manifest <staging-directory>` before
   submitting the three files to microsoft/winget-pkgs.

The per-user installer keeps `%LOCALAPPDATA%\Programs\claude-taskbar\claude-taskbar.exe`
stable for existing hooks. Tauri creates the Start menu shortcut and registers the
uninstaller in Installed apps. For permanent removal, uninstall hooks in the app,
disable Start with Windows and quit before uninstalling.

The [Tauri updater](https://v2.tauri.app/plugin/updater/) is deferred until a release
owner provisions a separate signing key pair and hosts signed update metadata.
