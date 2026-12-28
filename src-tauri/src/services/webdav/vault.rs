//! Encrypted credential storage for WebDAV targets.
//!
//! - Android: delegates to `com.shiwushuifeng.rayload.WebDavVault` backed by
//!   `AndroidKeyStore` (`AES/GCM/NoPadding`) + private `SharedPreferences`.
//! - Windows: encrypts the JSON vault blob using Windows DPAPI (`CryptProtectData`
//!   / `CryptUnprotectData`, current-user scope, `CRYPTPROTECT_UI_FORBIDDEN`).
//! - Other desktop/Unix platforms: stores the vault under app data dir with `0600`.

use crate::error::AppError;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

#[cfg(not(target_os = "android"))]
const VAULT_FILENAME: &str = "webdav-vault.bin";

pub trait SecretVault: Send + Sync {
    fn set_secret(&self, target_id: &str, secret: &str) -> Result<(), AppError>;
    fn get_secret(&self, target_id: &str) -> Result<Option<String>, AppError>;
    fn has_secret(&self, target_id: &str) -> Result<bool, AppError>;
    fn delete_secret(&self, target_id: &str) -> Result<(), AppError>;
}

/// Platform-backed secret vault for production use.
pub struct PlatformSecretVault {
    #[cfg(not(target_os = "android"))]
    path: PathBuf,
    #[cfg(not(target_os = "android"))]
    lock: Mutex<()>,
}

impl PlatformSecretVault {
    pub fn new(app_data_dir: PathBuf) -> Self {
        #[cfg(target_os = "android")]
        {
            let _ = app_data_dir;
            Self {}
        }
        #[cfg(not(target_os = "android"))]
        {
            Self {
                path: app_data_dir.join(VAULT_FILENAME),
                lock: Mutex::new(()),
            }
        }
    }

    #[cfg(not(target_os = "android"))]
    fn read_map(&self) -> Result<HashMap<String, String>, AppError> {
        if !self.path.is_file() {
            return Ok(HashMap::new());
        }
        let raw = std::fs::read(&self.path).map_err(|e| AppError::WebDav {
            code: "vault-read-failed".into(),
            message: format!("Failed to read WebDAV credential vault: {e}"),
        })?;
        if raw.is_empty() {
            return Ok(HashMap::new());
        }
        let decrypted = unprotect_bytes(&raw)?;
        serde_json::from_slice(&decrypted).map_err(|e| AppError::WebDav {
            code: "vault-corrupted".into(),
            message: format!("Failed to decode WebDAV credential vault: {e}"),
        })
    }

    #[cfg(not(target_os = "android"))]
    fn write_map(&self, map: &HashMap<String, String>) -> Result<(), AppError> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| AppError::WebDav {
                code: "vault-write-failed".into(),
                message: format!("Failed to create WebDAV vault directory: {e}"),
            })?;
        }
        let json = serde_json::to_vec(map).map_err(|e| AppError::WebDav {
            code: "vault-write-failed".into(),
            message: format!("Failed to serialize WebDAV vault: {e}"),
        })?;
        let protected = protect_bytes(&json)?;
        let tmp = self.path.with_extension("tmp");
        std::fs::write(&tmp, &protected).map_err(|e| AppError::WebDav {
            code: "vault-write-failed".into(),
            message: format!("Failed to write WebDAV vault: {e}"),
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&tmp, &self.path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            AppError::WebDav {
                code: "vault-write-failed".into(),
                message: format!("Failed to commit WebDAV vault: {e}"),
            }
        })?;
        Ok(())
    }
}

