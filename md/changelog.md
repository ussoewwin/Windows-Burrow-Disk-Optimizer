# Changelog

## Version 1.0.9

- **Delete Arbitrary Folder or File at Next Reboot**: Added a path field with **Select folder** / **Select file** native pickers and a **Delete at reboot** button (localized in all six languages) below the System Cleanup target list. The chosen path is queued directly in `PendingFileRenameOperations` without immediate deletion, and BurrowDiskOptimizer restarts Windows so the Session Manager removes it during the next boot.
- See [Release Notes v1.0.9](https://github.com/ussoewwin/Windows-Burrow-Disk-Optimizer/releases/tag/v1.0.9) for details.

## Version 1.0.8

- **Six New Cleanup Targets (13 in Total)**: Expanded the **System Cleanup** tab from 7 to 13 targets with a scrollable list: Topaz Video preview & thumbnail caches (`project.tvai` preserved), Ollama updater leftovers (`updates_v2` / `updates`), DriverUpdater download cache (`DriverUpdater\Downloads`), AppData dev / build / updater caches (`npm-cache`, `puccinialin`, `ort.pyke.io`, `zwork-updater`), Playwright browser binaries (`ms-playwright`), and old unused DriverStore driver packages (active `Control\Class` drivers protected; removed with `pnputil /delete-driver`, never `/force`).
- **Rust `target\` Build Cache Discovery**: The Rust Cargo target now also removes `target\` build directories found under `~/GitHub`, `~/source/repos`, `~/projects`, and `~/dev` (`.cargo\bin` remains protected).
- **Delete Blocked User Temp Files at Next Boot**: User Temp files that cannot be deleted now (blocked by a security filter) are registered in `PendingFileRenameOperations` and deleted by the Session Manager during the next normal boot. A new **Delete user temp files at next reboot** button (label localized in all six languages) runs the User Temp cleanup, registers the remaining entries, and restarts Windows automatically.
- **UI, Settings & Localization**: Added the six cleanup checkboxes (`Cleanup_DriverStore`, `Cleanup_Topaz`, `Cleanup_OllamaUpd`, `Cleanup_DrvUpdDl`, `Cleanup_DevLocal`, `Cleanup_Playwright`) to `settings.txt`, protected-count display on the DriverStore and Installer rows, truncated row labels, and new strings in all six languages. Updated `README.md` and `png/06_systemcleanup.png`.
- See [Release Notes v1.0.8](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.8) for details.

## Version 1.0.7

- **User Temp Cleanup Target (`%LOCALAPPDATA%\Temp`)**: Added a seventh target to the **System Cleanup** tab covering `%LOCALAPPDATA%\Temp` (including sandboxed browser `scoped_dir*` profile folders and leftover temporary directories/files). Running with administrator elevation allows direct removal of protected `scoped_dir*` directories while safely skipping NTFS reparse points and files locked by active processes.
- **UI & Settings Persistence**: Expanded the System Cleanup card to 7 rows, included `User Temp` in the reclaimable space summary, and persisted `Cleanup_Temp` in `settings.txt`.
- **Six-Language Localization**: Added `CleanItemTemp` translations across English, Japanese, Simplified Chinese, Traditional Chinese, French, and Spanish.
- See [Release Notes v1.0.7](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.7) for details.

## Version 1.0.6

- **Native Disk Health (S.M.A.R.T.) Tab**: Added a fifth navigation tab (`Disk Health (S.M.A.R.T.)`) powered by a pure Rust Win32 storage health engine (`src/smart.rs`) with zero external binaries. Supports physical drive enumeration with drive-letter mapping, health status & remaining life percentage, temperature, firmware, serial number, power-on hours/cycles, host read/write totals, localized S.M.A.R.T. attribute tables across all 6 languages (`DEC / HEX` toggle), and one-click clipboard report export.
- **PCIe Link Speed & USB-NVMe 3-Bridge Pass-Through**: Queries negotiated and maximum PCIe link speed/width (`PCIe 4.0 x4 | PCIe 4.0 x4`) via SetupAPI / CfgMgr32 (`DEVPKEY_PciDevice_*`), and adds `IOCTL_SCSI_PASS_THROUGH_DIRECT` pass-through for major USB-NVMe enclosures (**Realtek RTL9210** `0xE4`, **ASMedia ASM236x** `0xE6`, **JMicron JMS583** `0xA1`) alongside standard USB-SATA SAT (`0x85`).
- **SATA SSD Vendor-Specific S.M.A.R.T. Decoding**: Identifies major SATA SSD vendors (**Samsung**, **Crucial / Micron**, **WD / SanDisk**, **Intel / Solidigm**, **Kingston**, **Kioxia / Toshiba**, and generic Phison/SMI controllers) to decode accurate remaining life percentages and host read/write totals in GB.
- **Auto-Refresh, Tray Alert Balloons, History Graphs & AAM/APM Control**: Added background auto-refresh (`OFF / 1m / 5m / 10m`), native Win32 `Shell_NotifyIconW` (`NIF_INFO`) warning balloons for high temperature or degraded health, persistent dual Temperature/Health history graphs (`smart_history.csv`), and SATA AAM/APM control via ATA `SET FEATURES (0xEF)`.
- **RAID / Controller Pass-Through**: Added CSMI SAS/SATA RAID pass-through (`\\.\ScsiN:` `IOCTL_SCSI_MINIPORT` `CSMISAS` `CC_CSMI_SAS_GET_PHY_INFO` / `CC_CSMI_SAS_STP_PASSTHRU`) and Intel RST / VMD NVMe miniport pass-through (`IntelNvm` `NVME_PASS_THROUGH_SRB_IO_CODE`) with serial-based deduplication and enrichment.
- **Documentation**: Added `png/09_smart.png` and `png/10_smart_graph.png` screenshots and full Disk Health documentation to `README.md`.
- See [Release Notes v1.0.6](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.6) for details.

## Version 1.0.5

- **Native Disk Benchmark Tab**: Added a fourth navigation tab (`Benchmark`) powered by a pure Rust Win32 unbuffered asynchronous I/O engine (`src/bench.rs`) using `FILE_FLAG_NO_BUFFERING`, `FILE_FLAG_OVERLAPPED`, and I/O Completion Ports (IOCP) with zero external benchmark binaries.
- **Four Standard Storage Workloads**: Measures Read and Write throughput (`MB/s`, decimal `10⁶ bytes/s`) across `SEQ1M Q8T1`, `SEQ1M Q1T1`, `RND4K Q32T1`, and `RND4K Q1T1`, supporting both **Run All** and single-workload row clicks with an immediate **Stop** button and live execution log.
- **Accurate Steady-State & Peak Measurement**: Uses a 0.5-second warm-up followed by a 5-second steady-state I/O loop per pass (excluding ramp-down drain), runs all Read tests before Write tests with a 3-second cooldown in between, reports Peak (`max`) throughput across selectable passes (`1 / 3 / 5`) and test sizes (`256 MiB / 512 MiB / 1 GiB / 2 GiB`), and automatically cleans up `DiskOptimizerBench.tmp`.
- **Six-Language Localization & Documentation**: Added full Benchmark tab translations across all 6 languages and documented the feature with a screenshot (`png/08_benchmark.png`) in `README.md`.
- See [Release Notes v1.0.5](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.5) for details.

## Version 1.0.4

- **Real-Time Cleanup Progress & Live Log Streaming**: Emits deleted file counts, reclaimed MB, and incremental progress bar updates every 250 ms during large directory cleanups (such as Rust `.cargo\registry` and `~/.cache`) so the UI stays continuously responsive.
- **System Cleanup Stop / Cancel Button**: Added an `Arc<AtomicBool>` cancellation flag and transformed the **Run Cleanup** button into a red **Stop** button while running, allowing immediate safe interruption of file deletion loops, orphaned installer removal, and running `dism.exe` processes.
- **Faster Deletion & NTFS Reparse-Point Protection**: Eliminated duplicate per-file `metadata()` syscalls (clearing `readonly` only on permission errors) and added `FILE_ATTRIBUTE_REPARSE_POINT` (`0x0400`) checks in both `measure_dir` and `clean_dir_contents` to prevent recursing into NTFS junctions or mount points.
- **Clean Navigation Tab Labels**: Removed unsupported emoji prefixes from `TabDisk` and `TabBoot` across all 6 languages to eliminate missing-glyph (`□`) rendering on standard Windows fonts.
- See [Release Notes v1.0.4](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.4) for details.

## Version 1.0.3

- **Native SSD / HDD Detection**: Implemented Win32 `IOCTL_STORAGE_QUERY_PROPERTY` (`StorageDeviceSeekPenaltyProperty`) in `src/win.rs` to distinguish SSDs from rotational HDDs instead of assuming all local drives are SSDs.
- **Per-Drive Optimization Actions & Error Reporting**: Respected each drive's selected action (`TRIM`, `Defrag & Optimize`, `Free Space` via `defrag.exe /X`), decoded PowerShell / `defrag.exe` errors cleanly (including Japanese CP932/OEM), and surfaced failures in the UI status bar instead of silently ignoring them.
- **Post-Cleanup Capacity Refresh Fix**: Fixed missing colon in `refresh_capacities_async` (`"{}:\\"`) so drive usage bars refresh reliably after System Cleanup finishes.
- **Native Win32 System Tray & Startup Integration**: Added `src/tray.rs` (`Shell_NotifyIconW`) for true Windows notification-area tray residency when **Minimize to system tray when closed** is enabled, implemented `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` registration for **Run at startup**, persisted both settings in `settings.txt`, and fixed **Cancel** to properly discard unsaved edits.
- **Accessibility Map Palette & View Report Button**: Made the colorblind/accessibility checkbox interactive with a high-contrast Okabe-Ito cluster map palette (`ColorblindMap` persisted) and wired the completion **View Report** button to open the per-file details table.
- **Real NTFS Extents & Locked System File Sizes**: Implemented `FSCTL_GET_RETRIEVAL_POINTERS` (`query_file_extents`) for real fragmentation counts and starting LCNs, and `FindFirstFileW` (`file_size_locked`) so kernel-locked `pagefile.sys` / `hiberfil.sys` display real byte sizes.
- **DISM Console Encoding & All-SID Installer Protection**: Added native `MultiByteToWideChar(CP_OEMCP)` decoding for DISM progress logs on non-UTF-8 Windows locales, and expanded `Installer\UserData` scanning across all user SIDs (`S-1-5-18` and `S-1-5-21-*`) to protect per-user MSI packages.
- **Code Cleanup**: Removed legacy naming comments, replaced deprecated `egui::Id::new` with `ui.make_persistent_id`, and eliminated all compiler warnings.
- See [Release Notes v1.0.3](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.3) for details.

## Version 1.0.2

- **Network & Virtual Drive Auto-Detection**: Automatically identifies both Win32 remote drives (`DRIVE_REMOTE`) and cloud/virtual mount filesystems outside standard local Windows filesystems (`NTFS`, `FAT32`, `FAT`, `EXFAT`, `REFS` — such as `AirLiveDrive`, `RaiDrive`, `rclone`, `WinFsp`, `Dokan`) as network drives instead of SSDs, and leaves them unchecked by default.
- **`NET` Badge & Summary Counter**: Added a sky-blue `NET` media-type badge on network drive rows and a `NET` count in the top summary strip alongside `SSD` and `HDD`.
- **Boot-Time Tab Mascot Emblem**: Replaced the legacy monitor-and-gauge graphic in the Boot-Time Optimization tab with the circular rabbit mascot emblem and status-aware emerald glow ring.
- **Documentation**: Updated `README.md` to reflect the latest repository structure and features.
- See [Release Notes v1.0.2](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.2) for details.

## Version 1.0.1

- **Native System Cleanup Tab**: Added a third navigation tab (`System Cleanup`) with an asynchronous Rust cleanup engine (`src/cleanup.rs`), live size scanning, per-item checkboxes persisted to `settings.txt`, real-time execution log console, and automatic drive capacity refresh upon completion.
- **Six Built-in Deep Cleanup Targets**:
  - Glary Utilities bloated logs (`AppData\Roaming\GlarySoft\Glary Utilities\Log`)
  - Rust Cargo caches (`~/.cargo\git` and `registry`, while preserving `bin`)
  - Python package caches (`pip\cache` and `uv`)
  - General / AI caches (`~/.cache`, including `torch` and `huggingface`)
  - Orphaned Windows Installer packages (`C:\Windows\Installer\*.msi` / `*.msp`) via direct 64-bit Win32 Registry `LocalPackage` cross-checking to protect all active installations
  - Windows WinSxS component store compaction via `dism.exe /Online /Cleanup-Image /StartComponentCleanup /ResetBase` with live progress output
- **Automatic Administrator Elevation**: Embedded a Windows `requireAdministrator` application manifest via `build.rs` so storage optimization, orphaned installer cleanup, and DISM run with full privileges out of the box.
- **Six-Language Localization**: Added full translations for the System Cleanup interface across English, Japanese, Simplified Chinese, Traditional Chinese, French, and Spanish.
- See [Release Notes v1.0.1](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.1) for details.

## Version 1.0.0

- **Initial Release**: Built in Rust (`eframe` / `egui`, OpenGL) as a single standalone native Windows executable (`DiskOptimizer.exe`) with zero external runtime dependencies.
- **Original UI & Theme**: Deep Obsidian Charcoal & Emerald Teal palette, pill-style segmented navigation, all-drive horizontal workbench list with per-drive capacity bars, SSD/HDD badges, and per-drive action menus (`TRIM`, `Defrag & Optimize`, `Free Space`).
- **Multi-stage Optimization & Live Disk Map**: 62 × 15 real-time cluster map, per-file detail table, boot-time optimization options with history table, background capacity refresh, and six-language localization (`English`, `日本語`, `简体中文`, `繁體中文`, `Français`, `Español`).
- See [Release Notes v1.0.0](https://github.com/ussoewwin/Windows-Disk-Optimizer/releases/tag/v1.0.0) for details.
