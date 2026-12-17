//! JNI surface used by `org.sovereign.wa.service.NativeBridge`.
//!
//! All protocol work happens in `engine`: the real `whatsapp-rust` `Bot` runs on
//! a dedicated Tokio runtime, and Kotlin only ever polls a JSON event stream.

use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;

mod engine;

pub mod store;

#[no_mangle]
pub extern "system" fn Java_org_sovereign_wa_service_NativeBridge_nativeInit(
    _env: JNIEnv,
    _class: JClass,
    _db_path: JString,
) -> jboolean {
    if engine::init().is_err() {
        return JNI_FALSE;
    }
    JNI_TRUE
}

#[no_mangle]
pub extern "system" fn Java_org_sovereign_wa_service_NativeBridge_nativeStartPairing(
    mut env: JNIEnv,
    _class: JClass,
    db_path: JString,
) -> jboolean {
    let db_path_str: String = match env.get_string(&db_path) {
        Ok(s) => s.into(),
        Err(_) => return JNI_FALSE,
    };

    match engine::start(db_path_str) {
        Ok(()) => JNI_TRUE,
        Err(e) => {
            log_error(e.as_str());
            JNI_FALSE
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_sovereign_wa_service_NativeBridge_nativeStartPairingCode(
    mut env: JNIEnv,
    _class: JClass,
    db_path: JString,
    phone_number: JString,
) -> jboolean {
    let db_path_str: String = match env.get_string(&db_path) {
        Ok(s) => s.into(),
        Err(_) => return JNI_FALSE,
    };
    let phone_str: String = match env.get_string(&phone_number) {
        Ok(s) => s.into(),
        Err(_) => return JNI_FALSE,
    };

    match engine::start_pair_code(db_path_str, phone_str) {
        Ok(()) => JNI_TRUE,
        Err(e) => {
            log_error(e.as_str());
            JNI_FALSE
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_sovereign_wa_service_NativeBridge_nativeSendMessage(
    mut env: JNIEnv,
    _class: JClass,
    jid: JString,
    message: JString,
) -> jboolean {
    let jid_str: String = match env.get_string(&jid) {
        Ok(s) => s.into(),
        Err(_) => return JNI_FALSE,
    };
    let message_str: String = match env.get_string(&message) {
        Ok(s) => s.into(),
        Err(_) => return JNI_FALSE,
    };

    match engine::send_message(&jid_str, &message_str) {
        Ok(()) => JNI_TRUE,
        Err(e) => {
            log_error(e.as_str());
            let _ = engine::push_error(e);
            JNI_FALSE
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_sovereign_wa_service_NativeBridge_nativePollEvent(
    mut env: JNIEnv,
    _class: JClass,
) -> jstring {
    match engine::poll_event() {
        Some(json) => match env.new_string(&json) {
            Ok(s) => s.into_raw(),
            Err(_) => empty_string(&mut env),
        },
        None => empty_string(&mut env),
    }
}

#[no_mangle]
pub extern "system" fn Java_org_sovereign_wa_service_NativeBridge_nativeIsConnected(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    if engine::connected() {
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "system" fn Java_org_sovereign_wa_service_NativeBridge_nativeDisconnect(
    _env: JNIEnv,
    _class: JClass,
) -> jboolean {
    engine::disconnect();
    JNI_TRUE
}

#[no_mangle]
pub extern "system" fn Java_org_sovereign_wa_service_NativeBridge_nativeInitStore(
    mut env: JNIEnv,
    _class: JClass,
    db_path: JString,
    key_hex: JString,
) -> jboolean {
    let db_path_str: String = match env.get_string(&db_path) {
        Ok(s) => s.into(),
        Err(_) => return JNI_FALSE,
    };
    let key_str: String = match env.get_string(&key_hex) {
        Ok(s) => s.into(),
        Err(_) => return JNI_FALSE,
    };

    match engine::init_store(db_path_str, key_str) {
        Ok(()) => JNI_TRUE,
        Err(e) => {
            log_error(&e);
            JNI_FALSE
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_sovereign_wa_service_NativeBridge_nativeLoadChats(
    mut env: JNIEnv,
    _class: JClass,
    limit: jint,
) -> jstring {
    match engine::load_chats(limit) {
        Ok(json) => match env.new_string(&json) {
            Ok(s) => s.into_raw(),
            Err(_) => empty_string(&mut env),
        },
        Err(e) => {
            log_error(&e);
            empty_string(&mut env)
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_org_sovereign_wa_service_NativeBridge_nativeLoadMessages(
    mut env: JNIEnv,
    _class: JClass,
    chat_id: JString,
    limit: jint,
) -> jstring {
    let chat_str: String = match env.get_string(&chat_id) {
        Ok(s) => s.into(),
        Err(_) => return empty_string(&mut env),
    };

    match engine::load_messages(chat_str, limit) {
        Ok(json) => match env.new_string(&json) {
            Ok(s) => s.into_raw(),
            Err(_) => empty_string(&mut env),
        },
        Err(e) => {
            log_error(&e);
            empty_string(&mut env)
        }
    }
}

fn empty_string(env: &mut JNIEnv) -> jstring {
    match env.new_string("") {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

fn log_error(message: &str) {
    // Surface failures through the same event stream the UI already handles.
    let _ = engine::push_error(message.to_string());
}