#[cfg(windows)]
fn protect_bytes(plain: &[u8]) -> Result<Vec<u8>, AppError> {
    use windows_sys::Win32::Security::Cryptography::{
        CryptProtectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    use windows_sys::Win32::Foundation::LocalFree;

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(plain.len()).map_err(|_| AppError::WebDav {
            code: "vault-write-failed".into(),
            message: "Credential vault payload is too large".into(),
        })?,
        pbData: plain.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: `input` points to valid `plain` bytes for the duration of the call.
    // On success `output.pbData` is allocated by DPAPI and freed with `LocalFree`.
    let ok = unsafe {
        CryptProtectData(
            &input,
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        return Err(AppError::WebDav {
            code: "vault-encrypt-failed".into(),
            message: "Windows DPAPI failed to encrypt WebDAV credentials".into(),
        });
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let result = slice.to_vec();
    unsafe {
        LocalFree(output.pbData.cast());
    }
    Ok(result)
}

#[cfg(windows)]
fn unprotect_bytes(cipher: &[u8]) -> Result<Vec<u8>, AppError> {
    use windows_sys::Win32::Security::Cryptography::{
        CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    };
    use windows_sys::Win32::Foundation::LocalFree;

    let input = CRYPT_INTEGER_BLOB {
        cbData: u32::try_from(cipher.len()).map_err(|_| AppError::WebDav {
            code: "vault-read-failed".into(),
            message: "Credential vault file is too large".into(),
        })?,
        pbData: cipher.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB {
        cbData: 0,
        pbData: std::ptr::null_mut(),
    };
    // SAFETY: `input` points to valid `cipher` bytes for the duration of the call.
    // On success `output.pbData` is allocated by DPAPI and freed with `LocalFree`.
    let ok = unsafe {
        CryptUnprotectData(
            &input,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null_mut(),
            std::ptr::null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output,
        )
    };
    if ok == 0 || output.pbData.is_null() {
        return Err(AppError::WebDav {
            code: "vault-decrypt-failed".into(),
            message: "Windows DPAPI failed to decrypt WebDAV credentials".into(),
        });
    }
    let slice = unsafe { std::slice::from_raw_parts(output.pbData, output.cbData as usize) };
    let result = slice.to_vec();
    unsafe {
        LocalFree(output.pbData.cast());
    }
    Ok(result)
}

#[cfg(all(not(windows), not(target_os = "android")))]
fn protect_bytes(plain: &[u8]) -> Result<Vec<u8>, AppError> {
    Ok(plain.to_vec())
}

#[cfg(all(not(windows), not(target_os = "android")))]
fn unprotect_bytes(cipher: &[u8]) -> Result<Vec<u8>, AppError> {
    Ok(cipher.to_vec())
}

#[cfg(not(target_os = "android"))]
impl SecretVault for PlatformSecretVault {
    fn set_secret(&self, target_id: &str, secret: &str) -> Result<(), AppError> {
        let _guard = self.lock.lock().map_err(|_| AppError::WebDav {
            code: "vault-lock-failed".into(),
            message: "WebDAV vault lock poisoned".into(),
        })?;
        let mut map = self.read_map()?;
        if secret.is_empty() {
            map.remove(target_id);
        } else {
            map.insert(target_id.to_string(), secret.to_string());
        }
        self.write_map(&map)
    }

    fn get_secret(&self, target_id: &str) -> Result<Option<String>, AppError> {
        let _guard = self.lock.lock().map_err(|_| AppError::WebDav {
            code: "vault-lock-failed".into(),
            message: "WebDAV vault lock poisoned".into(),
        })?;
        let map = self.read_map()?;
        Ok(map.get(target_id).cloned())
    }

    fn has_secret(&self, target_id: &str) -> Result<bool, AppError> {
        Ok(self.get_secret(target_id)?.is_some())
    }

    fn delete_secret(&self, target_id: &str) -> Result<(), AppError> {
        self.set_secret(target_id, "")
    }
}

#[cfg(target_os = "android")]
mod android_jni {
    use crate::error::AppError;
    use jni::objects::{JClass, JObject, JString, JValue};
    use jni::JavaVM;

    fn with_vault<T, F>(f: F) -> Result<T, AppError>
    where
        F: FnOnce(&mut jni::JNIEnv<'_>, &JObject<'_>) -> Result<T, AppError>,
    {
        let context = ndk_context::android_context();
        // SAFETY: Tauri initializes ndk-context with the process JVM and Android Context.
        let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }.map_err(|e| AppError::WebDav {
            code: "vault-jni-failed".into(),
            message: format!("Failed to access Android JVM: {e}"),
        })?;
        let mut env = vm.attach_current_thread().map_err(|e| AppError::WebDav {
            code: "vault-jni-failed".into(),
            message: format!("Failed to attach Android JNI thread: {e}"),
        })?;
        let ctx_obj = unsafe { JObject::from_raw(context.context().cast()) };
        let result = f(&mut env, &ctx_obj);
        if result.is_err() && env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
        }
        // Do not delete the global Android context reference.
        std::mem::forget(ctx_obj);
        result
    }

    /// Loads `WebDavVault` through the application `Context`'s `ClassLoader`.
    /// Native Tokio worker threads have no Java stack frames, so `env.find_class`
    /// only searches the bootstrap ClassLoader and fails with `ClassNotFoundException`.
    fn load_vault_class<'a>(
        env: &mut jni::JNIEnv<'a>,
        ctx: &JObject<'_>,
    ) -> Result<JClass<'a>, AppError> {
        let loader = env
            .call_method(ctx, "getClassLoader", "()Ljava/lang/ClassLoader;", &[])
            .and_then(|v| v.l())
            .map_err(|e| AppError::WebDav {
                code: "vault-jni-failed".into(),
                message: format!("Failed to access Android ClassLoader: {e}"),
            })?;
        let class_name = env
            .new_string("com.shiwushuifeng.rayload.WebDavVault")
            .map_err(|e| AppError::WebDav {
                code: "vault-jni-failed".into(),
                message: format!("JNI string failed: {e}"),
            })?;
        let cls_obj = env
            .call_method(
                &loader,
                "loadClass",
                "(Ljava/lang/String;)Ljava/lang/Class;",
                &[JValue::Object(&class_name)],
            )
            .and_then(|v| v.l())
            .map_err(|e| AppError::WebDav {
                code: "vault-jni-failed".into(),
                message: format!("WebDavVault class unavailable: {e}"),
            })?;
        Ok(JClass::from(cls_obj))
    }

    pub fn set_secret(target_id: &str, secret: &str) -> Result<(), AppError> {
        with_vault(|env, ctx| {
            let class = load_vault_class(env, ctx)?;
            let id_j = env.new_string(target_id).map_err(|e| AppError::WebDav {
                code: "vault-jni-failed".into(),
                message: format!("JNI string failed: {e}"),
            })?;
            let secret_j = env.new_string(secret).map_err(|e| AppError::WebDav {
                code: "vault-jni-failed".into(),
                message: format!("JNI string failed: {e}"),
            })?;
            let ok = env
                .call_static_method(
                    class,
                    "setSecret",
                    "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Z",
                    &[
                        JValue::Object(ctx),
                        JValue::Object(&id_j),
                        JValue::Object(&secret_j),
                    ],
                )
                .and_then(|v| v.z())
                .map_err(|e| AppError::WebDav {
                    code: "vault-write-failed".into(),
                    message: format!("Android Keystore setSecret failed: {e}"),
                })?;
            if !ok {
                return Err(AppError::WebDav {
                    code: "vault-write-failed".into(),
                    message: "Android Keystore rejected WebDAV secret write".into(),
                });
            }
            Ok(())
        })
    }

    pub fn get_secret(target_id: &str) -> Result<Option<String>, AppError> {
        with_vault(|env, ctx| {
            let class = load_vault_class(env, ctx)?;
            let id_j = env.new_string(target_id).map_err(|e| AppError::WebDav {
                code: "vault-jni-failed".into(),
                message: format!("JNI string failed: {e}"),
            })?;
            let obj = env
                .call_static_method(
                    class,
                    "getSecret",
                    "(Landroid/content/Context;Ljava/lang/String;)Ljava/lang/String;",
                    &[JValue::Object(ctx), JValue::Object(&id_j)],
                )
                .and_then(|v| v.l())
                .map_err(|e| AppError::WebDav {
                    code: "vault-read-failed".into(),
                    message: format!("Android Keystore getSecret failed: {e}"),
                })?;
            if obj.is_null() {
                return Ok(None);
            }
            let jstr = JString::from(obj);
            let value: String = env
                .get_string(&jstr)
                .map_err(|e| AppError::WebDav {
                    code: "vault-read-failed".into(),
                    message: format!("Failed to read JNI secret string: {e}"),
                })?
                .into();
            if value.is_empty() {
                Ok(None)
            } else {
                Ok(Some(value))
            }
        })
    }

    pub fn has_secret(target_id: &str) -> Result<bool, AppError> {
        with_vault(|env, ctx| {
            let class = load_vault_class(env, ctx)?;
            let id_j = env.new_string(target_id).map_err(|e| AppError::WebDav {
                code: "vault-jni-failed".into(),
                message: format!("JNI string failed: {e}"),
            })?;
            env.call_static_method(
                class,
                "hasSecret",
                "(Landroid/content/Context;Ljava/lang/String;)Z",
                &[JValue::Object(ctx), JValue::Object(&id_j)],
            )
            .and_then(|v| v.z())
            .map_err(|e| AppError::WebDav {
                code: "vault-read-failed".into(),
                message: format!("Android Keystore hasSecret failed: {e}"),
            })
        })
    }

    pub fn delete_secret(target_id: &str) -> Result<(), AppError> {
        with_vault(|env, ctx| {
            let class = load_vault_class(env, ctx)?;
            let id_j = env.new_string(target_id).map_err(|e| AppError::WebDav {
                code: "vault-jni-failed".into(),
                message: format!("JNI string failed: {e}"),
            })?;
            env.call_static_method(
                class,
                "deleteSecret",
                "(Landroid/content/Context;Ljava/lang/String;)Z",
                &[JValue::Object(ctx), JValue::Object(&id_j)],
            )
            .and_then(|v| v.z())
            .map_err(|e| AppError::WebDav {
                code: "vault-write-failed".into(),
                message: format!("Android Keystore deleteSecret failed: {e}"),
            })?;
            Ok(())
        })
    }
}

