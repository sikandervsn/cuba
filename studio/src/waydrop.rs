//! Dropping a file onto the window on Wayland. The window library (winit) does this on Windows and
//! X11 only, so on most Linux desktops nothing happened. The clipboard hears of drops (see
//! vendor/smithay-clipboard); this takes the first file of one.

/// The files dropped from now on.
pub fn listen(ctx: eframe::egui::Context) -> std::sync::mpsc::Receiver<std::path::PathBuf> {
    let (tx, rx) = std::sync::mpsc::channel();
    smithay_clipboard::on_drop(move |list| if let Some(p) = first_file(list) { if tx.send(p).is_ok() { ctx.request_repaint(); } });
    rx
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
