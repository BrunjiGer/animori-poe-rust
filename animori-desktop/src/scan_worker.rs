//! One apartment for the interactive scan session. No access to HWND,
//! keyboard, clipboard, or screen. Only owned snapshots cross this queue.
use super::{Read, Shot};
use std::sync::mpsc::{SyncSender, sync_channel};
use std::thread::{Builder, JoinHandle};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize};

pub(super) struct Apartment(std::marker::PhantomData<std::rc::Rc<()>>);
impl Apartment {
    pub(super) fn enter() -> Result<Self, String> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
        Ok(Self(std::marker::PhantomData))
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

type Reply = Box<dyn FnOnce(Result<Read, String>) + Send>;
struct Packet {
    frame: Shot,
    reply: Reply,
}
pub(crate) struct Reader {
    sender: Option<SyncSender<Packet>>,
    worker: Option<JoinHandle<()>>,
}
impl Reader {
    pub(crate) fn start() -> std::io::Result<Self> {
        let (sender, rx) = sync_channel::<Packet>(1);
        let worker = Builder::new()
            .name("animori-reader".into())
            .spawn(move || {
                // Keep WinRT initialized across all OCR slices AND subsequent
                // manual scans. windows-core caches agile activation factories.
                // No polling: recv sleeps until a new snapshot or shutdown.
                let apartment = Apartment::enter();
                while let Ok(packet) = rx.recv() {
                    let (frame, reply) = (packet.frame, packet.reply);
                    let result = if apartment.is_err() {
                        Err("Windows OCR initialization failed".into())
                    } else if flat(&frame) {
                        Err("Empty capture".into())
                    } else {
                        std::panic::catch_unwind(|| super::read(frame))
                            .unwrap_or_else(|_| Err("Scan reader failed".into()))
                    };
                    reply(result);
                }
                drop(apartment);
            })?;
        Ok(Self {
            sender: Some(sender),
            worker: Some(worker),
        })
    }
    pub(crate) fn submit(
        &self,
        frame: Shot,
        reply: impl FnOnce(Result<Read, String>) + Send + 'static,
    ) -> bool {
        self.sender
            .as_ref()
            .is_some_and(|s| s.try_send(Packet {frame,reply: Box::new(reply), }).is_ok())
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        drop(self.sender.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

// Some surfaces yield a uniform bitmap despite a successful BitBlt.
// No pixel or coordinate is persisted, and this does not request a retry.
fn flat(s: &Shot) -> bool {
    let mut pixels = s.bgra.chunks_exact(4);
    let Some(first) = pixels.next() else {
        return true;
    };
    pixels.all(|p| p[..3] == first[..3])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::Duration;

    #[test]
    fn empty_frame_is_not_an_unrecognized_panel_and_does_not_retry() {
        let reader = Reader::start().unwrap();
        let (tx, rx) = mpsc::channel();
        for a in [0, 255, 90] {
            let t = tx.clone();
            let frame = Shot {
                width: 128,
                height: 128,
                origin: (0, 0),
                bgra: [0, 0, 0, a].repeat(128 * 128),
            };
            assert!(reader.submit(frame, move |r| {
                t.send((std::thread::current().id(), r.err())).unwrap()
            }));
            let (thread, err) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(thread, reader.worker.as_ref().unwrap().thread().id());
            assert_eq!(err.as_deref(), Some("Empty capture"));
        }
        drop(reader);
        assert!(rx.try_recv().is_err());
    }
}
