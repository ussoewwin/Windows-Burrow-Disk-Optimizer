// Native Rust Deep System Cleanup engine:
// 1. Glary Utilities bloated logs
// 2. Rust Cargo caches (git / registry, preserving bin)
// 3. Python package caches (pip / uv)
// 4. General / AI caches (~/.cache)
// 5. Orphaned Windows Installer MSI/MSP files (0.1s direct Registry LocalPackage cross-check)
// 6. Windows WinSxS component store cleanup via DISM
// 7. User Temp files (%LOCALAPPDATA%\Temp, scoped_dir*, etc.)
// 8. Old unused DriverStore drivers (safe pnputil /delete-driver without /force)
// 9. Topaz Video preview & thumbnail caches (project.tvai preserved)
// 10. Ollama updater leftovers (AppData\Local\Ollama\updates_v2 / updates)
// 11. DriverUpdater download cache (AppData\Local\DriverUpdater\Downloads)
// 12. AppData Dev/Build/Updater caches (npm-cache / puccinialin / ort.pyke.io / zwork-updater)
// 13. Playwright browser binaries (AppData\Local\ms-playwright)

use std::collections::HashSet;
use std::ffi::OsString;
use std::io::Read;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, KEY_WOW64_64KEY, REG_EXPAND_SZ, REG_MULTI_SZ,
    REG_SZ,
};

#[link(name = "setupapi")]
extern "system" {
    fn SetupGetInfDriverStoreLocationW(
        FileName: *const u16,
        AlternatePlatformInfo: *const std::ffi::c_void,
        LocaleName: *const u16,
        ReturnBuffer: *mut u16,
        ReturnBufferSize: u32,
        RequiredSize: *mut u32,
    ) -> i32;
}

pub const CLEANUP_COUNT: usize = 13;

#[derive(Clone, Debug, Default)]
pub struct CleanupItemStats {
    pub files: usize,
    pub bytes: u64,
    pub protected: usize,
}

#[derive(Clone, Debug)]
pub enum CleanupEvent {
    Log(String),
    Progress(f32),
    ItemDone {
        idx: usize,
        deleted_files: usize,
        freed_bytes: u64,
    },
    Finished {
        total_files: usize,
        total_bytes: u64,
        scheduled_files: usize,
        scheduled_bytes: u64,
    },
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn from_wide_slice(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    OsString::from_wide(&buf[..end]).to_string_lossy().to_string()
}

fn reg_query_string(hkey: HKEY, value_name: &str) -> Option<String> {
    let wname = wide(value_name);
    let mut reg_type: u32 = 0;
    let mut byte_len: u32 = 0;
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            wname.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS || byte_len == 0 {
        return None;
    }
    if reg_type != REG_SZ && reg_type != REG_EXPAND_SZ {
        return None;
    }
    let mut buf: Vec<u16> = vec![0u16; (byte_len as usize + 1) / 2];
    let status = unsafe {
        RegQueryValueExW(
            hkey,
            wname.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            buf.as_mut_ptr() as *mut u8,
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let s = from_wide_slice(&buf);
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Fast direct registry scan of ALL active Windows Installer LocalPackage paths
/// across every user SID under Installer\UserData (machine S-1-5-18 + all per-user S-1-5-21-*).
pub fn get_registered_installer_packages() -> HashSet<String> {
    let mut registered = HashSet::new();
    let access = KEY_READ | KEY_WOW64_64KEY;
    let user_data_root = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData";

    let mut sids: Vec<String> = Vec::new();
    let w_ud = wide(user_data_root);
    let mut h_ud: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, w_ud.as_ptr(), 0, access, &mut h_ud) }
        == ERROR_SUCCESS
    {
        let mut idx: u32 = 0;
        loop {
            let mut name_buf = [0u16; 256];
            let mut name_len = name_buf.len() as u32;
            let st = unsafe {
                RegEnumKeyExW(
                    h_ud,
                    idx,
                    name_buf.as_mut_ptr(),
                    &mut name_len,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            };
            if st != ERROR_SUCCESS {
                break;
            }
            idx += 1;
            let sid = OsString::from_wide(&name_buf[..name_len as usize])
                .to_string_lossy()
                .to_string();
            if !sid.is_empty() {
                sids.push(sid);
            }
        }
        unsafe {
            RegCloseKey(h_ud);
        }
    }
    if sids.is_empty() {
        sids.push("S-1-5-18".to_string());
    }

    for sid in sids {
        let root_paths = [
            format!(r"{}\{}\Products", user_data_root, sid),
            format!(r"{}\{}\Patches", user_data_root, sid),
        ];

        for root_sub in root_paths {
            let wroot = wide(&root_sub);
            let mut hroot: HKEY = std::ptr::null_mut();
            let st =
                unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wroot.as_ptr(), 0, access, &mut hroot) };
            if st != ERROR_SUCCESS {
                continue;
            }

            let mut idx: u32 = 0;
            loop {
                let mut name_buf = [0u16; 256];
                let mut name_len = name_buf.len() as u32;
                let st = unsafe {
                    RegEnumKeyExW(
                        hroot,
                        idx,
                        name_buf.as_mut_ptr(),
                        &mut name_len,
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                        std::ptr::null_mut(),
                    )
                };
                if st != ERROR_SUCCESS {
                    break;
                }
                idx += 1;

                let sub_name = OsString::from_wide(&name_buf[..name_len as usize])
                    .to_string_lossy()
                    .to_string();

                // 1. Products\*\InstallProperties -> LocalPackage
                let prop_sub = format!(r"{}\{}\InstallProperties", root_sub, sub_name);
                let wprop = wide(&prop_sub);
                let mut hprop: HKEY = std::ptr::null_mut();
                if unsafe {
                    RegOpenKeyExW(HKEY_LOCAL_MACHINE, wprop.as_ptr(), 0, access, &mut hprop)
                } == ERROR_SUCCESS
                {
                    if let Some(val) = reg_query_string(hprop, "LocalPackage") {
                        registered.insert(normalize_win_path(&val));
                    }
                    unsafe {
                        RegCloseKey(hprop);
                    }
                }

                // 2. Patches\* -> LocalPackage
                let patch_sub = format!(r"{}\{}", root_sub, sub_name);
                let wpatch = wide(&patch_sub);
                let mut hpatch: HKEY = std::ptr::null_mut();
                if unsafe {
                    RegOpenKeyExW(HKEY_LOCAL_MACHINE, wpatch.as_ptr(), 0, access, &mut hpatch)
                } == ERROR_SUCCESS
                {
                    if let Some(val) = reg_query_string(hpatch, "LocalPackage") {
                        registered.insert(normalize_win_path(&val));
                    }
                    unsafe {
                        RegCloseKey(hpatch);
                    }
                }
            }

            unsafe {
                RegCloseKey(hroot);
            }
        }
    }

    registered
}

pub(crate) fn decode_console_bytes(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return String::new();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_OEMCP};
    let len = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        )
    };
    if len <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut wbuf = vec![0u16; len as usize];
    let written = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            bytes.len() as i32,
            wbuf.as_mut_ptr(),
            len,
        )
    };
    if written > 0 {
        OsString::from_wide(&wbuf[..written as usize])
            .to_string_lossy()
            .into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn normalize_win_path(p: &str) -> String {
    p.trim().replace('/', "\\").to_lowercase()
}

fn user_home() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Users\Public"))
}

