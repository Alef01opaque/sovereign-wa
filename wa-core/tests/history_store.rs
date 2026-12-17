//! Headless integration tests for the SQLCipher store and HistorySync ingest.
//!
//! The store keeps a single process-global connection, so every test opens its
//! own database file and runs serially. Re-init replaces that connection.

use std::io::Write;
use std::sync::{Mutex, OnceLock};

use flate2::write::ZlibEncoder;
use flate2::Compression;
use wa_core::store;
use waproto::prelude::MessageField;
use waproto::whatsapp::{
    message, Conversation, HistorySync, HistorySyncMsg, Message, MessageKey, WebMessageInfo,
};

fn serial() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(())).lock().expect("test lock")
}

fn scratch_db(name: &str) -> String {
    let dir = std::env::temp_dir().join(format!(
        "wa-core-history-store-{}-{}",
        std::process::id(),
        name
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir");
    dir.join("store.db").to_string_lossy().into_owned()
}

fn key_hex(seed: u8) -> String {
    let bytes: Vec<u8> = (0..32).map(|i| seed.wrapping_add(i)).collect();
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn file_bytes(path: &str) -> Vec<u8> {
    std::fs::read(path).unwrap_or_default()
}

fn compress(sync: &HistorySync) -> Vec<u8> {
    let raw = waproto::codec::history_sync_to_vec(sync);
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&raw).expect("zlib write");
    encoder.finish().expect("zlib finish")
}

fn history_msg(id: &str, from_me: bool, ts_secs: u64, message: Message) -> HistorySyncMsg {
    let key = MessageKey::default()
        .with_id(id)
        .with_from_me(from_me);
    let info = WebMessageInfo::default()
        .with_message_timestamp(ts_secs);
    let mut info = info;
    info.key = MessageField::some(key);
    info.message = MessageField::some(message);
    let mut wrapped = HistorySyncMsg::default();
    wrapped.message = MessageField::some(info);
    wrapped
}

fn conversation(
    id: &str,
    name: &str,
    last_ts_secs: u64,
    unread: u32,
    messages: Vec<HistorySyncMsg>,
) -> Conversation {
    let mut conv = Conversation::default()
        .with_name(name)
        .with_last_msg_timestamp(last_ts_secs)
        .with_unread_count(unread);
    conv.id = id.to_string();
    conv.messages = messages;
    conv
}

fn extended_text(text: &str) -> Message {
    let mut message = Message::default();
    message.extended_text_message = MessageField::some(
        message::ExtendedTextMessage::default().with_text(text),
    );
    message
}

fn image_caption(caption: &str) -> Message {
    let mut message = Message::default();
    message.image_message = MessageField::some(
        message::ImageMessage::default().with_caption(caption),
    );
    message
}

fn plain_text(text: &str) -> Message {
    Message::default().with_conversation(text)
}

fn sample_sync() -> HistorySync {
    let mut sync = HistorySync::default();
    sync.conversations = vec![
        conversation(
            "15551212@s.whatsapp.net",
            "Ada",
            1_700_000_100,
            2,
            vec![
                history_msg("m-ext", false, 1_700_000_050, extended_text("see you there")),
                history_msg("m-img", false, 1_700_000_100, image_caption("sunset")),
            ],
        ),
        conversation(
            "15553434@s.whatsapp.net",
            "Bea",
            1_700_000_200,
            1,
            vec![history_msg(
                "m-one",
                true,
                1_700_000_200,
                plain_text("on my way"),
            )],
        ),
    ];
    sync
}

fn one_message_sync() -> HistorySync {
    let mut sync = HistorySync::default();
    sync.conversations = vec![conversation(
        "15551212@s.whatsapp.net",
        "Ada",
        1_700_000_100,
        2,
        vec![history_msg(
            "m-ext",
            false,
            1_700_000_050,
            extended_text("see you there"),
        )],
    )];
    sync
}

fn followup_sync() -> HistorySync {
    let mut sync = HistorySync::default();
    sync.conversations = vec![conversation(
        "15551212@s.whatsapp.net",
        "Ada",
        1_700_000_300,
        3,
        vec![history_msg(
            "m-new",
            false,
            1_700_000_300,
            plain_text("one more"),
        )],
    )];
    sync
}

#[test]
fn roundtrip_records_chat_and_message() {
    let _guard = serial();
    let path = scratch_db("roundtrip");
    store::init(&path, &key_hex(0x11)).expect("init");

    store::record_message(
        "15550000@s.whatsapp.net",
        "msg-1",
        1_700_000_000_123,
        false,
        "hello store",
    )
    .expect("record");

    let chats = store::load_chats(10).expect("load chats");
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].chat_id, "15550000@s.whatsapp.net");
    assert_eq!(chats[0].last_ts, 1_700_000_000_123);
    assert_eq!(chats[0].unread, 1);

    let messages = store::load_messages("15550000@s.whatsapp.net", 10)
        .expect("load messages");
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].message_id, "msg-1");
    assert_eq!(messages[0].text, "hello store");
    assert_eq!(messages[0].ts, 1_700_000_000_123);
    assert!(!messages[0].from_me);
}

