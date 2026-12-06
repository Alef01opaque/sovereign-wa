use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::sync::{broadcast, Mutex};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SessionEvent {
    QrCodeAvailable(String),
    PairSuccess { phone_number: String },
    MessageReceived {
        id: String,
        from_jid: String,
        text: String,
        timestamp: u64,
        is_from_me: bool,
    },
    ConnectionStateChanged { is_connected: bool },
    LoggedOut { reason: String },
}

pub struct WhatsAppManager {
    is_connected: Arc<AtomicBool>,
    event_tx: broadcast::Sender<SessionEvent>,
    latest_qr: Arc<Mutex<Option<String>>>,
}

impl WhatsAppManager {
    pub fn new() -> Self {
        let (event_tx, _) = broadcast::channel(128);
        Self {
            is_connected: Arc::new(AtomicBool::new(false)),
            event_tx,
            latest_qr: Arc::new(Mutex::new(None)),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<SessionEvent> {
        self.event_tx.subscribe()
    }

    pub fn set_qr(&self, qr: String) {
        if let Ok(mut lock) = self.latest_qr.try_lock() {
            *lock = Some(qr.clone());
        }
        let _ = self.event_tx.send(SessionEvent::QrCodeAvailable(qr));
    }

    pub fn set_connected(&self, connected: bool) {
        self.is_connected.store(connected, Ordering::SeqCst);
        let _ = self.event_tx.send(SessionEvent::ConnectionStateChanged {
            is_connected: connected,
        });
    }

    pub fn is_connected(&self) -> bool {
        self.is_connected.load(Ordering::SeqCst)
    }

    pub fn emit_message(&self, id: String, from_jid: String, text: String, timestamp: u64, is_from_me: bool) {
        let _ = self.event_tx.send(SessionEvent::MessageReceived {
            id,
            from_jid,
            text,
            timestamp,
            is_from_me,
        });
    }
}
