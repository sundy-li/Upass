use super::*;
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JByteArray, JObject, JValue},
};
use std::sync::OnceLock;
static APP: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_upass_BioApp_attach(env: JNIEnv<'_>, this: JObject<'_>) {
    if let (Ok(vm), Ok(obj)) = (env.get_java_vm(), env.new_global_ref(this)) {
        let _ = APP.set((vm, obj));
    }
}
fn call<T>(f: impl FnOnce(&mut JNIEnv<'_>, &JObject<'_>) -> jni::errors::Result<T>) -> Result<T> {
    let (vm, obj) = APP.get().ok_or(FAILED)?;
    let mut env = vm.attach_current_thread().map_err(|_| FAILED)?;
    env.with_local_frame(12, |env| f(env, obj.as_obj()))
        .map_err(|_: jni::errors::Error| {
            let _ = env.exception_clear();
            FAILED
        })
}
pub fn available() -> bool {
    call(|env, obj| env.call_method(obj, "available", "()Z", &[])?.z()).unwrap_or(false)
}
pub fn revoke(id: &str) -> Result<()> {
    call(|env, obj| {
        let name = env.new_string(id)?;
        env.call_method(
            obj,
            "revoke",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&name)],
        )?;
        Ok(())
    })
}
fn crypt(method: &str, bytes: &[u8], id: &str) -> Result<Zeroizing<Vec<u8>>> {
    call(|env, obj| {
        let alias = env.new_string(id)?;
        let input = env.byte_array_from_slice(bytes)?;
        let result = env
            .call_method(
                obj,
                method,
                "(Ljava/lang/String;[B)[B",
                &[JValue::Object(&alias), JValue::Object(&input)],
            )?
            .l()?;
        if result.is_null() {
            return Err(jni::errors::Error::NullPtr("biometric result"));
        }
        let arr = JByteArray::from(result);
        let out = Zeroizing::new(env.convert_byte_array(&arr)?);
        if method == "unwrap" {
            env.set_byte_array_region(&arr, 0, &[0; 32])?;
        }
        Ok(out)
    })
}
pub fn wrap(key: &Key, id: &str) -> Result<Vec<u8>> {
    Ok(crypt("wrap", key.as_ref(), id)?.to_vec())
}
pub fn unwrap(blob: &[u8], id: &str) -> Result<Key> {
    let data = crypt("unwrap", blob, id)?;
    let mut key = Zeroizing::new([0; 32]);
    if data.len() != 32 {
        return Err(FAILED);
    }
    key.copy_from_slice(&data);
    Ok(key)
}