fn appdata_roaming() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| user_home().join("AppData").join("Roaming"))
}

fn appdata_local() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| user_home().join("AppData").join("Local"))
}

fn is_real_dir(path: &Path) -> bool {
    if let Ok(md) = std::fs::symlink_metadata(path) {
        md.is_dir() && (md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) == 0
    } else {
        false
    }
}

fn find_rust_target_dirs(home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let roots = [
        home.join("GitHub"),
        home.join("source").join("repos"),
        home.join("projects"),
        home.join("dev"),
    ];
    for root in roots {
        if !is_real_dir(&root) {
            continue;
        }
        let Ok(rd) = std::fs::read_dir(&root) else {
            continue;
        };
        for entry in rd.flatten() {
            let l1 = entry.path();
            if !is_real_dir(&l1) {
                continue;
            }
            let name1 = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if matches!(name1.as_str(), ".git" | "node_modules" | "target") {
                continue;
            }
            if l1.join("Cargo.toml").is_file() {
                let tgt = l1.join("target");
                if is_real_dir(&tgt) {
                    out.push(tgt);
                }
                continue;
            }
            if let Ok(rd2) = std::fs::read_dir(&l1) {
                for entry2 in rd2.flatten() {
                    let l2 = entry2.path();
                    if !is_real_dir(&l2) {
                        continue;
                    }
                    let name2 = entry2.file_name().to_string_lossy().to_ascii_lowercase();
                    if matches!(name2.as_str(), ".git" | "node_modules" | "target") {
                        continue;
                    }
                    if l2.join("Cargo.toml").is_file() {
                        let tgt = l2.join("target");
                        if is_real_dir(&tgt) {
                            out.push(tgt);
                        }
                    }
                }
            }
        }
    }
    out
}

fn find_topaz_video_cache_dirs(home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let projects_root = home.join("Documents").join("Topaz Video Projects");
    if !is_real_dir(&projects_root) {
        return out;
    }
    if let Ok(rd) = std::fs::read_dir(&projects_root) {
        for entry in rd.flatten() {
            let proj = entry.path();
            if !is_real_dir(&proj) {
                continue;
            }
            for sub in ["previews", "thumbnails"] {
                let cache_dir = proj.join(sub);
                if is_real_dir(&cache_dir) {
                    out.push(cache_dir);
                }
            }
        }
    }
    out
}

fn dir_targets_for(idx: usize) -> Vec<PathBuf> {
    let home = user_home();
    match idx {
        0 => vec![appdata_roaming()
            .join("GlarySoft")
            .join("Glary Utilities")
            .join("Log")],
        1 => {
            let mut v = vec![
                home.join(".cargo").join("git"),
                home.join(".cargo").join("registry"),
            ];
            v.extend(find_rust_target_dirs(&home));
            v
        }
        2 => vec![
            appdata_local().join("pip").join("cache"),
            appdata_local().join("uv"),
        ],
        3 => vec![home.join(".cache")],
        6 => vec![appdata_local().join("Temp")],
        8 => find_topaz_video_cache_dirs(&home),
        9 => vec![
            appdata_local().join("Ollama").join("updates_v2"),
            appdata_local().join("Ollama").join("updates"),
        ],
        10 => vec![appdata_local().join("DriverUpdater").join("Downloads")],
        11 => vec![
            appdata_local().join("npm-cache"),
            appdata_local().join("puccinialin"),
            appdata_local().join("ort.pyke.io"),
            appdata_local().join("zwork-updater"),
        ],
        12 => vec![appdata_local().join("ms-playwright")],
        _ => Vec::new(),
    }
}