#[cfg(target_os = "android")]
impl SecretVault for PlatformSecretVault {
    fn set_secret(&self, target_id: &str, secret: &str) -> Result<(), AppError> {
        android_jni::set_secret(target_id, secret)
    }

    fn get_secret(&self, target_id: &str) -> Result<Option<String>, AppError> {
        android_jni::get_secret(target_id)
    }

    fn has_secret(&self, target_id: &str) -> Result<bool, AppError> {
        android_jni::has_secret(target_id)
    }

    fn delete_secret(&self, target_id: &str) -> Result<(), AppError> {
        android_jni::delete_secret(target_id)
    }
}

/// In-memory vault used by unit and integration tests.
#[cfg(test)]
#[derive(Default)]
pub struct InMemorySecretVault {
    entries: Mutex<HashMap<String, String>>,
}

#[cfg(test)]
impl SecretVault for InMemorySecretVault {
    fn set_secret(&self, target_id: &str, secret: &str) -> Result<(), AppError> {
        let mut map = self.entries.lock().expect("vault lock");
        if secret.is_empty() {
            map.remove(target_id);
        } else {
            map.insert(target_id.to_string(), secret.to_string());
        }
        Ok(())
    }

    fn get_secret(&self, target_id: &str) -> Result<Option<String>, AppError> {
        Ok(self.entries.lock().expect("vault lock").get(target_id).cloned())
    }

