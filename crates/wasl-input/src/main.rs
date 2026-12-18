//! `wasl-input`: the root helper that remaps keys and buttons of any keyboard or mouse.
//!
//! Only the user of the active session may use it, a user's remaps end when their `wasld`
//! disconnects, and commands are never run here: the user's `wasld` gets a signal and runs them.

mod devices;
mod remap;
mod worker;

use std::collections::HashMap;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::StreamExt;
use tokio::sync::mpsc::unbounded_channel;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;
use zbus::zvariant::OwnedObjectPath;
use zbus::{fdo, interface, Connection};

use devices::keyboards_and_mice;
use remap::Remaps;
use worker::Worker;

const NAME: &str = "org.wasl.Input";
const PATH: &str = "/org/wasl/Input";
/// Devices with remaps that are not connected are looked for this often.
const RESCAN: Duration = Duration::from_secs(2);
const CAPTURE_TIMEOUT: Duration = Duration::from_secs(15);

struct Entry {
    /// Bus name of the `wasld` that set the remaps
    owner: String,
    remaps: Remaps,
    worker: Option<Worker>,
}

#[derive(Default)]
struct State {
    entries: HashMap<String, Entry>,
}

type Shared = Arc<Mutex<State>>;

struct InputService {
    state: Shared,
    /// Wakes the thread that starts and stops workers
    wake: mpsc::Sender<()>,
}

/// The user of the active session on seat0, the one sitting at the computer.
async fn active_uid(conn: &Connection) -> zbus::Result<Option<u32>> {
    let seat = zbus::Proxy::new(
        conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1/seat/seat0",
        "org.freedesktop.login1.Seat",
    )
    .await?;
    let (_, session): (String, OwnedObjectPath) = seat.get_property("ActiveSession").await?;
    if session.as_str() == "/" {
        return Ok(None);
    }
    let session = zbus::Proxy::new(conn, "org.freedesktop.login1", session, "org.freedesktop.login1.Session").await?;
    let (uid, _): (u32, OwnedObjectPath) = session.get_property("User").await?;
    Ok(Some(uid))
}

/// The caller's bus name, if they may use this service: root, or the user at the computer.
async fn authorize(conn: &Connection, header: &Header<'_>) -> fdo::Result<String> {
    let sender = header.sender().ok_or_else(|| fdo::Error::AccessDenied("no sender".into()))?;
    let dbus = fdo::DBusProxy::new(conn).await?;
    let uid = dbus.get_connection_unix_user(sender.clone().into()).await?;
    let active = active_uid(conn).await.ok().flatten();
    if uid == 0 || Some(uid) == active {
        Ok(sender.to_string())
    } else {
        Err(fdo::Error::AccessDenied("only the user at the computer may remap its keyboards and mice".into()))
    }
}

#[interface(name = "org.wasl.Input")]
impl InputService {
    /// Keyboards and mice: (id, name, kind, Bluetooth address or "", remapped now).
    async fn list_devices(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
    ) -> fdo::Result<Vec<(String, String, String, String, bool)>> {
        authorize(conn, &header).await?;
        let found = tokio::task::spawn_blocking(keyboards_and_mice).await.unwrap_or_default();
        let state = self.state.lock().unwrap();
        Ok(found
            .into_iter()
            .map(|d| {
                let active = state.entries.get(&d.id).is_some_and(|e| e.worker.as_ref().is_some_and(Worker::is_running));
                (d.id, d.name, d.kind.to_string(), d.uniq, active)
            })
            .collect())
    }

    /// Replaces all remaps of a device. JSON: `{"58": {"type": "keys", "codes": [29, 46]}}`.
    async fn set_remaps(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
        device_id: String,
        remaps: String,
    ) -> fdo::Result<()> {
        let owner = authorize(conn, &header).await?;
        let remaps = remap::parse(&remaps).map_err(fdo::Error::InvalidArgs)?;
        let mut state = self.state.lock().unwrap();
        if remaps.is_empty() {
            state.entries.remove(&device_id);
        } else {
            // The old worker stops; the new one starts with the new remaps
            state.entries.insert(device_id, Entry { owner, remaps, worker: None });
        }
        let _ = self.wake.send(());
        Ok(())
    }