fn measure_dir(path: &Path) -> (usize, u64) {
    if !path.exists() {
        return (0, 0);
    }
    let mut files = 0usize;
    let mut bytes = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                if let Ok(ft) = entry.file_type() {
                    if ft.is_symlink() {
                        continue;
                    }
                    if ft.is_dir() {
                        // Skip NTFS junctions / reparse points to avoid escaping or infinite loops
                        if let Ok(md) = std::fs::symlink_metadata(entry.path()) {
                            if (md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                                continue;
                            }
                        }
                        stack.push(entry.path());
                    } else if ft.is_file() {
                        files += 1;
                        if let Ok(md) = entry.metadata() {
                            bytes = bytes.saturating_add(md.len());
                        }
                    }
                }
            }
        }
    }
    (files, bytes)
}

fn scan_orphaned_installers() -> (CleanupItemStats, Vec<(PathBuf, u64)>) {
    let registered = get_registered_installer_packages();
    let mut stats = CleanupItemStats {
        files: 0,
        bytes: 0,
        protected: registered.len(),
    };
    let mut orphans = Vec::new();
    let dir = Path::new(r"C:\Windows\Installer");
    if let Ok(rd) = std::fs::read_dir(dir) {
        for entry in rd.flatten() {
            let path = entry.path();
            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|s| s.to_ascii_lowercase());
            if !matches!(ext.as_deref(), Some("msi") | Some("msp")) {
                continue;
            }
            let norm = normalize_win_path(&path.to_string_lossy());
            if registered.contains(&norm) {
                continue;
            }
            if let Ok(md) = entry.metadata() {
                if md.is_file() {
                    let sz = md.len();
                    stats.files += 1;
                    stats.bytes = stats.bytes.saturating_add(sz);
                    orphans.push((path, sz));
                }
            }
        }
    }
    orphans.sort_by(|a, b| b.1.cmp(&a.1));
    (stats, orphans)
}

fn get_active_driver_infs() -> HashSet<String> {
    let mut active = HashSet::new();
    let cls_root = r"SYSTEM\CurrentControlSet\Control\Class";
    let wroot = wide(cls_root);
    let access = KEY_READ | KEY_WOW64_64KEY;
    let mut hroot: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wroot.as_ptr(), 0, access, &mut hroot) }
        != ERROR_SUCCESS
    {
        return active;
    }

    let mut gi: u32 = 0;
    loop {
        let mut gbuf = [0u16; 256];
        let mut glen = gbuf.len() as u32;
        if unsafe {
            RegEnumKeyExW(
                hroot,
                gi,
                gbuf.as_mut_ptr(),
                &mut glen,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        } != ERROR_SUCCESS
        {
            break;
        }
        gi += 1;
        let guid = OsString::from_wide(&gbuf[..glen as usize])
            .to_string_lossy()
            .to_string();
        let guid_path = format!(r"{}\{}", cls_root, guid);
        let wguid = wide(&guid_path);
        let mut hguid: HKEY = std::ptr::null_mut();
        if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, wguid.as_ptr(), 0, access, &mut hguid) }
            != ERROR_SUCCESS
        {
            continue;
        }

        let mut ii: u32 = 0;
        loop {
            let mut ibuf = [0u16; 256];
            let mut ilen = ibuf.len() as u32;
            if unsafe {
                RegEnumKeyExW(
                    hguid,
                    ii,
                    ibuf.as_mut_ptr(),
                    &mut ilen,
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                    std::ptr::null_mut(),
                )
            } != ERROR_SUCCESS
            {
                break;
            }
            ii += 1;
            let inst = OsString::from_wide(&ibuf[..ilen as usize])
                .to_string_lossy()
                .to_string();
            let inst_path = format!(r"{}\{}", guid_path, inst);
            let winst = wide(&inst_path);
            let mut hinst: HKEY = std::ptr::null_mut();
            if unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, winst.as_ptr(), 0, access, &mut hinst) }
                == ERROR_SUCCESS
            {
                if let Some(val) = reg_query_string(hinst, "InfPath") {
                    let low = val.trim().to_ascii_lowercase();
                    if low.starts_with("oem") && low.ends_with(".inf") {
                        active.insert(low);
                    }
                }
                unsafe {
                    RegCloseKey(hinst);
                }
            }
        }
        unsafe {
            RegCloseKey(hguid);
        }
    }

    unsafe {
        RegCloseKey(hroot);
    }
    active
}

fn get_driver_store_dir(oem_inf: &str) -> Option<PathBuf> {
    let wpath = wide(&format!(r"C:\Windows\INF\{}", oem_inf));
    let mut buf = [0u16; 520];
    let mut req: u32 = 0;
    let ok = unsafe {
        SetupGetInfDriverStoreLocationW(
            wpath.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            buf.as_mut_ptr(),
            buf.len() as u32,
            &mut req,
        )
    };
    if ok == 0 {
        return None;
    }
    let full = from_wide_slice(&buf);
    Path::new(&full).parent().map(Path::to_path_buf)
}

fn scan_unused_driver_store() -> (CleanupItemStats, Vec<(String, PathBuf, u64)>) {
    let active = get_active_driver_infs();
    let mut unused = Vec::new();
    let mut total_bytes = 0u64;
    if let Ok(rd) = std::fs::read_dir(r"C:\Windows\INF") {
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !(name.starts_with("oem") && name.ends_with(".inf")) {
                continue;
            }
            if active.contains(&name) {
                continue;
            }
            if let Ok(ft) = entry.file_type() {
                if !ft.is_file() {
                    continue;
                }
            }
            if let Some(store_dir) = get_driver_store_dir(&name) {
                let (_, bytes) = measure_dir(&store_dir);
                total_bytes = total_bytes.saturating_add(bytes);
                unused.push((name, store_dir, bytes));
            }
        }
    }
    unused.sort_by(|a, b| b.2.cmp(&a.2));
    (
        CleanupItemStats {
            files: unused.len(),
            bytes: total_bytes,
            protected: active.len(),
        },
        unused,
    )
}

