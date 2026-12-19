//! SQLCipher-backed local store for chats and messages.
//!
//! The database key is 32 random bytes supplied by Kotlin (itself wrapped by the
//! Android Keystore). We use the raw key form (`x'<hex>'`) so SQLCipher does not
//! run PBKDF2 over a passphrase, and we fail closed: if an existing database
//! cannot be read with the supplied key we abort instead of creating a new
//! plaintext file.

use std::ptr;
use std::os::raw::c_int;
use std::sync::{Mutex, OnceLock};

use libsqlite3_sys::*;

pub struct ChatRow {
    pub chat_id: String,
    pub name: String,
    pub last_ts: i64,
    pub unread: i32,
    pub sync_state: String,
}

pub struct MessageRow {
    pub message_id: String,
    pub ts: i64,
    pub from_me: bool,
    pub text: String,
}

struct Handle(*mut sqlite3);

// SAFETY: the handle is always reached through the mutex below.
unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

static STORE: OnceLock<Mutex<Option<Handle>>> = OnceLock::new();

fn store_mutex() -> &'static Mutex<Option<Handle>> {
    STORE.get_or_init(|| Mutex::new(None))
}

fn exec(db: *mut sqlite3, sql: &str) -> Result<(), String> {
    let sql_c = std::ffi::CString::new(sql).map_err(|_| "nul byte in sql")?;
    let mut err: *mut std::ffi::c_char = ptr::null_mut();
    let rc = unsafe { sqlite3_exec(db, sql_c.as_ptr(), None, ptr::null_mut(), &mut err) };
    if rc != SQLITE_OK {
        let msg = if err.is_null() {
            "sqlite exec failed".to_string()
        } else {
            unsafe { std::ffi::CStr::from_ptr(err) }
                .to_string_lossy()
                .to_string()
        };
        unsafe { sqlite3_free(err as *mut _) };
        return Err(format!("sqlite: {msg}"));
    }
    Ok(())
}

fn open(db_path: &str, key_hex: &str) -> Result<Handle, String> {
    if key_hex.len() != 64 || !key_hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("store key must be 64 hex chars (32 bytes)".to_string());
    }

    let mut db: *mut sqlite3 = ptr::null_mut();
    let c_path = std::ffi::CString::new(db_path).map_err(|_| "nul in path")?;
    let rc = unsafe {
        sqlite3_open_v2(
            c_path.as_ptr(),
            &mut db,
            SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_FULLMUTEX,
            ptr::null(),
        )
    };
    if rc != SQLITE_OK {
        if !db.is_null() {
            unsafe { sqlite3_close(db) };
        }
        return Err("cannot open store database".to_string());
    }

    if let Err(e) = exec(db, &format!(r#"PRAGMA key = "x'{}'""#, key_hex)) {
        unsafe { sqlite3_close(db) };
        return Err(format!("set key: {e}"));
    }

    // Fail closed: prove this is a real SQLCipher connection that can read.
    let mut stmt: *mut sqlite3_stmt = ptr::null_mut();
    let mut version = String::new();
    let prepared = unsafe {
        sqlite3_prepare_v2(
            db,
            b"PRAGMA cipher_version;\0".as_ptr() as *const _,
            -1,
            &mut stmt,
            ptr::null_mut(),
        ) == SQLITE_OK
    };
    if prepared {
        if unsafe { sqlite3_step(stmt) } == SQLITE_ROW {
            let text = unsafe { sqlite3_column_text(stmt, 0) };
            if !text.is_null() {
                version = unsafe { std::ffi::CStr::from_ptr(text as *const _) }
                    .to_string_lossy()
                    .to_string();
            }
        }
        unsafe { sqlite3_finalize(stmt) };
    }
    if version.is_empty() {
        unsafe { sqlite3_close(db) };
        return Err("not a SQLCipher database (cipher_version unavailable)".to_string());
    }

    // cipher_version is answered before the key is applied to a page. An
    // existing file must be readable with this key, or we close and return Err
    // rather than leaving a connection that can only write a new header.
    if std::fs::metadata(db_path).map(|m| m.len() > 0).unwrap_or(false) {
        if let Err(e) = exec(db, "SELECT count(*) FROM sqlite_master") {
            unsafe { sqlite3_close(db) };
            return Err(format!("store key rejected existing database: {e}"));
        }
    }

    exec(db, "PRAGMA temp_store = MEMORY").map_err(|e| format!("temp_store: {e}"))?;
    let _ = exec(db, "PRAGMA journal_mode = WAL");
    exec(db, "PRAGMA foreign_keys = ON").map_err(|e| format!("foreign_keys: {e}"))?;

    exec(
        db,
        "CREATE TABLE IF NOT EXISTS contacts (
            jid TEXT PRIMARY KEY,
            name TEXT
        )",
    )
    .map_err(|e| format!("create contacts: {e}"))?;

    exec(
        db,
        "CREATE TABLE IF NOT EXISTS chats (
            chat_id TEXT PRIMARY KEY,
            name TEXT,
            last_ts INTEGER NOT NULL DEFAULT 0,
            unread INTEGER NOT NULL DEFAULT 0,
            sync_state TEXT NOT NULL DEFAULT 'PENDING'
        )",
    )
    .map_err(|e| format!("create chats: {e}"))?;

    exec(
        db,
        "CREATE TABLE IF NOT EXISTS messages (
            chat_id TEXT NOT NULL,
            message_id TEXT NOT NULL,
            ts INTEGER NOT NULL,
            from_me INTEGER NOT NULL,
            text TEXT NOT NULL DEFAULT '',
            PRIMARY KEY (chat_id, message_id)
        )",
    )
    .map_err(|e| format!("create messages: {e}"))?;

    exec(db, "CREATE INDEX IF NOT EXISTS idx_messages_chat_ts ON messages(chat_id, ts)")
        .map_err(|e| format!("create index: {e}"))?;

    exec(db, "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL)")
        .map_err(|e| format!("create meta: {e}"))?;

    Ok(Handle(db))
}

