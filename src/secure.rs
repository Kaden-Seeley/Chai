use base64::{Engine, engine::general_purpose::STANDARD};

#[cfg(windows)]
mod dpapi {
    use std::ffi::c_void;

    #[repr(C)]
    struct Blob {
        len: u32,
        data: *mut u8,
    }

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            input: *const Blob,
            description: *const u16,
            entropy: *const Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
        fn CryptUnprotectData(
            input: *const Blob,
            description: *mut *mut u16,
            entropy: *const Blob,
            reserved: *mut c_void,
            prompt: *mut c_void,
            flags: u32,
            output: *mut Blob,
        ) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(mem: *mut c_void) -> *mut c_void;
    }
    const UI_FORBIDDEN: u32 = 0x1;

    fn run(data: &[u8], protect: bool) -> Option<Vec<u8>> {
        let input = Blob { len: data.len() as u32, data: data.as_ptr() as *mut u8 };
        let mut out = Blob { len: 0, data: std::ptr::null_mut() };
        let null = std::ptr::null_mut();
        let ok = unsafe {
            if protect {
                CryptProtectData(&input, std::ptr::null(), std::ptr::null(), null, null, UI_FORBIDDEN, &mut out)
            } else {
                CryptUnprotectData(&input, std::ptr::null_mut(), std::ptr::null(), null, null, UI_FORBIDDEN, &mut out)
            }
        };
        if ok == 0 || out.data.is_null() {
            return None;
        }
        let bytes = unsafe { std::slice::from_raw_parts(out.data, out.len as usize).to_vec() };
        unsafe { LocalFree(out.data as *mut c_void) };
        Some(bytes)
    }

    pub fn protect(data: &[u8]) -> Option<Vec<u8>> {
        run(data, true)
    }

    pub fn unprotect(data: &[u8]) -> Option<Vec<u8>> {
        run(data, false)
    }
}

pub fn protect(data: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    return dpapi::protect(data).ok_or_else(|| "Windows couldn't encrypt the data.".to_string());
    #[cfg(not(windows))]
    Ok(data.to_vec())
}

pub fn unprotect(data: &[u8]) -> Result<Vec<u8>, String> {
    #[cfg(windows)]
    return dpapi::unprotect(data).ok_or_else(|| "Windows couldn't decrypt the data.".to_string());
    #[cfg(not(windows))]
    Ok(data.to_vec())
}

pub fn protect_string(text: &str) -> Result<String, String> {
    protect(text.as_bytes()).map(|b| STANDARD.encode(b))
}

pub fn unprotect_string(text: &str) -> Result<String, String> {
    let bytes = STANDARD.decode(text).map_err(|e| e.to_string())?;
    String::from_utf8(unprotect(&bytes)?).map_err(|e| e.to_string())
}

pub fn b64_decode(text: &str) -> Result<Vec<u8>, String> {
    STANDARD.decode(text.trim()).map_err(|e| e.to_string())
}
