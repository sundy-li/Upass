use crate::model::{Entry, Kind, Records};
fn select<'a>(data: &'a Records, binding: &str, username: &str) -> Option<&'a Entry> {
    let (pkg, cert) = binding.split_once('#')?;
    if pkg.is_empty()
        || !pkg
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_'))
        || cert.len() != 64
        || !cert
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let mut matched = data.entries.iter().filter(|e| {
        e.active()
            && matches!(e.kind, Kind::Login | Kind::Email)
            && !e.secret.is_empty()
            && (username.is_empty() || e.account == username)
            && e.custom
                .iter()
                .any(|f| f.name == "Android App" && f.value == binding)
    });
    let first = matched.next()?;
    matched.next().is_none().then_some(first)
}
#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_upass_FillActivity_credential(
    mut env: jni::JNIEnv<'_>,
    _: jni::objects::JClass<'_>,
    root: jni::objects::JString<'_>,
    name: jni::objects::JString<'_>,
    binding: jni::objects::JString<'_>,
    account: jni::objects::JString<'_>,
) -> jni::sys::jobjectArray {
    use crate::{library, vault};
    (|| {
        let root: String = env.get_string(&root).ok()?.into();
        let name: String = env.get_string(&name).ok()?.into();
        let binding: String = env.get_string(&binding).ok()?.into();
        let account: String = env.get_string(&account).ok()?.into();
        let dir = library::path(
            std::path::Path::new(&root),
            if name.is_empty() {
                library::PERSONAL
            } else {
                &name
            },
        )
        .ok()?;
        let s = vault::PendingUnlock::android(dir).ok()?.finish().ok()?;
        let e = select(&s.data, &binding, &account)?;
        let pair = env
            .new_object_array(2, "java/lang/String", jni::objects::JObject::null())
            .ok()?;
        for (i, v) in [&e.account, &e.secret].iter().enumerate() {
            let value = env.new_string(v.as_str()).ok()?;
            env.set_object_array_element(&pair, i as i32, value).ok()?;
        }
        Some(pair.into_raw())
    })()
    .unwrap_or(std::ptr::null_mut())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::CustomField;
    #[test]
    fn target_binding() {
        let b = format!("app.demo#{}", "ef".repeat(32));
        let mut r = Records::default();
        let mut e = Entry::blank(Kind::Login);
        e.account = "first".into();
        e.secret = "fixture".into();
        e.custom.push(CustomField {
            name: "Android App".into(),
            value: b.clone(),
        });
        r.entries.push(e.clone());
        assert!(select(&r, &b, "").is_some());
        assert!(select(&r, &b.replace("demo", "other"), "").is_none());
        assert!(select(&r, &b.replace("ef", "fe"), "").is_none());
        e.account = "second".into();
        r.entries.push(e);
        assert!(select(&r, &b, "").is_none());
        assert_eq!(select(&r, &b, "first").unwrap().account, "first");
        r.entries[0].archived = true;
        assert!(select(&r, &b, "first").is_none());
    }
}
