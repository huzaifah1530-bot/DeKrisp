//! Find the user's Discord Phoenix install and copy its media engine into DeKrisp's own folder.
//!
//! We never ship Discord's files. On first run we copy them from the user's own Phoenix install:
//! the helper exe (renamed), discord_media_core.dll and the Krisp .kef models. After that DeKrisp
//! runs from its copy and does not need Discord.

use std::{
    fs,
    mem::{size_of, zeroed},
    path::{Path, PathBuf},
    ptr::null_mut,
};

use windows_sys::Win32::Security::{
    Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW},
    WinTrust::*,
};

use crate::Result;

/// Name we give our copy of discord_media.exe.
pub const ENGINE_EXE: &str = "dekrisp-engine.exe";
const SOURCE_EXE: &str = "discord_media.exe";
const CORE_DLL: &str = "discord_media_core.dll";
/// Signer name Krisp itself requires on the host process.
const DISCORD_SIGNER: &str = "Discord Inc.";

pub fn local_app_data() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

/// `%LOCALAPPDATA%\DeKrisp`
pub fn app_dir() -> PathBuf {
    local_app_data().join("DeKrisp")
}

pub struct EngineFiles {
    pub dir: PathBuf,
    /// e.g. "phoenix-2.0.101989"
    pub source: String,
}

/// Newest `%LOCALAPPDATA%\Discord\phoenix-<version>` folder that contains the media helper.
pub fn find_phoenix() -> Option<PathBuf> {
    let root = local_app_data().join("Discord");
    let mut best: Option<(Vec<u64>, PathBuf)> = None;
    for e in fs::read_dir(root).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some(ver) = name.strip_prefix("phoenix-") else { continue };
        let Ok(v) = ver.split('.').map(|p| p.parse::<u64>()).collect::<std::result::Result<Vec<_>, _>>() else { continue };
        let p = e.path();
        if p.join(SOURCE_EXE).is_file() && p.join(CORE_DLL).is_file() && best.as_ref().is_none_or(|(bv, _)| v > *bv) {
            best = Some((v, p));
        }
    }
    best.map(|(_, p)| p)
}

fn has_engine(dir: &Path) -> bool {
    dir.join(ENGINE_EXE).is_file()
        && dir.join(CORE_DLL).is_file()
        && fs::read_dir(dir).map(|r| r.flatten().any(|e| e.path().extension().is_some_and(|x| x == "kef"))).unwrap_or(false)
}

/// Use our existing engine copy, or make one from the newest Phoenix install.
pub fn prepare_engine() -> Result<EngineFiles> {
    let engines = app_dir().join("engine");
    // Prefer an existing copy (newest folder name wins).
    if let Ok(rd) = fs::read_dir(&engines) {
        let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| has_engine(p)).collect();
        dirs.sort();
        if let Some(d) = dirs.pop() {
            let source = d.file_name().unwrap_or_default().to_string_lossy().to_string();
            return Ok(EngineFiles { dir: d, source });
        }
    }

    let phoenix = find_phoenix().ok_or_else(|| {
        "DeKrisp needs Discord Phoenix installed once, to copy its audio engine. \
         Install Discord, switch to Phoenix in its settings, then retry."
            .to_string()
    })?;
    let src_exe = phoenix.join(SOURCE_EXE);
    check_discord_signature(&src_exe)
        .map_err(|e| format!("{} isn't Discord's signed helper ({e}); not copying it.", src_exe.display()))?;

    let source = phoenix.file_name().unwrap_or_default().to_string_lossy().to_string();
    let dest = engines.join(&source);
    let tmp = engines.join(format!("{source}.partial"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| format!("cannot create {}: {e}", tmp.display()))?;
    let copy = |from: &Path, to: &Path| fs::copy(from, to).map(|_| ()).map_err(|e| format!("copy {} failed: {e}", from.display()));
    copy(&src_exe, &tmp.join(ENGINE_EXE))?;
    copy(&phoenix.join(CORE_DLL), &tmp.join(CORE_DLL))?;
    for e in fs::read_dir(&phoenix).map_err(|e| e.to_string())?.flatten() {
        let p = e.path();
        if p.extension().is_some_and(|x| x == "kef") {
            copy(&p, &tmp.join(e.file_name()))?;
        }
    }
    check_discord_signature(&tmp.join(ENGINE_EXE)).map_err(|e| format!("the copied engine failed its signature check: {e}"))?;
    let _ = fs::remove_dir_all(&dest);
    fs::rename(&tmp, &dest).map_err(|e| format!("cannot finish copying the engine: {e}"))?;
    Ok(EngineFiles { dir: dest, source })
}

/// Check that `path` has a valid Authenticode signature from Discord Inc.
pub fn check_discord_signature(path: &Path) -> Result<()> {
    let wpath: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let mut file: WINTRUST_FILE_INFO = zeroed();
        file.cbStruct = size_of::<WINTRUST_FILE_INFO>() as u32;
        file.pcwszFilePath = wpath.as_ptr();

        let mut data: WINTRUST_DATA = zeroed();
        data.cbStruct = size_of::<WINTRUST_DATA>() as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_NONE;
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.Anonymous.pFile = &mut file;
        data.dwStateAction = WTD_STATEACTION_VERIFY;

        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let status = WinVerifyTrust(null_mut(), &mut action, (&mut data as *mut WINTRUST_DATA).cast());

        let mut signer = String::new();
        if status == 0 {
            let prov = WTHelperProvDataFromStateData(data.hWVTStateData);
            if !prov.is_null() {
                let sgnr = WTHelperGetProvSignerFromChain(prov, 0, 0, 0);
                if !sgnr.is_null() && (*sgnr).csCertChain > 0 && !(*sgnr).pasCertChain.is_null() {
                    let cert = (*(*sgnr).pasCertChain).pCert;
                    let mut buf = [0u16; 256];
                    let n = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), buf.as_mut_ptr(), buf.len() as u32);
                    if n > 1 {
                        signer = String::from_utf16_lossy(&buf[..n as usize - 1]);
                    }
                }
            }
        }

        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(null_mut(), &mut action, (&mut data as *mut WINTRUST_DATA).cast());

        if status != 0 {
            return Err(format!("no valid signature (code {:#x})", status as u32));
        }
        if signer != DISCORD_SIGNER {
            return Err(format!("signed by \"{signer}\", not {DISCORD_SIGNER}"));
        }
    }
    Ok(())
}