/// Scan all cleanup categories on a background thread.
pub fn scan_async() -> Receiver<Vec<CleanupItemStats>> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut out = vec![CleanupItemStats::default(); CLEANUP_COUNT];
        for idx in [0usize, 1, 2, 3, 6, 8, 9, 10, 11, 12] {
            let mut f_sum = 0usize;
            let mut b_sum = 0u64;
            for p in dir_targets_for(idx) {
                let (f, b) = measure_dir(&p);
                f_sum += f;
                b_sum = b_sum.saturating_add(b);
            }
            out[idx] = CleanupItemStats {
                files: f_sum,
                bytes: b_sum,
                protected: 0,
            };
        }
        let (inst_stats, _) = scan_orphaned_installers();
        out[4] = inst_stats;

        // WinSxS: DISM managed store (do not enumerate 28k subdirs just for preview)
        let winsxs = Path::new(r"C:\Windows\WinSxS");
        let count = std::fs::read_dir(winsxs)
            .map(|rd| rd.count())
            .unwrap_or(0);
        out[5] = CleanupItemStats {
            files: count,
            bytes: 0,
            protected: 0,
        };

        let (drv_stats, _) = scan_unused_driver_store();
        out[7] = drv_stats;

        let _ = tx.send(out);
    });
    rx
}

const SESSION_MANAGER_SUBKEY: &str = "SYSTEM\\CurrentControlSet\\Control\\Session Manager";
const PENDING_RENAME_VALUE: &str = "PendingFileRenameOperations";
/// Windows 11 stores delayed operations as `*1\??\<ntpath>` for both source and destination.
const PENDING_DELETE_PREFIX: &str = "*1\\??\\";

/// Append delete entries to
/// `HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\PendingFileRenameOperations`.
///
/// `MoveFileExW(..., MOVEFILE_DELAY_UNTIL_REBOOT)` checks the source file when it is called and
/// fails with ERROR_ACCESS_DENIED for files blocked by a filter (ESET browser-data protection).
/// Writing the registry value directly skips that check; the Session Manager (`smss.exe`)
/// performs the delete during the next normal boot. Each entry is a source string followed by
/// an empty destination string, the same layout `MoveFileExW` writes (measured on this build).
/// Returns true when the value was written (requires an elevated process; BurrowDiskOptimizer runs elevated).
fn append_pending_delete_entries(paths: &[PathBuf]) -> bool {
    if paths.is_empty() {
        return false;
    }
    let mut hkey: HKEY = std::ptr::null_mut();
    let subkey = wide(SESSION_MANAGER_SUBKEY);
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            0,
            KEY_READ | KEY_SET_VALUE | KEY_WOW64_64KEY,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return false;
    }

    let name = wide(PENDING_RENAME_VALUE);
    let mut data: Vec<u16> = Vec::new();
    let mut ok = true;
    let mut reg_type: u32 = 0;
    let mut byte_len: u32 = 0;
    let probe = unsafe {
        RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if probe == ERROR_SUCCESS {
        if reg_type == REG_MULTI_SZ && byte_len >= 2 {
            data.resize(byte_len as usize / 2, 0);
            let read = unsafe {
                RegQueryValueExW(
                    hkey,
                    name.as_ptr(),
                    std::ptr::null_mut(),
                    &mut reg_type,
                    data.as_mut_ptr() as *mut u8,
                    &mut byte_len,
                )
            };
            if read != ERROR_SUCCESS {
                ok = false;
            } else {
                data.truncate(byte_len as usize / 2);
            }
        } else if reg_type != REG_MULTI_SZ || byte_len != 0 {
            ok = false;
        }
    } else if probe != ERROR_FILE_NOT_FOUND {
        ok = false;
    }

    if ok {
        // Drop the list terminator, append (source, empty destination) pairs, re-add it.
        if data.last() == Some(&0) {
            data.pop();
        }
        for path in paths {
            data.extend(PENDING_DELETE_PREFIX.encode_utf16());
            data.extend(path.as_os_str().encode_wide());
            data.push(0); // end of source
            data.push(0); // empty destination = delete
        }
        data.push(0); // list terminator
        let written = unsafe {
            RegSetValueExW(
                hkey,
                name.as_ptr(),
                0,
                REG_MULTI_SZ,
                data.as_ptr() as *const u8,
                (data.len() * 2) as u32,
            )
        };
        ok = written == ERROR_SUCCESS;
    }

    unsafe {
        RegCloseKey(hkey);
    }
    ok
}

