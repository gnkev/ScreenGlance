//! Small read-only registry helpers.

use ::windows::Win32::Foundation::ERROR_SUCCESS;
use ::windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use ::windows::core::{HSTRING, PWSTR};

#[derive(Clone, Copy, Debug)]
pub enum Root {
    LocalMachine,
    CurrentUser,
}

impl Root {
    fn hkey(self) -> HKEY {
        match self {
            Root::LocalMachine => HKEY_LOCAL_MACHINE,
            Root::CurrentUser => HKEY_CURRENT_USER,
        }
    }
}

/// A string value (REG_SZ, or REG_EXPAND_SZ with variables expanded).
pub fn read_string(root: Root, subkey: &str, value: &str) -> Option<String> {
    let (subkey, value) = (HSTRING::from(subkey), HSTRING::from(value));
    let mut bytes = 0u32;
    // SAFETY: the first call only asks for the size; the second passes a
    // buffer of exactly that many bytes.
    unsafe {
        let status = RegGetValueW(
            root.hkey(),
            &subkey,
            &value,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut bytes),
        );
        if status != ERROR_SUCCESS || bytes < 2 {
            return None;
        }
        let mut buf = vec![0u16; bytes as usize / 2];
        let status = RegGetValueW(
            root.hkey(),
            &subkey,
            &value,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        );
        if status != ERROR_SUCCESS {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let text = String::from_utf16_lossy(buf.get(..end)?);
        let text = text.trim();
        (!text.is_empty()).then(|| text.to_owned())
    }
}

pub fn read_dword(root: Root, subkey: &str, value: &str) -> Option<u32> {
    let (subkey, value) = (HSTRING::from(subkey), HSTRING::from(value));
    let mut data = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    // SAFETY: `data` is a 4-byte buffer and `bytes` says so.
    let status = unsafe {
        RegGetValueW(
            root.hkey(),
            &subkey,
            &value,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast()),
            Some(&mut bytes),
        )
    };
    (status == ERROR_SUCCESS).then_some(data)
}

/// Names of the direct subkeys of `subkey`; empty if it doesn't exist.
pub fn subkeys(root: Root, subkey: &str) -> Vec<String> {
    let subkey = HSTRING::from(subkey);
    let mut key = HKEY::default();
    // SAFETY: `key` is closed below; each enumeration passes the buffer length.
    unsafe {
        if RegOpenKeyExW(root.hkey(), &subkey, None, KEY_READ, &mut key) != ERROR_SUCCESS {
            return Vec::new();
        }
        let mut names = Vec::new();
        let mut buf = [0u16; 256]; // registry key names are at most 255 characters
        for index in 0.. {
            let mut len = buf.len() as u32;
            let status = RegEnumKeyExW(
                key,
                index,
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            );
            if status != ERROR_SUCCESS {
                break; // ERROR_NO_MORE_ITEMS, or a read error
            }
            if let Some(name) = buf.get(..len as usize) {
                names.push(String::from_utf16_lossy(name));
            }
        }
        let _ = RegCloseKey(key);
        names
    }
}
