//! Windows DPAPI, scoped to the signed-in Windows user. No plaintext fallback.
use super::{Config, Result, STORAGE};
use std::path::Path;

#[cfg(windows)]
fn transform(bytes: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
    if bytes.is_empty() || bytes.len() > 65536 {
        return Err(STORAGE);
    }
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    // SAFETY: DPAPI reads the input synchronously and allocates the result with LocalAlloc.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        } else {
            CryptUnprotectData(
                &input,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
        };
        if ok == 0 || output.pbData.is_null() {
            return Err(STORAGE);
        }
        let data = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(output.pbData.cast());
        Ok(data)
    }
}

#[cfg(not(windows))]
fn transform(_: &[u8], _: bool) -> Result<Vec<u8>> {
    Err(STORAGE)
}

pub fn load(path: &Path) -> Result<Option<Config>> {
    let data = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(STORAGE),
    };
    let config: Config = serde_json::from_slice(&transform(&data, false)?).map_err(|_| STORAGE)?;
    config.validate()?;
    Ok(Some(config))
}

pub fn save(path: &Path, config: &Config) -> Result<()> {
    let encrypted = transform(&serde_json::to_vec(config).map_err(|_| STORAGE)?, true)?;
    let tmp = path.with_extension("tmp");
    std::fs::create_dir_all(path.parent().ok_or(STORAGE)?).map_err(|_| STORAGE)?;
    std::fs::write(&tmp, encrypted)
        .and_then(|_| std::fs::rename(tmp, path))
        .map_err(|_| STORAGE)
}
