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
pub(crate) fn scan_pair() -> Result<String> {
    call(|env, obj| {
        let value = env
            .call_method(obj, "scanPair", "()Ljava/lang/String;", &[])?
            .l()?;
        if value.is_null() {
            return Err(jni::errors::Error::NullPtr("scan"));
        }
        let text = jni::objects::JString::from(value);
        let decoded: String = env.get_string(&text)?.into();
        Ok(decoded)
    })
    .map_err(|_| "扫码已取消或相机不可用，请检查相机权限。")
}
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_upass_PairCamera_decode(
    env: JNIEnv<'_>,
    _class: jni::objects::JClass<'_>,
    frame: JByteArray<'_>,
    w: i32,
    h: i32,
) -> jni::sys::jstring {
    let null = std::ptr::null_mut();
    if !(64..=1280).contains(&w) || !(64..=960).contains(&h) {
        return null;
    }
    let Ok(b) = env.convert_byte_array(&frame) else {
        return null;
    };
    let Some(text) = crate::hosted_sync::pair::decode(&b, w as usize, h as usize) else {
        return null;
    };
    env.new_string(text).map(|s| s.into_raw()).unwrap_or(null)
}
pub(crate) fn clear_document() {
    let _ = call(|env, obj| env.call_method(obj, "clearDocument", "()V", &[])?.v());
}
pub(crate) fn document_ready(vault: &str) -> i32 {
    call(|e, o| {
        let v = e.new_string(vault)?;
        e.call_method(
            o,
            "documentReady",
            "(Ljava/lang/String;)I",
            &[JValue::Object(&v)],
        )?
        .i()
    })
    .unwrap_or(0)
}
pub(crate) fn choose_document(vault: &str, op: i32) -> Result<()> {
    call(|e, o| {
        let v = e.new_string(vault)?;
        e.call_method(
            o,
            "chooseDocument",
            "(Ljava/lang/String;I)V",
            &[JValue::Object(&v), JValue::Int(op)],
        )?
        .v()
    })
    .map_err(|_| "无法打开文件选择器。")
}
pub(crate) fn read_document(vault: &str, op: i32) -> Result<Zeroizing<Vec<u8>>> {
    call(|e, o| {
        let v = e.new_string(vault)?;
        let a = JByteArray::from(
            e.call_method(
                o,
                "readDocument",
                "(Ljava/lang/String;I)[B",
                &[JValue::Object(&v), JValue::Int(op)],
            )?
            .l()?,
        );
        Ok(Zeroizing::new(e.convert_byte_array(&a)?))
    })
    .map_err(|_| "无法读取所选文件。")
}
pub(crate) fn write_document(vault: &str, op: i32, bytes: &[u8]) -> Result<()> {
    call(|e, o| {
        let v = e.new_string(vault)?;
        let b = e.byte_array_from_slice(bytes)?;
        e.call_method(
            o,
            "writeDocument",
            "(Ljava/lang/String;I[B)V",
            &[JValue::Object(&v), JValue::Int(op), JValue::Object(&b)],
        )?
        .v()
    })
    .map_err(|_| "无法写入所选文件。")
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
