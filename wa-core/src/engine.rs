//! WhatsApp multi-device engine: builds the real `Bot`, drives pairing QR and
//! incoming messages, and bridges them to Kotlin over a bounded channel.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::runtime::{Builder, Runtime};
use tokio::sync::mpsc;
use whatsapp_rust::pair_code::PairCodeOptions;
use whatsapp_rust::prelude::*;

use crate::store;

#[derive(Debug)]
pub enum EngineEvent {
    Qr(String),
    PairCode(String),
    Connected,
    Message {
        id: String,
        jid: String,
        text: String,
        ts: u64,
        from_me: bool,
    },
    LoggedOut(String),
    Error(String),
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
static TX: OnceLock<Mutex<mpsc::Sender<EngineEvent>>> = OnceLock::new();
static RX: OnceLock<Mutex<mpsc::Receiver<EngineEvent>>> = OnceLock::new();
static CLIENT: OnceLock<Arc<OnceLock<Arc<Client>>>> = OnceLock::new();
static RUNNING: AtomicBool = AtomicBool::new(false);
static CONNECTED: AtomicBool = AtomicBool::new(false);
static HANDLE: OnceLock<Mutex<Option<tokio::task::JoinHandle<()>>>> = OnceLock::new();

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn init() -> Result<(), String> {
    if RUNTIME.get().is_some() {
        return Ok(());
    }
    let rt = Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("wa-core-async")
        .enable_all()
        .build()
        .map_err(|e| format!("runtime build failed: {e}"))?;

    let (tx, rx) = mpsc::channel::<EngineEvent>(256);

    let _ = RUNTIME.set(rt);
    let _ = TX.set(Mutex::new(tx));
    let _ = RX.set(Mutex::new(rx));
    let _ = CLIENT.set(Arc::new(OnceLock::new()));
    let _ = HANDLE.set(Mutex::new(None));
    Ok(())
}

pub enum LinkMode {
    Qr,
    PairCode(String),
}

fn spawn_engine(db_path: String, mode: LinkMode) -> Result<(), String> {
    let rt = RUNTIME.get().ok_or("runtime not initialized")?;

    if RUNNING.swap(true, Ordering::SeqCst) {
        // Restart requested: stop the previous session and rebuild it so a
        // fresh pairing payload is issued when the stored session is gone.
        if let Some(cell) = HANDLE.get() {
            if let Ok(guard) = cell.lock() {
                if let Some(handle) = guard.as_ref() {
                    handle.abort();
                }
            }
        }
    }

    let tx = TX
        .get()
        .and_then(|cell| cell.lock().ok())
        .ok_or("channel not initialized")?
        .clone();

    let handle = rt.spawn(async move {
        run_engine(db_path, mode, tx).await;
    });

    if let Some(cell) = HANDLE.get() {
        if let Ok(mut guard) = cell.lock() {
            *guard = Some(handle);
        }
    }
    Ok(())
}

pub fn start(db_path: String) -> Result<(), String> {
    spawn_engine(db_path, LinkMode::Qr)
}

pub fn start_pair_code(db_path: String, phone_number: String) -> Result<(), String> {
    spawn_engine(db_path, LinkMode::PairCode(phone_number))
}

/// Open the encrypted local store. Called from Kotlin with the Keystore-wrapped
/// (and now unwrapped) DB key before any engine start.
pub fn init_store(db_path: String, key_hex: String) -> Result<(), String> {
    store::init(&db_path, &key_hex)
}

pub fn load_chats(limit: i32) -> Result<String, String> {
    let rows = store::load_chats(limit)?;
    let value: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|c| {
            serde_json::json!({
                "jid": c.chat_id,
                "name": c.name,
                "last_ts": c.last_ts,
                "unread": c.unread,
                "sync_state": c.sync_state,
            })
        })
        .collect();
    serde_json::to_string(&value).map_err(|e| format!("json: {e}"))
}

pub fn load_messages(chat_id: String, limit: i32) -> Result<String, String> {
    let rows = store::load_messages(&chat_id, limit)?;
    let value: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|m| {
            serde_json::json!({
                "id": m.message_id,
                "text": m.text,
                "ts": m.ts,
                "is_from_me": m.from_me,
            })
        })
        .collect();
    serde_json::to_string(&value).map_err(|e| format!("json: {e}"))
}