#[test]
fn history_sync_ingest_is_idempotent() {
    let _guard = serial();
    let path = scratch_db("idempotent");
    store::init(&path, &key_hex(0x22)).expect("init");

    let chunk = compress(&one_message_sync());
    let first = store::ingest_history_sync(&chunk).expect("first ingest");
    assert_eq!(first, (1, 1));
    let second = store::ingest_history_sync(&chunk).expect("second ingest");
    assert_eq!(second, (1, 1));

    let chats = store::load_chats(10).expect("chats");
    assert_eq!(chats.len(), 1);
    assert_eq!(chats[0].chat_id, "15551212@s.whatsapp.net");
    assert_eq!(chats[0].name, "Ada");
    assert_eq!(chats[0].last_ts, 1_700_000_100);
    assert_eq!(chats[0].unread, 2);

    let messages = store::load_messages("15551212@s.whatsapp.net", 10)
        .expect("messages");
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].message_id, "m-ext");
    assert_eq!(messages[0].text, "see you there");
    assert_eq!(messages[0].ts, 1_700_000_050_000);
    assert!(!messages[0].from_me);
}

#[test]
fn wrong_key_and_plaintext_fail_closed() {
    let _guard = serial();
    let path = scratch_db("fail-closed");
    let key_a = key_hex(0x33);
    store::init(&path, &key_a).expect("init with key A");
    store::record_message("c", "m", 10, true, "kept").expect("seed");
    let before = file_bytes(&path);

    let err = store::init(&path, &key_hex(0x44)).expect_err("wrong key must fail");
    assert!(!err.is_empty(), "error must explain the failure: {err}");
    assert_eq!(
        file_bytes(&path),
        before,
        "wrong key must not replace the database"
    );

    // The failed open must not have swapped the live connection: key A still reads.
    store::init(&path, &key_a).expect("reopen with key A");
    let messages = store::load_messages("c", 10).expect("still readable");
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].text, "kept");

    let plain = scratch_db("plaintext");
    std::fs::write(&plain, b"this is not a sqlcipher database").expect("write plaintext");
    let plain_before = file_bytes(&plain);
    let err = store::init(&plain, &key_a).expect_err("plaintext must fail");
    assert!(!err.is_empty());
    assert_eq!(file_bytes(&plain), plain_before);
}

#[test]
fn synthetic_history_sync_ingests_texts_then_one_more() {
    let _guard = serial();
    let path = scratch_db("synthetic");
    store::init(&path, &key_hex(0x55)).expect("init");

    let (chats_n, messages_n) =
        store::ingest_history_sync(&compress(&sample_sync())).expect("ingest");
    assert_eq!((chats_n, messages_n), (2, 3));

    let chats = store::load_chats(10).expect("chats");
    assert_eq!(chats.len(), 2);
    let ada = chats.iter().find(|c| c.chat_id == "15551212@s.whatsapp.net").expect("ada");
    assert_eq!(ada.name, "Ada");
    assert_eq!(ada.last_ts, 1_700_000_100);
    assert_eq!(ada.unread, 2);
    let bea = chats.iter().find(|c| c.chat_id == "15553434@s.whatsapp.net").expect("bea");
    assert_eq!(bea.name, "Bea");
    assert_eq!(bea.last_ts, 1_700_000_200);
    assert_eq!(bea.unread, 1);

    let ada_msgs = store::load_messages("15551212@s.whatsapp.net", 10).expect("ada msgs");
    assert_eq!(ada_msgs.len(), 2);
    assert_eq!(ada_msgs[0].message_id, "m-ext");
    assert_eq!(ada_msgs[0].text, "see you there");
    assert_eq!(ada_msgs[0].ts, 1_700_000_050_000);
    assert!(!ada_msgs[0].from_me);
    assert_eq!(ada_msgs[1].message_id, "m-img");
    assert_eq!(ada_msgs[1].text, "sunset");
    assert_eq!(ada_msgs[1].ts, 1_700_000_100_000);

    let bea_msgs = store::load_messages("15553434@s.whatsapp.net", 10).expect("bea msgs");
    assert_eq!(bea_msgs.len(), 1);
    assert_eq!(bea_msgs[0].text, "on my way");
    assert_eq!(bea_msgs[0].ts, 1_700_000_200_000);
    assert!(bea_msgs[0].from_me);

    let (chats_n, messages_n) =
        store::ingest_history_sync(&compress(&followup_sync())).expect("follow-up");
    assert_eq!((chats_n, messages_n), (1, 1));

    let chats = store::load_chats(10).expect("chats after follow-up");
    assert_eq!(chats.len(), 2, "follow-up updates an existing chat, not a new one");
    let ada = chats.iter().find(|c| c.chat_id == "15551212@s.whatsapp.net").expect("ada");
    assert_eq!(ada.last_ts, 1_700_000_300);
    assert_eq!(ada.unread, 3);
    let ada_msgs = store::load_messages("15551212@s.whatsapp.net", 10).expect("ada msgs");
    assert_eq!(ada_msgs.len(), 3, "exactly one new message");
    assert_eq!(ada_msgs[2].message_id, "m-new");
    assert_eq!(ada_msgs[2].text, "one more");
    assert_eq!(ada_msgs[2].ts, 1_700_000_300_000);
}

#[test]
fn corrupt_input_returns_err_and_store_stays_usable() {
    let _guard = serial();
    let path = scratch_db("corrupt");
    store::init(&path, &key_hex(0x66)).expect("init");
    store::record_message("c", "m", 42, false, "still here").expect("seed");

    let garbage: Vec<u8> = (0u8..64).map(|i| i.wrapping_mul(7)).collect();
    let err = store::ingest_history_sync(&garbage).expect_err("garbage must fail");
    assert!(!err.is_empty());

    let chats = store::load_chats(10).expect("load after corrupt ingest");
    assert_eq!(chats.len(), 1);
    let messages = store::load_messages("c", 10).expect("messages still load");
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].text, "still here");
    assert_eq!(messages[0].ts, 42);
}