    fn has_secret(&self, target_id: &str) -> Result<bool, AppError> {
        Ok(self.entries.lock().expect("vault lock").contains_key(target_id))
    }

    fn delete_secret(&self, target_id: &str) -> Result<(), AppError> {
        self.entries.lock().expect("vault lock").remove(target_id);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_vault_roundtrip_and_encryption() {
        let dir = tempfile::tempdir().expect("tempdir");
        let vault = PlatformSecretVault::new(dir.path().to_path_buf());
        assert!(!vault.has_secret("t1").expect("has"));

        let secret = "super-secret-webdav-pass-123!";
        vault.set_secret("t1", secret).expect("set");
        assert!(vault.has_secret("t1").expect("has"));
        assert_eq!(
            vault.get_secret("t1").expect("get").as_deref(),
            Some(secret)
        );

        #[cfg(windows)]
        {
            // Verify DPAPI ciphertext does not contain plaintext password.
            let raw = std::fs::read(dir.path().join(VAULT_FILENAME)).expect("vault bytes");
            assert!(
                !raw.windows(secret.len()).any(|w| w == secret.as_bytes()),
                "plaintext password must never appear in DPAPI vault file"
            );
        }

        vault.delete_secret("t1").expect("delete");
        assert!(!vault.has_secret("t1").expect("has after delete"));
        assert_eq!(vault.get_secret("t1").expect("get after delete"), None);
    }
}