struct HistoryCapture;

#[async_trait::async_trait]
impl whatsapp_rust::HistorySyncCaptureHook for HistoryCapture {
    async fn on_history_sync(
        &self,
        _client: std::sync::Arc<Client>,
        _message_id: &str,
        _sync_type: Option<waproto::whatsapp::message::HistorySyncType>,
        compressed: &[u8],
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        store::ingest_history_sync(compressed)
            .map(|_| ())
            .map_err(|e| -> Box<dyn std::error::Error + Send + Sync> {
                Box::new(std::io::Error::new(std::io::ErrorKind::Other, e))
            })
    }
}

pub fn poll_event() -> Option<String> {
    let mut rx = RX.get()?.lock().ok()?;
    match rx.try_recv() {
        Ok(ev) => Some(event_to_json(&ev)),
        Err(_) => None,
    }
}

pub fn send_message(jid: &str, text: &str) -> Result<(), String> {
    let rt = RUNTIME.get().ok_or("runtime not initialized")?;
    let slot = CLIENT.get().ok_or("client not initialized")?;

    rt.block_on(async move {
        let client = slot
            .get()
            .cloned()
            .ok_or("engine is not connected yet")?;
        let chat: Jid = jid
            .parse()
            .map_err(|e| format!("invalid jid '{jid}': {e}"))?;
        let result = client
            .send_text(&chat, text)
            .await
            .map_err(|e| format!("send failed: {e}"))?;
        // Persist only after the server accepted the message, using its id.
        let msg_id = result.message_id.to_string();
        let _ = store::record_message(jid, &msg_id, now_millis() as i64, true, text);
        Ok(())
    })
}

pub fn connected() -> bool {
    CONNECTED.load(Ordering::SeqCst)
}

pub fn disconnect() {
    CONNECTED.store(false, Ordering::SeqCst);
    RUNNING.store(false, Ordering::SeqCst);
    if let Some(cell) = HANDLE.get() {
        if let Ok(guard) = cell.lock() {
            if let Some(handle) = guard.as_ref() {
                handle.abort();
            }
        }
    }
}

pub fn push_error(message: String) -> Result<(), String> {
    let tx = TX
        .get()
        .and_then(|cell| cell.lock().ok())
        .ok_or("channel not initialized")?;
    tx.try_send(EngineEvent::Error(message))
        .map_err(|e| format!("cannot emit error event: {e}"))
}

async fn run_engine(db_path: String, mode: LinkMode, tx: mpsc::Sender<EngineEvent>) {
    // Use the same client slot the event handler publishes to, so sends and
    // the receive path share one live client.
    let client_slot = match CLIENT.get().cloned() {
        Some(slot) => slot,
        None => {
            let _ = tx.send(EngineEvent::Error("client slot not initialized".to_string())).await;
            return;
        }
    };

    if let Err(err) = run_engine_inner(db_path, mode, tx.clone(), client_slot).await {
        let _ = tx.send(EngineEvent::Error(format!("engine stopped: {err}"))).await;
    }
}

