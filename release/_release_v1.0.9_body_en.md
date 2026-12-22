BurrowDiskOptimizer 1.0.9 expands the **System Cleanup** tab with arbitrary folder and file deletion at the next reboot. A new path bar below the cleanup target list accepts a path or a native folder/file picker, unconditionally queues the selected path in `PendingFileRenameOperations`, and restarts Windows so the Session Manager deletes it during the next boot. Nothing is deleted immediately.

## Highlights

- **Delete Arbitrary Folder or File at Next Reboot** — Added a path field, **Select folder** and **Select file** buttons, and a **Delete at reboot** button below the System Cleanup target list. Pressing Enter in the path field also starts the operation.
- **Native Windows Pickers** — **Select folder** uses `SHBrowseForFolderW` with an edit box; **Select file** uses `GetOpenFileNameW` with an all-files filter. Both are native Windows dialogs, and the path field can also be typed or pasted directly.
- **Unconditional `PendingFileRenameOperations` Registration** — The selected file or folder is queued directly in `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\PendingFileRenameOperations` (`REG_MULTI_SZ`: `*1\??\<path>` followed by an empty destination). No attempt is made to delete the selected path immediately.
- **Folder Enumeration Order** — For a selected folder, all files are registered first, then subdirectories deepest-first, and finally the selected folder itself. This ensures the Session Manager encounters child entries before their parent directories during the next boot.
- **Immediate Restart on Success** — After the registry write succeeds, BurrowDiskOptimizer runs `shutdown.exe /r /t 0 /f`; Windows deletes the queued entries via the Session Manager during the next normal boot. A missing path is reported in the execution log and no restart occurs.
- **User Temp Mode Preserved** — The existing **Delete user temp files at next reboot** button and the thirteen cleanup targets retain their previous behavior unchanged.
- **Six-Language UI** — New labels (**Select folder**, **Select file**, **Delete at reboot**, the path hint, and dialog titles) are translated in English, Japanese (`日本語`), Simplified Chinese (`简体中文`), Traditional Chinese (`繁體中文`), French (`Français`), and Spanish (`Español`).
- **Documentation** — Updated `README.md`, refreshed `png/06_systemcleanup.png`, and added the v1.0.9 entry to `md/changelog.md`.

## Delete arbitrary folder or file at next reboot

1. Type or paste a path into the field below the System Cleanup target list, or choose it with **Select folder** / **Select file**.
2. Click **Delete at reboot** (or press Enter while the field is focused).
3. BurrowDiskOptimizer enumerates the selected path (folders recursively) and appends delete entries to `PendingFileRenameOperations`. Nothing is deleted immediately.
4. On success it launches `shutdown.exe /r /t 0 /f`. The Session Manager removes the queued files and directories during the next normal boot.

- The path field and pickers work independently of the cleanup checkboxes and do not run the normal **Run Cleanup** flow.
- A missing or unreadable path is reported as `[Skip] cannot read selected path` in the execution log; no registry entry is written and no restart occurs.
- Existing `PendingFileRenameOperations` entries are preserved when the new entries are appended.

## Installation

1. Download `BurrowDiskOptimizer.exe` from this release (or build from source via `build.bat`).
2. Place it in any writable directory; `settings.txt` is created next to the executable.
3. Launch `BurrowDiskOptimizer.exe` and accept the UAC administrator prompt.

## Changelog

See [md/changelog.md](https://github.com/ussoewwin/Windows-Burrow-Disk-Optimizer/blob/main/md/changelog.md) for the full version history.