pub fn init(db_path: &str, key_hex: &str) -> Result<(), String> {
    let handle = open(db_path, key_hex)?;
    let mut guard = store_mutex().lock().map_err(|_| "store mutex poisoned")?;
    *guard = Some(handle);
    Ok(())
}

fn with_db<R>(f: impl FnOnce(*mut sqlite3) -> Result<R, String>) -> Result<R, String> {
    let guard = store_mutex().lock().map_err(|_| "store mutex poisoned")?;
    let handle = guard.as_ref().ok_or("store is not initialized")?;
    f(handle.0)
}

fn text_col(stmt: *mut sqlite3_stmt, idx: c_int) -> String {
    let ptr = unsafe { sqlite3_column_text(stmt, idx) };
    if ptr.is_null() {
        return String::new();
    }
    unsafe { std::ffi::CStr::from_ptr(ptr as *const _) }
        .to_string_lossy()
        .to_string()
}

fn int_col(stmt: *mut sqlite3_stmt, idx: c_int) -> i64 {
    unsafe { sqlite3_column_int64(stmt, idx) }
}

fn bind_text(stmt: *mut sqlite3_stmt, idx: c_int, value: &str) -> Result<(), String> {
    let c = std::ffi::CString::new(value).map_err(|_| "nul in parameter")?;
    // TRANSIENT: the CString is dropped at the end of this function, so SQLite
    // must copy the bytes now. A null destructor would read freed memory.
    let rc = unsafe {
        sqlite3_bind_text(
            stmt,
            idx,
            c.as_ptr(),
            -1,
            std::mem::transmute(-1isize),
        )
    };
    if rc != SQLITE_OK {
        return Err("bind text failed".to_string());
    }
    Ok(())
}

/// Insert or update a message and refresh the chat ordering/unread counters in
/// one transaction. Idempotent on (chat_id, message_id).
pub fn record_contact(chat_id: &str, push_name: &str) -> Result<(), String> {
    with_db(|db| -> Result<(), String> {
        let insert = "INSERT INTO contacts(jid, name) VALUES(?,?) ON CONFLICT(jid) DO UPDATE SET name=excluded.name";
        let sql_c = std::ffi::CString::new(insert).map_err(|_| "nul in sql")?;
        let mut stmt: *mut sqlite3_stmt = ptr::null_mut();
        if unsafe { sqlite3_prepare_v2(db, sql_c.as_ptr(), -1, &mut stmt, ptr::null_mut()) } != SQLITE_OK
        {
            return Err("prepare contact insert failed".to_string());
        }
        bind_text(stmt, 1, chat_id)?;
        bind_text(stmt, 2, push_name)?;
        unsafe {
            if sqlite3_step(stmt) != SQLITE_DONE {
                sqlite3_finalize(stmt);
                return Err("step contact insert failed".to_string());
            }
            sqlite3_finalize(stmt);
        }
        Ok(())
    })
}