async fn run_engine_inner(
    db_path: String,
    mode: LinkMode,
    tx: mpsc::Sender<EngineEvent>,
    client_slot: Arc<OnceLock<Arc<Client>>>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let store = SqliteStore::open(&db_path).await?;

    let builder = Bot::builder().with_backend(store);
    let builder = match mode {
        LinkMode::Qr => builder,
        LinkMode::PairCode(phone_number) => builder.with_pair_code(PairCodeOptions {
            phone_number,
            ..Default::default()
        }),
    };

    let bot = builder
        .on_qr_code({
            let tx = tx.clone();
            move |code, _timeout| {
                let tx = tx.clone();
                async move {
                    let _ = tx.send(EngineEvent::Qr(code)).await;
                }
            }
        })
        .on_pair_code({
            let tx = tx.clone();
            move |code, _timeout| {
                let tx = tx.clone();
                async move {
                    let _ = tx.send(EngineEvent::PairCode(code)).await;
                }
            }
        })
        .on_connected({
            let tx = tx.clone();
            move |_client| {
                let tx = tx.clone();
                async move {
                    CONNECTED.store(true, Ordering::SeqCst);
                    let _ = tx.send(EngineEvent::Connected).await;
                }
            }
        })
        .on_logged_out({
            let tx = tx.clone();
            move |_info| {
                let tx = tx.clone();
                async move {
                    CONNECTED.store(false, Ordering::SeqCst);
                    let _ = tx.send(EngineEvent::LoggedOut("logged out".to_string())).await;
                }
            }
        })
        .on_message({
            let tx = tx.clone();
            move |ctx| {
                let tx = tx.clone();
                async move {
                    // Chat thread (not the participant), server timestamp in
                    // ms, and the protocol message id: the same keys history
                    // ingest uses, so live and historical rows join.
                    let jid = ctx.info.source.chat.to_string();
                    let push_name = ctx.info.push_name.as_str().to_string();
                    if !push_name.is_empty() {
                        let _ = store::record_contact(&jid, &push_name);
                    }
                    let ts = ctx.info.timestamp.as_millis().max(0) as u64;
                    let msg_id = ctx.info.id.to_string();
                    let from_me = ctx.info.source.is_from_me;
                    let text = match ctx.message.text_content() {
                        Some(t) if !t.trim().is_empty() => t.to_string(),
                        _ => {
                            if let Some(img) = ctx.message.image_message.as_option() {
                                let cap = img.caption.as_deref().unwrap_or("");
                                if cap.is_empty() {
                                    "📷 [Photo]".to_string()
                                } else {
                                    cap.to_string()
                                }
                            } else if let Some(vid) = ctx.message.video_message.as_option() {
                                let cap = vid.caption.as_deref().unwrap_or("");
                                if cap.is_empty() {
                                    "🎥 [Video]".to_string()
                                } else {
                                    cap.to_string()
                                }
                            } else if let Some(audio) = ctx.message.audio_message.as_option() {
                                if audio.ptt.unwrap_or(false) {
                                    let sec = audio.seconds.unwrap_or(0);
                                    if sec > 0 { format!("🎙️ [Voice Note: {sec}s]") } else { "🎙️ [Voice Note]".to_string() }
                                } else {
                                    "🎵 [Audio]".to_string()
                                }
                            } else if let Some(doc) = ctx.message.document_message.as_option() {
                                let name = doc.file_name.as_deref().unwrap_or_default();
                                if name.is_empty() { "📄 [Document]".to_string() } else { format!("📄 [Document: {name}]") }
                            } else if ctx.message.location_message.as_option().is_some() || ctx.message.live_location_message.as_option().is_some() {
                                "📍 [Location]".to_string()
                            } else if ctx.message.contact_message.as_option().is_some() || ctx.message.contacts_array_message.as_option().is_some() {
                                "👤 [Contact Card]".to_string()
                            } else {
                                String::new()
                            }
                        }
                    };
                    let _ = store::record_message(&jid, &msg_id, ts as i64, from_me, &text);
                    let _ = tx
                        .send(EngineEvent::Message {
                            id: msg_id,
                            jid,
                            text,
                            ts,
                            from_me,
                        })
                        .await;
                }
            }
        })
        .on_event({
            let slot = client_slot.clone();
            move |_event, client| {
                let slot = slot.clone();
                async move {
                    let _ = slot.set(client);
                }
            }
        })
        .with_history_sync_capture_hook_arc(Arc::new(HistoryCapture))
        .build()
        .await?;

    bot.run().await;
    Ok(())
}

pub fn event_to_json(ev: &EngineEvent) -> String {
    match ev {
        EngineEvent::Qr(code) => serde_json::json!({ "QrCodeAvailable": code }).to_string(),
        EngineEvent::PairCode(code) => serde_json::json!({ "PairCodeAvailable": code }).to_string(),
        EngineEvent::Connected => serde_json::json!({
            "PairSuccess": true,
            "ConnectionStateChanged": { "is_connected": true }
        })
        .to_string(),
        EngineEvent::Message { id, jid, text, ts, from_me } => serde_json::json!({
            "MessageReceived": {
                "id": id,
                "from_jid": jid,
                "text": text,
                "timestamp": ts,
                "is_from_me": from_me
            }
        })
        .to_string(),
        EngineEvent::LoggedOut(reason) => serde_json::json!({
            "LoggedOut": { "reason": reason },
            "ConnectionStateChanged": { "is_connected": false }
        })
        .to_string(),
        EngineEvent::Error(message) => serde_json::json!({
            "Error": { "message": message }
        })
        .to_string(),
    }
}