fn clean_dir_contents(
    path: &Path,
    label: &str,
    cancel: &Arc<AtomicBool>,
    tx: &Sender<CleanupEvent>,
    base_prog: f32,
    step_span: f32,
    schedule_reboot: bool,
) -> (usize, u64, usize, u64) {
    if !path.exists() || cancel.load(Ordering::Relaxed) {
        return (0, 0, 0, 0);
    }
    let mut dirs_post: Vec<PathBuf> = Vec::new();
    let mut stack = vec![path.to_path_buf()];
    let mut deleted = 0usize;
    let mut freed = 0u64;
    let mut last_emit = Instant::now();
    let mut pulse = 0.05f32;
    let mut failed_files: Vec<(PathBuf, u64)> = Vec::new();
    let mut failed_dirs: Vec<PathBuf> = Vec::new();
    let mut scheduled_files = 0usize;
    let mut scheduled_bytes = 0u64;

    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let p = entry.path();
                if let Ok(ft) = entry.file_type() {
                    if ft.is_symlink() {
                        if std::fs::remove_file(&p).is_ok() || std::fs::remove_dir(&p).is_ok() {
                            deleted += 1;
                        }
                        continue;
                    }
                    if ft.is_dir() {
                        // Never recurse into NTFS junctions / mount points
                        if let Ok(md) = std::fs::symlink_metadata(&p) {
                            if (md.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
                                let _ = std::fs::remove_dir(&p);
                                continue;
                            }
                        }
                        dirs_post.push(p.clone());
                        stack.push(p);
                    } else if ft.is_file() {
                        let sz = entry.metadata().map(|m| m.len()).unwrap_or(0);
                        let mut removed = std::fs::remove_file(&p).is_ok();
                        if !removed {
                            // Retry once after clearing read-only attribute only when needed
                            if let Ok(mut perms) = std::fs::metadata(&p).map(|m| m.permissions()) {
                                if perms.readonly() {
                                    perms.set_readonly(false);
                                    let _ = std::fs::set_permissions(&p, perms);
                                    removed = std::fs::remove_file(&p).is_ok();
                                }
                            }
                        }
                        if removed {
                            deleted += 1;
                            freed = freed.saturating_add(sz);
                        } else if schedule_reboot {
                            failed_files.push((p.clone(), sz));
                        }
                    }
                }

                if last_emit.elapsed() >= Duration::from_millis(250) {
                    last_emit = Instant::now();
                    pulse = (pulse + 0.06).min(0.92);
                    let _ = tx.send(CleanupEvent::Progress(base_prog + step_span * pulse));
                    let _ = tx.send(CleanupEvent::Log(format!(
                        "  ... {}: {} files removed ({:.1} MB)",
                        label,
                        deleted,
                        freed as f64 / (1024.0 * 1024.0)
                    )));
                }
            }
        }
    }

    // Remove empty directories deepest-first (keep root `path` itself)
    if !cancel.load(Ordering::Relaxed) {
        dirs_post.sort_by(|a, b| b.as_os_str().len().cmp(&a.as_os_str().len()));
        for d in dirs_post {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if std::fs::remove_dir(&d).is_err() && schedule_reboot {
                failed_dirs.push(d);
            }
        }
    }

    // Anything that could not be removed now (for the User Temp target: files blocked by a
    // security filter such as ESET browser-data protection) is handed to Windows for removal
    // at the next normal boot. Files are registered first, then directories deepest-first,
    // so each directory is empty by the time the Session Manager reaches it.
    if schedule_reboot
        && !cancel.load(Ordering::Relaxed)
        && (!failed_files.is_empty() || !failed_dirs.is_empty())
    {
        let mut pending: Vec<PathBuf> = Vec::with_capacity(failed_files.len() + failed_dirs.len());
        for (p, _) in &failed_files {
            pending.push(p.clone());
        }
        for d in &failed_dirs {
            pending.push(d.clone());
        }
        if append_pending_delete_entries(&pending) {
            scheduled_files = pending.len();
            for (_, sz) in &failed_files {
                scheduled_bytes = scheduled_bytes.saturating_add(*sz);
            }
        } else {
            let _ = tx.send(CleanupEvent::Log(
                "  [Warn] could not register pending deletes (PendingFileRenameOperations)".to_string(),
            ));
        }
    }

    (deleted, freed, scheduled_files, scheduled_bytes)
}

