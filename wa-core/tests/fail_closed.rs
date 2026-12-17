//! Fail-closed behaviour of the SQLCipher store.
//!
//! A wrong key, or a file that is not a SQLCipher database, must return Err and
//! must not yield a connection that can read or replace the existing file.
//! A truncated history chunk must leave previously stored chats and messages
//! untouched.

use std::io::Write;
use std::sync::{Mutex, OnceLock};

use flate2::write::ZlibEncoder;
use flate2::Compression;
use wa_core::store;
use waproto::prelude::MessageField;
use waproto::whatsapp::{Conversation, HistorySync, HistorySyncMsg, Message, MessageKey, WebMessageInfo};

const KEY_A: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const KEY_B: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

fn db_path(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "wa-fail-closed-{}-{}",
        std::process::id(),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("messages.db").to_string_lossy().to_string()
}

/// Same process-global lock the history_store tests take. The store holds one
/// connection, so the two binaries must not open it at the same time.
fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn history_chunk(chat_id: &str, name: &str, message_id: &str, text: &str, ts: u64) -> Vec<u8> {
    let key = MessageKey::default().with_id(message_id);
    let mut info = WebMessageInfo::default().with_message_timestamp(ts);
    info.key = MessageField::some(key);
    info.message = MessageField::some(Message::default().with_conversation(text));
    let mut wrapped = HistorySyncMsg::default();
    wrapped.message = MessageField::some(info);

    let mut conv = Conversation::default()
        .with_name(name)
        .with_last_msg_timestamp(ts);
    conv.id = chat_id.to_string();
    conv.messages = vec![wrapped];

    let mut sync = HistorySync::default();
    sync.conversations = vec![conv];

    let raw = waproto::codec::history_sync_to_vec(&sync);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw).unwrap();
    encoder.finish().unwrap()
}

fn assert_kept(path: &str, key: &str, name: &str, unread: i32) {
    store::init(path, key).expect("prior database must reopen with the real key");
    let chats = store::load_chats(10).unwrap();
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].chat_id, "15550001111@s.whatsapp.net");
    assert_eq!(chats[0].name, name);
    assert_eq!(chats[0].last_ts, 1_700_000_000);
    assert_eq!(chats[0].unread, unread);
    let messages = store::load_messages("15550001111@s.whatsapp.net", 10).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].message_id, "MSG-PRIOR");
    assert_eq!(messages[0].text, "kept");
}

#[test]
fn wrong_key_rejects_existing_database_without_replacing_it() {
    let _guard = serial();
    let path = db_path("wrong-key");
    store::init(&path, KEY_A).expect("create encrypted store");
    let seeded = history_chunk(
        "15550001111@s.whatsapp.net",
        "Ada",
        "MSG-PRIOR",
        "kept",
        1_700_000_000,
    );
    store::ingest_history_sync(&seeded).expect("seed prior chat");
    let before = std::fs::read(&path).unwrap();

    let err = store::init(&path, KEY_B).expect_err("wrong key must fail closed");
    assert!(
        err.contains("store key rejected"),
        "unexpected error: {err}"
    );

    let after = std::fs::read(&path).unwrap();
    assert_eq!(after, before, "wrong key must not rewrite the database");
    assert_kept(&path, KEY_A, "Ada", 0);
}

#[test]
fn plaintext_sqlite_file_is_rejected() {
    let _guard = serial();
    let path = db_path("plaintext");
    std::fs::write(&path, b"SQLite format 3\0not a sqlcipher database").unwrap();
    let before = std::fs::read(&path).unwrap();

    let err = store::init(&path, KEY_A).expect_err("plaintext file must fail closed");
    assert!(
        err.contains("store key rejected") || err.contains("not a SQLCipher database"),
        "unexpected error: {err}"
    );

    let after = std::fs::read(&path).unwrap();
    assert_eq!(after, before, "rejected open must not rewrite the file");

    // Fail-closed is deterministic: the same plaintext file keeps being
    // rejected (and still not rewritten) on every open attempt.
    store::init(&path, KEY_A).expect_err("plaintext file must keep failing closed");
    assert_eq!(
        std::fs::read(&path).unwrap(),
        before,
        "repeated rejection must not rewrite the file"
    );
}

#[test]
fn truncated_history_chunk_leaves_prior_chats_intact() {
    let _guard = serial();
    let path = db_path("truncated-history");
    store::init(&path, KEY_A).expect("create encrypted store");
    let good = history_chunk(
        "15550001111@s.whatsapp.net",
        "Ada",
        "MSG-PRIOR",
        "kept",
        1_700_000_000,
    );
    let (chats, messages) = store::ingest_history_sync(&good).expect("good chunk applies");
    assert_eq!((chats, messages), (1, 1));

    let truncated = &good[..good.len() / 2];
    let err = store::ingest_history_sync(truncated).expect_err("truncated chunk must fail");
    assert!(err.contains("zlib"), "unexpected error: {err}");
    assert_kept(&path, KEY_A, "Ada", 0);

    let mut corrupt = good.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0xff;
    let err = store::ingest_history_sync(&corrupt).expect_err("corrupt chunk must fail");
    assert!(
        err.contains("zlib") || err.contains("history sync decode"),
        "unexpected error: {err}"
    );
    assert_kept(&path, KEY_A, "Ada", 0);
}