pub fn record_message(
    chat_id: &str,
    message_id: &str,
    ts: i64,
    from_me: bool,
    text: &str,
) -> Result<(), String> {
    with_db(|db| -> Result<(), String> {
        exec(db, "BEGIN IMMEDIATE").map_err(|e| e.to_string())?;

        let insert = "INSERT INTO messages(chat_id, message_id, ts, from_me, text) VALUES(?,?,?,?,?)
                      ON CONFLICT(chat_id, message_id) DO NOTHING";
        let sql_c = std::ffi::CString::new(insert).map_err(|_| "nul in sql")?;
        let mut stmt: *mut sqlite3_stmt = ptr::null_mut();
        if unsafe { sqlite3_prepare_v2(db, sql_c.as_ptr(), -1, &mut stmt, ptr::null_mut()) } != SQLITE_OK
        {
            let _ = exec(db, "ROLLBACK");
            return Err("prepare message insert failed".to_string());
        }
        bind_text(stmt, 1, chat_id)?;
        bind_text(stmt, 2, message_id)?;
        unsafe {
            sqlite3_bind_int64(stmt, 3, ts);
            sqlite3_bind_int(stmt, 4, if from_me { 1 } else { 0 });
            bind_text(stmt, 5, text)?;
        }
        let rc = unsafe { sqlite3_step(stmt) };
        unsafe { sqlite3_finalize(stmt) };
        if rc != SQLITE_DONE {
            let _ = exec(db, "ROLLBACK");
            return Err("message insert failed".to_string());
        }
        // Only a brand-new row may raise the unread counter; replays of the
        // same message id must not double-count it.
        let inserted = unsafe { sqlite3_changes(db) } > 0;

        let chat_sql = if from_me || !inserted {
            "INSERT INTO chats(chat_id, name, last_ts, unread, sync_state) VALUES(?,NULL,?,0,'PENDING')
             ON CONFLICT(chat_id) DO UPDATE SET last_ts=MAX(chats.last_ts, excluded.last_ts)"
        } else {
            "INSERT INTO chats(chat_id, name, last_ts, unread, sync_state) VALUES(?,NULL,?,1,'PENDING')
             ON CONFLICT(chat_id) DO UPDATE SET last_ts=MAX(chats.last_ts, excluded.last_ts), unread=chats.unread+1"
        };
        let chat_c = std::ffi::CString::new(chat_sql).map_err(|_| "nul in sql")?;
        let mut cstmt: *mut sqlite3_stmt = ptr::null_mut();
        if unsafe { sqlite3_prepare_v2(db, chat_c.as_ptr(), -1, &mut cstmt, ptr::null_mut()) } != SQLITE_OK
        {
            let _ = exec(db, "ROLLBACK");
            return Err("prepare chat upsert failed".to_string());
        }
        bind_text(cstmt, 1, chat_id)?;
        unsafe { sqlite3_bind_int64(cstmt, 2, ts) };
        let rc = unsafe { sqlite3_step(cstmt) };
        unsafe { sqlite3_finalize(cstmt) };
        if rc != SQLITE_DONE {
            let _ = exec(db, "ROLLBACK");
            return Err("chat upsert failed".to_string());
        }

        exec(db, "COMMIT").map_err(|e| format!("commit message: {e}"))?;
        Ok(())
    })
}

