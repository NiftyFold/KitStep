use anyhow::Result;
use std::sync::Mutex;

pub trait SecretStore: Send + Sync {
    fn github_token(&self) -> Result<Option<String>>;
    fn ai_key(&self) -> Result<Option<String>>;
    fn set_ai_key(&self, value: &str) -> Result<()>;
    fn delete_ai_key(&self) -> Result<()>;
    fn set_github_token(&self, value: &str) -> Result<()>;
    fn delete_github_token(&self) -> Result<()>;
}
#[derive(Default)]
pub struct MemorySecrets(Mutex<Option<String>>, Mutex<Option<String>>);
impl SecretStore for MemorySecrets {
    fn ai_key(&self) -> Result<Option<String>> {
        Ok(self.1.lock().unwrap().clone())
    }
    fn set_ai_key(&self, value: &str) -> Result<()> {
        *self.1.lock().unwrap() = Some(value.into());
        Ok(())
    }
    fn delete_ai_key(&self) -> Result<()> {
        self.1.lock().unwrap().take();
        Ok(())
    }
    fn github_token(&self) -> Result<Option<String>> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn set_github_token(&self, value: &str) -> Result<()> {
        *self.0.lock().unwrap() = Some(value.into());
        Ok(())
    }
    fn delete_github_token(&self) -> Result<()> {
        self.0.lock().unwrap().take();
        Ok(())
    }
}

#[cfg(windows)]
pub struct WindowsSecrets;

#[cfg(windows)]
mod native {
    use super::*;
    use std::io::Error;
    use windows_sys::{
        Win32::{Foundation::ERROR_NOT_FOUND, Security::Credentials::*},
        core::w,
    };
    const TARGET: *const u16 = w!("KitStep/github_token");
    fn check_missing() -> Result<()> {
        let e = Error::last_os_error();
        if e.raw_os_error() == Some(ERROR_NOT_FOUND as i32) {
            Ok(())
        } else {
            Err(e.into())
        }
    }
    const AI: *const u16 = w!("KitStep/ai_api_key");
    impl SecretStore for WindowsSecrets {
        fn github_token(&self) -> Result<Option<String>> {
            read(TARGET)
        }
        fn set_github_token(&self, value: &str) -> Result<()> {
            write(TARGET, w!("github_token"), value)
        }
        fn delete_github_token(&self) -> Result<()> {
            delete(TARGET)
        }
        fn ai_key(&self) -> Result<Option<String>> {
            read(AI)
        }
        fn set_ai_key(&self, value: &str) -> Result<()> {
            write(AI, w!("ai_api_key"), value)
        }
        fn delete_ai_key(&self) -> Result<()> {
            delete(AI)
        }
    }
    fn read(target: *const u16) -> Result<Option<String>> {
        let mut ptr = std::ptr::null_mut();
        // CredRead owns the returned buffer until CredFree. Copy before decoding.
        unsafe {
            if CredReadW(target, CRED_TYPE_GENERIC, 0, &mut ptr) == 0 {
                check_missing()?;
                return Ok(None);
            }
            let c = &*ptr;
            let bytes = if c.CredentialBlobSize == 0 {
                vec![]
            } else {
                std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
            };
            CredFree(ptr.cast());
            Ok(Some(String::from_utf8(bytes).map_err(|_| {
                anyhow::anyhow!("Invalid credential encoding")
            })?))
        }
    }
    fn write(target: *const u16, user: *const u16, value: &str) -> Result<()> {
        let c = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.cast_mut(),
            UserName: user.cast_mut(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            CredentialBlob: value.as_ptr().cast_mut(),
            CredentialBlobSize: value.len().try_into()?,
            ..Default::default()
        };
        // Synchronous write. WinCred copies the input blob.
        if unsafe { CredWriteW(&c, 0) } == 0 {
            return Err(Error::last_os_error().into());
        }
        Ok(())
    }
    fn delete(target: *const u16) -> Result<()> {
        if unsafe { CredDeleteW(target, CRED_TYPE_GENERIC, 0) } == 0 {
            check_missing()?;
        }
        Ok(())
    }
}