/// Run selected cleanup items sequentially on a background thread with live progress and cancellation.
pub fn run_cleanup_async(
    enabled: [bool; CLEANUP_COUNT],
    cancel: Arc<AtomicBool>,
) -> Receiver<CleanupEvent> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let active_total = enabled.iter().filter(|&&b| b).count().max(1) as f32;
        let step_span = 1.0 / active_total;
        let mut step_done = 0.0f32;
        let mut grand_files = 0usize;
        let mut grand_bytes = 0u64;
        let mut grand_sched_files = 0usize;
        let mut grand_sched_bytes = 0u64;

        let labels = [
            "Glary Utilities Logs",
            "Rust Cargo & target Build Cache",
            "Python Package Cache (pip / uv)",
            "General / AI Cache (~/.cache)",
            "Orphaned Windows Installers (MSI/MSP)",
            "Windows WinSxS Component Store (DISM)",
            "User Temp Files (Temp / scoped_dir*)",
            "Old Unused Drivers (DriverStore)",
            "Topaz Video Preview & Thumbnail Cache",
            "Ollama Updater Cache",
            "DriverUpdater Download Cache",
            "AppData Dev/Build/Updater Cache (npm / puccinialin / ort / zwork)",
            "Playwright Browser Binaries (ms-playwright)",
        ];

        for idx in [0usize, 1, 2, 3, 6, 8, 9, 10, 11, 12] {
            if !enabled[idx] || cancel.load(Ordering::Relaxed) {
                continue;
            }
            let base_prog = step_done / active_total;
            let _ = tx.send(CleanupEvent::Progress((base_prog + 0.01).min(0.99)));
            let _ = tx.send(CleanupEvent::Log(format!("Cleaning {}...", labels[idx])));
            let mut del_f = 0usize;
            let mut del_b = 0u64;
            let mut sched_f = 0usize;
            let mut sched_b = 0u64;
            // Only the User Temp target (6) hands still-blocked entries to the next normal boot.
            let schedule_reboot = idx == 6;
            for p in dir_targets_for(idx) {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let (f, b, sf, sb) = clean_dir_contents(&p, labels[idx], &cancel, &tx, base_prog, step_span, schedule_reboot);
                del_f += f;
                del_b = del_b.saturating_add(b);
                sched_f += sf;
                sched_b = sched_b.saturating_add(sb);
            }
            grand_files += del_f;
            grand_bytes = grand_bytes.saturating_add(del_b);
            grand_sched_files += sched_f;
            grand_sched_bytes = grand_sched_bytes.saturating_add(sched_b);
            step_done += 1.0;
            let _ = tx.send(CleanupEvent::Log(format!(
                "  -> {}: {} files removed ({:.2} GB freed)",
                labels[idx],
                del_f,
                del_b as f64 / (1024.0 * 1024.0 * 1024.0)
            )));
            if sched_f > 0 {
                let _ = tx.send(CleanupEvent::Log(format!(
                    "  -> {}: {} items could not be deleted now; scheduled for deletion at the next normal boot",
                    labels[idx], sched_f
                )));
            }
            let _ = tx.send(CleanupEvent::ItemDone {
                idx,
                deleted_files: del_f,
                freed_bytes: del_b,
            });
            let _ = tx.send(CleanupEvent::Progress(step_done / active_total));
        }

        // 4: Orphaned Windows Installer MSI/MSP
        if enabled[4] && !cancel.load(Ordering::Relaxed) {
            let _ = tx.send(CleanupEvent::Log(format!("Checking {}...", labels[4])));
            let (stats, orphans) = scan_orphaned_installers();
            let _ = tx.send(CleanupEvent::Log(format!(
                "  -> Protected active packages: {} | Orphaned found: {}",
                stats.protected,
                orphans.len()
            )));
            let mut del_f = 0usize;
            let mut del_b = 0u64;
            let mut failed = 0usize;
            for (path, sz) in orphans {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if let Ok(mut perms) = std::fs::metadata(&path).map(|m| m.permissions()) {
                    if perms.readonly() {
                        perms.set_readonly(false);
                        let _ = std::fs::set_permissions(&path, perms);
                    }
                }
                match std::fs::remove_file(&path) {
                    Ok(()) => {
                        del_f += 1;
                        del_b = del_b.saturating_add(sz);
                        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                            let _ = tx.send(CleanupEvent::Log(format!(
                                "  [{:03}] Removed {} ({:.1} MB)",
                                del_f,
                                name,
                                sz as f64 / (1024.0 * 1024.0)
                            )));
                        }
                    }
                    Err(e) => {
                        failed += 1;
                        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                            let _ = tx.send(CleanupEvent::Log(format!(
                                "  [Skip] {}: {}",
                                name, e
                            )));
                        }
                    }
                }
            }
            grand_files += del_f;
            grand_bytes = grand_bytes.saturating_add(del_b);
            step_done += 1.0;
            let _ = tx.send(CleanupEvent::Log(format!(
                "  -> Orphaned Installers: {} removed ({:.2} GB freed, {} skipped)",
                del_f,
                del_b as f64 / (1024.0 * 1024.0 * 1024.0),
                failed
            )));
            let _ = tx.send(CleanupEvent::ItemDone {
                idx: 4,
                deleted_files: del_f,
                freed_bytes: del_b,
            });
            let _ = tx.send(CleanupEvent::Progress(step_done / active_total));
        }

        // 7: Old Unused DriverStore drivers via safe pnputil (NEVER pass /force)
        if enabled[7] && !cancel.load(Ordering::Relaxed) {
            let base_prog = step_done / active_total;
            let _ = tx.send(CleanupEvent::Log(format!("Checking {}...", labels[7])));
            let (stats, unused) = scan_unused_driver_store();
            let _ = tx.send(CleanupEvent::Log(format!(
                "  -> Protected active drivers: {} | Unused candidates: {}",
                stats.protected,
                unused.len()
            )));
            let total_cand = unused.len().max(1) as f32;
            let mut del_f = 0usize;
            let mut del_b = 0u64;
            let mut skipped = 0usize;
            for (i, (oem_name, store_dir, sz)) in unused.into_iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let pkg_name = store_dir
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("");
                let res = Command::new(r"C:\Windows\System32\pnputil.exe")
                    .args(["/delete-driver", &oem_name])
                    .creation_flags(0x08000000) // CREATE_NO_WINDOW
                    .output();
                match res {
                    Ok(out) if out.status.success() => {
                        del_f += 1;
                        del_b = del_b.saturating_add(sz);
                        let _ = tx.send(CleanupEvent::Log(format!(
                            "  [{:03}] Removed {} ({:.1} MB) [{}]",
                            del_f,
                            oem_name,
                            sz as f64 / (1024.0 * 1024.0),
                            pkg_name
                        )));
                    }
                    _ => {
                        skipped += 1;
                        let _ = tx.send(CleanupEvent::Log(format!(
                            "  [Skip] {} (in use or protected by Windows)",
                            oem_name
                        )));
                    }
                }
                let _ = tx.send(CleanupEvent::Progress(
                    base_prog + step_span * ((i + 1) as f32 / total_cand),
                ));
            }
            grand_files += del_f;
            grand_bytes = grand_bytes.saturating_add(del_b);
            step_done += 1.0;
            let _ = tx.send(CleanupEvent::Log(format!(
                "  -> Old Unused Drivers: {} removed ({:.2} GB freed, {} skipped)",
                del_f,
                del_b as f64 / (1024.0 * 1024.0 * 1024.0),
                skipped
            )));
            let _ = tx.send(CleanupEvent::ItemDone {
                idx: 7,
                deleted_files: del_f,
                freed_bytes: del_b,
            });
            let _ = tx.send(CleanupEvent::Progress(step_done / active_total));
        }

        // 5: WinSxS DISM cleanup
        if enabled[5] && !cancel.load(Ordering::Relaxed) {
            let _ = tx.send(CleanupEvent::Log(
                "Running DISM /Online /Cleanup-Image /StartComponentCleanup /ResetBase..."
                    .to_string(),
            ));
            let spawn_res = Command::new("dism.exe")
                .args([
                    "/Online",
                    "/Cleanup-Image",
                    "/StartComponentCleanup",
                    "/ResetBase",
                ])
                .creation_flags(0x08000000) // CREATE_NO_WINDOW
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();

            match spawn_res {
                Ok(mut child) => {
                    if let Some(mut out) = child.stdout.take() {
                        let mut buf = [0u8; 256];
                        let mut raw_acc: Vec<u8> = Vec::new();
                        let mut last_pct = String::new();
                        while let Ok(n) = out.read(&mut buf) {
                            if n == 0 || cancel.load(Ordering::Relaxed) {
                                break;
                            }
                            raw_acc.extend_from_slice(&buf[..n]);
                            while let Some(pos) = raw_acc.iter().position(|&b| b == b'\r' || b == b'\n') {
                                let line_bytes: Vec<u8> = raw_acc.drain(..=pos).collect();
                                let trimmed_bytes = &line_bytes[..line_bytes.len().saturating_sub(1)];
                                let line = decode_console_bytes(trimmed_bytes).trim().to_string();
                                if line.contains('%') && line != last_pct {
                                    last_pct = line.clone();
                                    let _ = tx.send(CleanupEvent::Log(format!("  [DISM] {}", line)));
                                }
                            }
                        }
                    }
                    if cancel.load(Ordering::Relaxed) {
                        let _ = child.kill();
                    }
                    let status = child.wait();
                    match status {
                        Ok(s) if s.success() => {
                            let _ = tx.send(CleanupEvent::Log(
                                "  -> DISM WinSxS cleanup completed successfully.".to_string(),
                            ));
                        }
                        Ok(s) => {
                            let _ = tx.send(CleanupEvent::Log(format!(
                                "  -> DISM exited with code: {:?}",
                                s.code()
                            )));
                        }
                        Err(e) => {
                            let _ = tx.send(CleanupEvent::Log(format!("  -> DISM wait error: {}", e)));
                        }
                    }
                }
                Err(e) => {
                    let _ = tx.send(CleanupEvent::Log(format!("  -> Failed to start DISM: {}", e)));
                }
            }
            step_done += 1.0;
            let _ = tx.send(CleanupEvent::ItemDone {
                idx: 5,
                deleted_files: 0,
                freed_bytes: 0,
            });
            let _ = tx.send(CleanupEvent::Progress(step_done / active_total));
        }

        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(CleanupEvent::Log("Cleanup cancelled by user.".to_string()));
        }

        let _ = tx.send(CleanupEvent::Finished {
            total_files: grand_files,
            total_bytes: grand_bytes,
            scheduled_files: grand_sched_files,
            scheduled_bytes: grand_sched_bytes,
        });
    });
    rx
}
// ---------------------------------------------------------------------------
// Dedicated reboot-scheduling code for the arbitrary-path feature only.
// User Temp (run_cleanup_async / clean_dir_contents / append_pending_delete_entries)
// is never routed through these functions.
// ---------------------------------------------------------------------------