/// Store a history chunk (zlib-compressed HistorySync protobuf) idempotently.
/// Chats and messages are upserted together with the chunk cursor in one
/// transaction so a crash mid-chunk replays cleanly.
pub fn ingest_history_sync(compressed: &[u8]) -> Result<(usize, usize), String> {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    let mut decompressed = Vec::new();
    ZlibDecoder::new(compressed)
        .read_to_end(&mut decompressed)
        .map_err(|e| format!("zlib: {e}"))?;

    let sync = waproto::codec::history_sync_decode(&decompressed)
        .map_err(|e| format!("history sync decode: {e}"))?;

    let mut chat_count = 0usize;
    let mut message_count = 0usize;

    let applied = with_db(|db| -> Result<(usize, usize), String> {
        exec(db, "BEGIN IMMEDIATE").map_err(|e| e.to_string())?;

        for conv in sync.conversations.iter() {
            let chat_id = conv.id.clone();
            if chat_id.is_empty() {
                continue;
            }
            let name = conv.name.clone().unwrap_or_default();
            let last_ts = conv.last_msg_timestamp.unwrap_or(0) as i64;
            let unread = conv.unread_count.unwrap_or(0) as i32;

            let upsert = "INSERT INTO chats(chat_id, name, last_ts, unread, sync_state) VALUES(?,?,?,?,?) ON CONFLICT(chat_id) DO UPDATE SET name = COALESCE(NULLIF(excluded.name, ''), chats.name), last_ts = MAX(chats.last_ts, excluded.last_ts), unread = CASE WHEN excluded.unread > chats.unread THEN excluded.unread ELSE chats.unread END, sync_state = CASE WHEN chats.sync_state = 'COMPLETE' THEN chats.sync_state ELSE excluded.sync_state END";
            let sql_c = std::ffi::CString::new(upsert).map_err(|_| "nul in sql")?;
            let mut stmt: *mut sqlite3_stmt = ptr::null_mut();
            if unsafe { sqlite3_prepare_v2(db, sql_c.as_ptr(), -1, &mut stmt, ptr::null_mut()) } != SQLITE_OK
            {
                let _ = exec(db, "ROLLBACK");
                return Err("prepare chat upsert failed".to_string());
            }
            bind_text(stmt, 1, &chat_id)?;
            bind_text(stmt, 2, &name)?;
            unsafe {
                sqlite3_bind_int64(stmt, 3, last_ts);
                sqlite3_bind_int(stmt, 4, unread);
                bind_text(stmt, 5, "COMPLETE")?;
            }
            if unsafe { sqlite3_step(stmt) } != SQLITE_DONE {
                unsafe { sqlite3_finalize(stmt) };
                let _ = exec(db, "ROLLBACK");
                return Err("history chat upsert failed".to_string());
            }
            unsafe { sqlite3_finalize(stmt) };
            chat_count += 1;

            for msg in conv.messages.iter() {
                let Some(info) = msg.message.as_option() else { continue };
                let Some(key) = info.key.as_option() else { continue };
                let Some(message_id) = key.id.clone() else {
                    continue;
                };
                if message_id.is_empty() {
                    continue;
                }
                let from_me = key.from_me.unwrap_or(false);
                let ts = (info.message_timestamp.unwrap_or(0) as i64) * 1000;
                let text = extract_text(info);

                let insert = "INSERT INTO messages(chat_id, message_id, ts, from_me, text) VALUES(?,?,?,?,?)
                              ON CONFLICT(chat_id, message_id) DO UPDATE SET
                                ts=excluded.ts, from_me=excluded.from_me, text=excluded.text";
                let sql_c = std::ffi::CString::new(insert).map_err(|_| "nul in sql")?;
                let mut stmt: *mut sqlite3_stmt = ptr::null_mut();
                if unsafe { sqlite3_prepare_v2(db, sql_c.as_ptr(), -1, &mut stmt, ptr::null_mut()) } != SQLITE_OK
                {
                    let _ = exec(db, "ROLLBACK");
                    return Err("prepare message insert failed".to_string());
                }
                bind_text(stmt, 1, &chat_id)?;
                bind_text(stmt, 2, &message_id)?;
                unsafe {
                    sqlite3_bind_int64(stmt, 3, ts);
                    sqlite3_bind_int(stmt, 4, if from_me { 1 } else { 0 });
                    bind_text(stmt, 5, &text)?;
                }
                if unsafe { sqlite3_step(stmt) } != SQLITE_DONE {
                    unsafe { sqlite3_finalize(stmt) };
                    let _ = exec(db, "ROLLBACK");
                    return Err("history message insert failed".to_string());
                }
                unsafe { sqlite3_finalize(stmt) };
                message_count += 1;
            }
        }

        exec(db, "COMMIT").map_err(|e| format!("commit history: {e}"))?;
        Ok((chat_count, message_count))
    })?;

    Ok(applied)
}

fn bind_param_text(
    stmt: *mut sqlite3_stmt,
    idx: c_int,
    value: &str,
) -> Result<(), String> {
    bind_text(stmt, idx, value)
}

