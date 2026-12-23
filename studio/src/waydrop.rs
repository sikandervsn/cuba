//! Dropping a file onto the window on Wayland. The window library (winit) does this on Windows and
//! X11 only, so on most Linux desktops nothing happened. This listens on the window's own connection,
//! on a queue and thread of its own, and takes the first file of a drop.

use eframe::egui;
use std::io::Read;
use std::os::fd::AsFd;
use std::sync::mpsc::{channel, Receiver, Sender};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::{wl_data_device, wl_data_device_manager, wl_data_offer, wl_registry, wl_seat};
use wayland_client::{event_created_child, Connection, Dispatch, QueueHandle};

const LIST: &str = "text/uri-list";

struct Drops { tx: Sender<std::path::PathBuf>, ctx: egui::Context, files: Option<wl_data_offer::WlDataOffer>, over: Option<wl_data_offer::WlDataOffer>, chosen: Option<wl_data_offer::WlDataOffer> }

/// Start listening; None when the window is not on Wayland. The window must outlive the program's
/// use of `cc`'s display, as it does: the thread ends with the program.
pub fn listen(cc: &eframe::CreationContext<'_>) -> Option<Receiver<std::path::PathBuf>> {
    use raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
    let RawDisplayHandle::Wayland(d) = cc.display_handle().ok()?.as_raw() else { return None };
    // SAFETY: the display belongs to the window's event loop, which lives until the program ends.
    let backend = unsafe { wayland_backend::client::Backend::from_foreign_display(d.display.as_ptr().cast()) };
    let (tx, rx) = channel();
    let ctx = cc.egui_ctx.clone();
    std::thread::Builder::new().name("drop".into()).spawn(move || {
        // Some desktops tell only the newest listener of a program about a drop, and the clipboard
        // makes one as well when the window opens: come after it.
        std::thread::sleep(std::time::Duration::from_millis(700));
        let conn = Connection::from_backend(backend);
        let Ok((globals, mut queue)) = registry_queue_init::<Drops>(&conn) else { return };
        let qh = queue.handle();
        let (Ok(seat), Ok(man)) = (globals.bind::<wl_seat::WlSeat, _, _>(&qh, 1..=1, ()), globals.bind::<wl_data_device_manager::WlDataDeviceManager, _, _>(&qh, 3..=3, ())) else { return };
        let _device = man.get_data_device(&seat, &qh, ());
        let mut st = Drops { tx, ctx, files: None, over: None, chosen: None };
        while queue.blocking_dispatch(&mut st).is_ok() {}
    }).ok()?;
    Some(rx)
}

impl Drops {
    /// The drop itself: ask for the list of files and hand over the first.
    fn take(&mut self, conn: &Connection) {
        let Some(offer) = self.over.take() else { return };
        if self.files.as_ref() == Some(&offer) {
            if let Ok((mut r, w)) = std::io::pipe() {
                offer.receive(LIST.into(), w.as_fd());
                drop(w);
                let _ = conn.flush();
                let (tx, ctx, conn) = (self.tx.clone(), self.ctx.clone(), conn.clone());
                // The other program may be slow to answer: not on the thread that listens.
                std::thread::spawn(move || {
                    let mut b = Vec::new();
                    let _ = r.by_ref().take(1 << 20).read_to_end(&mut b);
                    offer.finish();
                    offer.destroy();
                    let _ = conn.flush();
                    if let Some(p) = first_file(&String::from_utf8_lossy(&b)) { if tx.send(p).is_ok() { ctx.request_repaint(); } }
                });
                self.files = None;
                return;
            }
        }
        offer.destroy();
    }
}

/// The first local file in a list of addresses, one per line (`file:///a%20b` or `file://host/a`).
fn first_file(list: &str) -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    list.lines().map(str::trim).filter(|l| !l.starts_with('#')).find_map(|l| {
        let rest = l.strip_prefix("file://")?;
        let b = rest[rest.find('/')?..].as_bytes();
        let hex = |c: Option<&u8>| c.and_then(|c| (*c as char).to_digit(16)).map(|d| d as u8);
        let (mut out, mut i) = (Vec::new(), 0);
        while i < b.len() {
            match (b[i], hex(b.get(i + 1)), hex(b.get(i + 2))) {
                (b'%', Some(h), Some(l)) => { out.push(h * 16 + l); i += 3; }
                (c, ..) => { out.push(c); i += 1; }
            }
        }
        Some(std::ffi::OsString::from_vec(out).into())
    })
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for Drops {
    fn event(s: &mut Self, _: &wl_data_device::WlDataDevice, e: wl_data_device::Event, _: &(), conn: &Connection, _: &QueueHandle<Self>) {
        use wl_data_device::Event::*;
        match e {
            Enter { serial, id: Some(offer), .. } => {
                if s.files.as_ref() == Some(&offer) {
                    offer.accept(serial, Some(LIST.into()));
                    offer.set_actions(wl_data_device_manager::DndAction::Copy, wl_data_device_manager::DndAction::Copy);
                } else { offer.accept(serial, None); }
                s.over = Some(offer);
            }
            Leave => if let Some(o) = s.over.take() { o.destroy(); s.files = None; },
            Drop => s.take(conn),
            // The clipboard is announced here too; the window library looks after that one.
            Selection { id } => { if let Some(o) = std::mem::replace(&mut s.chosen, id) { o.destroy(); } }
            _ => {}
        }
    }
    event_created_child!(Drops, wl_data_device::WlDataDevice, [wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ())]);
}
impl Dispatch<wl_data_offer::WlDataOffer, ()> for Drops {
    fn event(s: &mut Self, o: &wl_data_offer::WlDataOffer, e: wl_data_offer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        if let wl_data_offer::Event::Offer { mime_type } = e { if mime_type == LIST { s.files = Some(o.clone()); } }
    }
}
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Drops {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
wayland_client::delegate_noop!(Drops: ignore wl_seat::WlSeat);
wayland_client::delegate_noop!(Drops: ignore wl_data_device_manager::WlDataDeviceManager);

#[cfg(test)]
mod tests {
    #[test]
    fn a_dropped_list_gives_its_first_file() {
        let f = |s| super::first_file(s).map(|p| p.to_string_lossy().into_owned());
        assert_eq!(f("# note\r\nfile:///home/me/my%20part%202.cuba\r\nfile:///b\r\n").as_deref(), Some("/home/me/my part 2.cuba"));
        assert_eq!(f("file://host/tmp/%C3%A4%zz").as_deref(), Some("/tmp/ä%zz"));
        assert_eq!(f("https://example.com/a.step"), None);
    }
}