/// Serialize (source, empty-destination) pairs into a valid REG_MULTI_SZ value
/// with exactly one trailing list terminator.
fn encode_custom_pending_pairs(pairs: &[(String, String)]) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    for (src, dst) in pairs {
        out.extend(src.encode_utf16());
        out.push(0);
        out.extend(dst.encode_utf16());
        out.push(0);
    }
    out.push(0);
    out
}

/// Write delete entries for PendingFileRenameOperations.
///
/// Fix vs. naive append:
/// - The existing list is walked string-by-string from the start. Stopping at the
///   first empty string (list terminator) and re-appending exactly one list terminator
///   prevents an embedded empty destination from being misread as the list end
///   (which otherwise shifts subsequent source/destination pairs).
/// - Uses `\??\` NT paths (standard MoveFileEx layout) with an empty destination.
fn append_custom_pending_file_renames(paths: &[PathBuf]) -> bool {
    if paths.is_empty() {
        return false;
    }
    let mut hkey: HKEY = std::ptr::null_mut();
    let subkey = wide(r"SYSTEM\CurrentControlSet\Control\Session Manager");
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            0,
            KEY_READ | KEY_SET_VALUE | KEY_WOW64_64KEY,
            &mut hkey,
        )
    };
    if status != ERROR_SUCCESS {
        return false;
    }

    let name = wide("PendingFileRenameOperations");
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut ok = true;
    let mut reg_type: u32 = 0;
    let mut byte_len: u32 = 0;
    let probe = unsafe {
        RegQueryValueExW(
            hkey,
            name.as_ptr(),
            std::ptr::null_mut(),
            &mut reg_type,
            std::ptr::null_mut(),
            &mut byte_len,
        )
    };
    if probe == ERROR_SUCCESS {
        if reg_type == REG_MULTI_SZ && byte_len >= 2 {
            let mut raw: Vec<u16> = vec![0u16; (byte_len as usize / 2) + 2];
            let mut read_len = byte_len;
            let read = unsafe {
                RegQueryValueExW(
                    hkey,
                    name.as_ptr(),
                    std::ptr::null_mut(),
                    &mut reg_type,
                    raw.as_mut_ptr() as *mut u8,
                    &mut read_len,
                )
            };
            if read == ERROR_SUCCESS {
                raw.truncate(read_len as usize / 2);
                let mut i = 0usize;
                while i < raw.len() && raw[i] != 0 {
                    let start = i;
                    while i < raw.len() && raw[i] != 0 {
                        i += 1;
                    }
                    if i >= raw.len() {
                        ok = false;
                        break;
                    }
                    let src = from_wide_slice(&raw[start..i]);
                    i += 1; // NUL of source
                    if i >= raw.len() {
                        ok = false;
                        break;
                    }
                    let dst_start = i;
                    while i < raw.len() && raw[i] != 0 {
                        i += 1;
                    }
                    if i >= raw.len() {
                        ok = false;
                        break;
                    }
                    let dst = from_wide_slice(&raw[dst_start..i]);
                    i += 1; // NUL of destination
                    pairs.push((src, dst));
                }
            } else {
                ok = false;
            }
        } else if reg_type != REG_MULTI_SZ || byte_len != 0 {
            ok = false;
        }
    } else if probe != ERROR_FILE_NOT_FOUND {
        ok = false;
    }

    if ok {
        for path in paths {
            let p_str = path.as_os_str().to_string_lossy().to_string();
            let nt_src = if p_str.starts_with("\\\\?\\") {
                format!("\\??\\{}", &p_str[4..])
            } else if p_str.starts_with("\\??\\") {
                p_str.clone()
            } else {
                format!("\\??\\{}", p_str)
            };
            pairs.push((nt_src, String::new()));
        }
        let data = encode_custom_pending_pairs(&pairs);
        let written = unsafe {
            RegSetValueExW(
                hkey,
                name.as_ptr(),
                0,
                REG_MULTI_SZ,
                data.as_ptr() as *const u8,
                (data.len() * 2) as u32,
            )
        };
        ok = written == ERROR_SUCCESS;
    }

    unsafe {
        RegCloseKey(hkey);
    }
    ok
}