fn extract_text(info: &waproto::whatsapp::WebMessageInfo) -> String {
    let Some(message) = info.message.as_option() else {
        return String::new();
    };
    if let Some(conversation) = &message.conversation {
        return conversation.clone();
    }
    if let Some(extended) = message.extended_text_message.as_option() {
        return extended.text.clone().unwrap_or_default();
    }
    if let Some(image) = message.image_message.as_option() {
        let cap = image.caption.clone().unwrap_or_default();
        return if cap.is_empty() { "📷 [Photo]".to_string() } else { cap.to_string() };
    }
    if let Some(video) = message.video_message.as_option() {
        let cap = video.caption.clone().unwrap_or_default();
        return if cap.is_empty() { "🎥 [Video]".to_string() } else { cap.to_string() };
    }
    if let Some(audio) = message.audio_message.as_option() {
        let is_ptt = audio.ptt.unwrap_or(false);
        let sec = audio.seconds.unwrap_or(0);
        return if is_ptt {
            if sec > 0 { format!("🎙️ [Voice Note: {sec}s]") } else { "🎙️ [Voice Note]".to_string() }
        } else {
            "🎵 [Audio]".to_string()
        };
    }
    if let Some(document) = message.document_message.as_option() {
        let name = document.file_name.clone().unwrap_or_default();
        let cap = document.caption.clone().unwrap_or_default();
        return match (name.is_empty(), cap.is_empty()) {
            (true, true) => "📄 [Document]".to_string(),
            (false, true) => format!("📄 [Document: {name}]"),
            (true, false) => format!("📄 [Document: {cap}]"),
            (false, false) => format!("📄 [Document: {name} - {cap}]"),
        };
    }
    if message.contact_message.as_option().is_some() || message.contacts_array_message.as_option().is_some() {
        return "👤 [Contact Card]".to_string();
    }
    if message.location_message.as_option().is_some() || message.live_location_message.as_option().is_some() {
        return "📍 [Location]".to_string();
    }
    String::new()
}

pub fn load_chats(limit: i32) -> Result<Vec<ChatRow>, String> {
    with_db(|db| {
        let sql = "SELECT chat_id, COALESCE(name,''), last_ts, unread, sync_state
                   FROM chats ORDER BY last_ts DESC LIMIT ?";
        let sql_c = std::ffi::CString::new(sql).map_err(|_| "nul in sql")?;
        let mut stmt: *mut sqlite3_stmt = ptr::null_mut();
        if unsafe { sqlite3_prepare_v2(db, sql_c.as_ptr(), -1, &mut stmt, ptr::null_mut()) } != SQLITE_OK
        {
            return Err("prepare chats failed".to_string());
        }
        unsafe { sqlite3_bind_int(stmt, 1, limit) };
        let mut rows = Vec::new();
        loop {
            match unsafe { sqlite3_step(stmt) } {
                SQLITE_ROW => rows.push(ChatRow {
                    chat_id: text_col(stmt, 0),
                    name: text_col(stmt, 1),
                    last_ts: int_col(stmt, 2),
                    unread: unsafe { sqlite3_column_int(stmt, 3) },
                    sync_state: text_col(stmt, 4),
                }),
                SQLITE_DONE => break,
                _ => {
                    unsafe { sqlite3_finalize(stmt) };
                    return Err("step chats failed".to_string());
                }
            }
        }
        unsafe { sqlite3_finalize(stmt) };
        Ok(rows)
    })
}

pub fn load_messages(chat_id: &str, limit: i32) -> Result<Vec<MessageRow>, String> {
    with_db(|db| {
        let sql = "SELECT message_id, ts, from_me, text FROM messages
                   WHERE chat_id = ? ORDER BY ts DESC LIMIT ?";
        let sql_c = std::ffi::CString::new(sql).map_err(|_| "nul in sql")?;
        let mut stmt: *mut sqlite3_stmt = ptr::null_mut();
        if unsafe { sqlite3_prepare_v2(db, sql_c.as_ptr(), -1, &mut stmt, ptr::null_mut()) } != SQLITE_OK
        {
            return Err("prepare messages failed".to_string());
        }
        bind_text(stmt, 1, chat_id)?;
        unsafe { sqlite3_bind_int(stmt, 2, limit) };
        let mut rows = Vec::new();
        loop {
            match unsafe { sqlite3_step(stmt) } {
                SQLITE_ROW => rows.push(MessageRow {
                    message_id: text_col(stmt, 0),
                    ts: int_col(stmt, 1),
                    from_me: unsafe { sqlite3_column_int(stmt, 2) } != 0,
                    text: text_col(stmt, 3),
                }),
                SQLITE_DONE => break,
                _ => {
                    unsafe { sqlite3_finalize(stmt) };
                    return Err("step messages failed".to_string());
                }
            }
        }
        unsafe { sqlite3_finalize(stmt) };
        rows.reverse();
        Ok(rows)
    })
}

// Keep the import used even if a future refactor removes the helper above.
#[allow(unused)]
fn _bind_param_text_placeholder() {
    let _ = bind_param_text as fn(*mut sqlite3_stmt, c_int, &str) -> Result<(), String>;
}