    /// The code of the next key or button pressed on a device, or 0 if none within 15 seconds.
    async fn capture_key(
        &self,
        #[zbus(header)] header: Header<'_>,
        #[zbus(connection)] conn: &Connection,
        device_id: String,
    ) -> fdo::Result<u16> {
        authorize(conn, &header).await?;
        let slot = {
            let state = self.state.lock().unwrap();
            state
                .entries
                .get(&device_id)
                .and_then(|e| e.worker.as_ref())
                .filter(|w| w.is_running())
                .map(|w| Arc::clone(&w.capture))
        };
        // A grabbed device can only be read by its worker
        if let Some(slot) = slot {
            let (tx, rx) = tokio::sync::oneshot::channel();
            *slot.lock().unwrap() = Some(tx);
            let code = tokio::time::timeout(CAPTURE_TIMEOUT, rx).await.ok().and_then(Result::ok);
            return Ok(code.unwrap_or(0));
        }
        let device = keyboards_and_mice()
            .into_iter()
            .find(|d| d.id == device_id)
            .ok_or_else(|| fdo::Error::InvalidArgs(format!("no such device: {device_id}")))?;
        tokio::task::spawn_blocking(move || worker::capture_once(&device, CAPTURE_TIMEOUT))
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))?
            .map(|code| code.unwrap_or(0))
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    /// A key remapped to a command was pressed. Sent only to the `wasld` that set it.
    #[zbus(signal)]
    async fn triggered(emitter: &SignalEmitter<'_>, device_id: &str, code: u16) -> zbus::Result<()>;
}

/// Starts workers for remapped devices that are connected, and stops the others. Runs on its own
/// thread: grabbing waits until keys are released.
fn keep_workers(state: Shared, wake: mpsc::Receiver<()>, signals: tokio::sync::mpsc::UnboundedSender<(String, u16)>) {
    loop {
        match wake.recv_timeout(RESCAN) {
            Ok(()) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let needs_worker = {
            let state = state.lock().unwrap();
            state.entries.values().any(|e| !e.worker.as_ref().is_some_and(Worker::is_running))
        };
        if !needs_worker {
            continue;
        }
        let connected = keyboards_and_mice();
        let mut state = state.lock().unwrap();
        for (id, entry) in state.entries.iter_mut() {
            if entry.worker.as_ref().is_some_and(Worker::is_running) {
                continue;
            }
            entry.worker = None;
            let Some(device) = connected.iter().find(|d| &d.id == id) else {
                continue;
            };
            match Worker::spawn(device, entry.remaps.clone(), signals.clone()) {
                Ok(worker) => entry.worker = Some(worker),
                Err(e) => eprintln!("cannot remap {}: {e}", device.name),
            }
        }
    }
}

/// A user's remaps end when their `wasld` disconnects: logging out, or a crash, gives every key back.
async fn drop_remaps_of_gone_owners(conn: Connection, state: Shared, wake: mpsc::Sender<()>) -> zbus::Result<()> {
    let dbus = fdo::DBusProxy::new(&conn).await?;
    let mut changes = dbus.receive_name_owner_changed().await?;
    while let Some(change) = changes.next().await {
        let Ok(args) = change.args() else { continue };
        if args.new_owner().is_some() {
            continue;
        }
        let gone = args.name().to_string();
        let mut state = state.lock().unwrap();
        let before = state.entries.len();
        state.entries.retain(|_, e| e.owner != gone);
        if state.entries.len() != before {
            eprintln!("{gone} disconnected: its remaps ended");
            let _ = wake.send(());
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let state: Shared = Arc::default();
    let (wake_tx, wake_rx) = mpsc::channel();
    let (signal_tx, mut signal_rx) = unbounded_channel::<(String, u16)>();

    let conn = zbus::connection::Builder::system()?
        .name(NAME)?
        .serve_at(PATH, InputService { state: Arc::clone(&state), wake: wake_tx.clone() })?
        .build()
        .await?;
    eprintln!("wasl-input listening on the system bus ({NAME})");

    std::thread::spawn({
        let state = Arc::clone(&state);
        move || keep_workers(state, wake_rx, signal_tx)
    });
    tokio::spawn(drop_remaps_of_gone_owners(conn.clone(), Arc::clone(&state), wake_tx));

    // Tell the owner of a device that one of its command keys was pressed
    while let Some((device_id, code)) = signal_rx.recv().await {
        let owner = state.lock().unwrap().entries.get(&device_id).map(|e| e.owner.clone());
        let Some(owner) = owner else { continue };
        let emitter = SignalEmitter::new(&conn, PATH)?.set_destination(owner.as_str().try_into()?);
        let _ = InputService::triggered(&emitter, &device_id, code).await;
    }
    Ok(())
}