/// Queue one arbitrary folder or file for deletion at the next normal boot.
/// Registers all entries (files and directories, deepest-first) in PendingFileRenameOperations
/// and lets the UI restart Windows.
pub fn run_custom_cleanup_async(path: PathBuf, cancel: Arc<AtomicBool>) -> Receiver<CleanupEvent> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let _ = tx.send(CleanupEvent::Progress(0.01));
        let _ = tx.send(CleanupEvent::Log(format!(
            "Scheduling selected path for deletion at next normal boot: {}",
            path.display()
        )));

        let mut scheduled_files = 0usize;
        let mut scheduled_bytes = 0u64;

        let md = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                let _ = tx.send(CleanupEvent::Log(format!(
                    "  [Skip] cannot read selected path: {} ({})",
                    path.display(),
                    e
                )));
                let _ = tx.send(CleanupEvent::Finished {
                    total_files: 0,
                    total_bytes: 0,
                    scheduled_files: 0,
                    scheduled_bytes: 0,
                });
                return;
            }
        };

        let mut total_bytes = 0u64;
        let pending: Vec<PathBuf> = if md.file_type().is_dir() {
            let mut files: Vec<PathBuf> = Vec::new();
            let mut dirs: Vec<PathBuf> = Vec::new();
            let mut stack = vec![path.clone()];
            while let Some(dir) = stack.pop() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                match std::fs::read_dir(&dir) {
                    Ok(rd) => {
                        for entry in rd.flatten() {
                            let p = entry.path();
                            match std::fs::symlink_metadata(&p) {
                                Ok(m) if m.file_type().is_dir() => {
                                    dirs.push(p.clone());
                                    stack.push(p);
                                }
                                Ok(m) => {
                                    total_bytes = total_bytes.saturating_add(m.len());
                                    files.push(p);
                                }
                                Err(_) => {
                                    files.push(p);
                                }
                            }
                        }
                    }
                    Err(e) => {
                        let _ = tx.send(CleanupEvent::Log(format!(
                            "  [Warn] cannot enumerate {}: {}",
                            dir.display(),
                            e
                        )));
                    }
                }
                let _ = tx.send(CleanupEvent::Progress(0.5));
            }

            let mut pending = Vec::new();
            pending.extend(files);
            dirs.sort_by(|a, b| {
                b.components()
                    .count()
                    .cmp(&a.components().count())
                    .then_with(|| b.as_os_str().len().cmp(&a.as_os_str().len()))
            });
            pending.extend(dirs);
            pending.push(path.clone());
            pending
        } else {
            total_bytes = md.len();
            vec![path.clone()]
        };

        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(CleanupEvent::Log(
                "Selected-path cleanup cancelled by user.".to_string(),
            ));
        } else if pending.is_empty() {
            let _ = tx.send(CleanupEvent::Log(format!(
                "  [Skip] nothing to schedule: {}",
                path.display()
            )));
        } else if append_custom_pending_file_renames(&pending) {
            scheduled_files = pending.len();
            scheduled_bytes = total_bytes;
            let _ = tx.send(CleanupEvent::Log(format!(
                "  -> Selected path queued for deletion at next normal boot: {} items ({:.2} GB)",
                scheduled_files,
                scheduled_bytes as f64 / (1024.0 * 1024.0 * 1024.0)
            )));
        } else {
            let _ = tx.send(CleanupEvent::Log(
                "  [Warn] could not register pending deletes (PendingFileRenameOperations)".to_string(),
            ));
        }

        let _ = tx.send(CleanupEvent::Progress(0.98));
        let _ = tx.send(CleanupEvent::Finished {
            total_files: 0,
            total_bytes: 0,
            scheduled_files,
            scheduled_bytes,
        });
    });
    rx
}
