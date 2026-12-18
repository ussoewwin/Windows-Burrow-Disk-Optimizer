DiskOptimizer 1.0.8 expands the native **System Cleanup** engine (`src/cleanup.rs`) from 7 to 13 targets, adds Rust `target\` build-directory discovery and safe DriverStore driver removal, and introduces next-reboot deletion for User Temp files that cannot be removed immediately — exposed as a dedicated **Delete user temp files at next reboot** button that schedules the remaining entries and restarts Windows automatically.

## Highlights

- **Six New Cleanup Targets (13 in Total)** — The **System Cleanup** tab now lists 13 targets in a scrollable card: Topaz Video preview & thumbnail caches, Ollama updater leftovers, DriverUpdater download cache, AppData dev / build / updater caches (`npm-cache`, `puccinialin`, `ort.pyke.io`, `zwork-updater`), Playwright browser binaries (`ms-playwright`), and old unused DriverStore driver packages.
- **Rust `target\` Build Cache Discovery (`src/cleanup.rs`)** — The Rust Cargo target now also discovers and removes `target\` build directories under `~/GitHub`, `~/source/repos`, `~/projects`, and `~/dev` (directories that contain `Cargo.toml`; `.git`, `node_modules`, and `target` are skipped while searching; NTFS reparse points are never followed). `.cargo\bin` remains protected.
- **Old Unused DriverStore Drivers** — Active driver packages are collected from `SYSTEM\CurrentControlSet\Control\Class` (`InfPath` values). Unreferenced `C:\Windows\INF\oem*.inf` packages are resolved to their DriverStore folder via `SetupGetInfDriverStoreLocationW` and removed with `pnputil /delete-driver <oem.inf>` — `/force` is never passed; failures are logged and skipped.
- **Delete Blocked User Temp Files at Next Boot** — User Temp files that cannot be deleted now (for example, blocked by a security filter) are appended to `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\PendingFileRenameOperations` as delete entries (`*1\??\<path>` followed by an empty destination, the format `MoveFileExW` writes on Windows 11). Files are registered first, then directories deepest-first, and existing entries are preserved. The Session Manager deletes them during the next normal boot.
- **Automatic Restart via the Reboot Button (`src/main.rs`)** — The new **Delete user temp files at next reboot** button runs the User Temp cleanup only, registers the remaining entries, and then launches `shutdown.exe /r /t 0 /f` so the restart happens automatically. If nothing needed to be scheduled, no restart is performed. The normal **Scan** and **Run Cleanup** buttons never restart the PC.
- **UI, Settings & Localization** — The 13-row card is scrollable; long labels are truncated with an ellipsis before the right-side size badge; the DriverStore and Installer rows show the protected package count. New `Cleanup_DriverStore`, `Cleanup_Topaz`, `Cleanup_OllamaUpd`, `Cleanup_DrvUpdDl`, `Cleanup_DevLocal`, and `Cleanup_Playwright` toggles are stored in `settings.txt`. New strings are translated across English, Japanese (`日本語`), Simplified Chinese (`简体中文`), Traditional Chinese (`繁體中文`), French (`Français`), and Spanish (`Español`).
- **Documentation** — Updated `README.md` (13 cleanup targets, protection notes, settings keys) and replaced `png/06_systemcleanup.png` with the new System Cleanup screenshot.

## System Cleanup Targets (v1.0.8)

| # | Target | Location | Safety / Behaviour |
|---|---|---|---|
| 1 | Glary Utilities Logs | `%APPDATA%\GlarySoft\Glary Utilities\Log` | Removes accumulated cleaner log files; locked files are skipped |
| 2 | Rust Cargo & `target` Build Cache | `.cargo\git`, `.cargo\registry`, plus discovered `target\` directories under `~/GitHub`, `~/source/repos`, `~/projects`, `~/dev` | `.cargo\bin` is strictly preserved |
| 3 | Python Package Cache | `%LOCALAPPDATA%\pip\cache`, `uv` | Clears cached wheels and package archives |
| 4 | General / AI Cache | `%USERPROFILE%\.cache` | Clears `torch`, `huggingface`, `puppeteer`, and tool caches |
| 5 | User Temp Files | `%LOCALAPPDATA%\Temp` | Clears `scoped_dir*` and stray temporary folders/files; locked files and NTFS reparse points are skipped; undeletable entries can be scheduled via the reboot button |
| 6 | Topaz Video Preview & Thumbnail Cache | `Documents\Topaz Video Projects\*\previews`, `thumbnails` | `project.tvai` is preserved |
| 7 | Ollama Updater Leftovers | `%LOCALAPPDATA%\Ollama\updates_v2`, `updates` | Downloaded models under `~\.ollama` are preserved |
| 8 | DriverUpdater Download Cache | `%LOCALAPPDATA%\DriverUpdater\Downloads` | Locked files are skipped |
| 9 | AppData Dev / Build / Updater Caches | `%LOCALAPPDATA%\npm-cache`, `puccinialin`, `ort.pyke.io`, `zwork-updater` | Locked files are skipped |
| 10 | Playwright Browser Binaries | `%LOCALAPPDATA%\ms-playwright` | Locked files are skipped |
| 11 | Old Unused DriverStore Drivers | `C:\Windows\INF\oem*.inf` → DriverStore | Active `Control\Class` drivers are protected; `pnputil /delete-driver` runs without `/force` |
| 12 | Orphaned Windows Installers | `C:\Windows\Installer\*.msi`, `*.msp` | Direct 64-bit Registry `LocalPackage` cross-check across all user SIDs protects active packages |
| 13 | Windows WinSxS Store | `C:\Windows\WinSxS` | Runs `dism.exe /Online /Cleanup-Image /StartComponentCleanup /ResetBase` silently with live `%` streaming |

## Delete user temp files at next reboot

- The button runs only the **User Temp** target (`%LOCALAPPDATA%\Temp`) and displays how many entries were scheduled next to the button (`Scheduled for deletion at next normal boot: N items (X GB)`).
- Files that cannot be deleted immediately and directories that stay non-empty are written to `PendingFileRenameOperations` (REG_MULTI_SZ) directly, because `MoveFileExW(..., MOVEFILE_DELAY_UNTIL_REBOOT)` fails with access denied for files blocked by a security filter.
- When the cleanup finishes with at least one scheduled entry, DiskOptimizer starts `shutdown.exe /r /t 0 /f`; on the next normal boot the Session Manager removes the registered files and directories.
- The regular **Scan** and **Run Cleanup** flows never schedule a restart.

## `settings.txt` Additions

```text
Cleanup_DriverStore=True
Cleanup_Topaz=True
Cleanup_OllamaUpd=True
Cleanup_DrvUpdDl=True
Cleanup_DevLocal=True
Cleanup_Playwright=True
```

Stored alongside the existing `Cleanup_Glary`, `Cleanup_Cargo`, `Cleanup_Python`, `Cleanup_Cache`, `Cleanup_Installer`, `Cleanup_WinSxS`, and `Cleanup_Temp` keys.

## Installation

1. Download `DiskOptimizer.exe` from this release (or build from source via `build.bat`).
2. Place it in any writable directory; `settings.txt` is created next to the executable.
3. Launch `DiskOptimizer.exe` and accept the UAC administrator prompt.

## Changelog

See [md/changelog.md](https://github.com/ussoewwin/Windows-Disk-Optimizer/blob/main/md/changelog.md) for the full version history.
