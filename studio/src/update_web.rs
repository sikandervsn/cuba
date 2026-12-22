//! Updates do not exist in a browser: loading the page again is the newest version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub struct Ready { pub version: String }
#[allow(dead_code)]
pub enum Found { Ready(Ready), Out(String), UpToDate, Failed(String) }
pub fn enabled() -> bool { false }
pub fn set_enabled(_: bool) {}
pub fn managed() -> bool { false }
pub fn by_system() -> bool { false }
pub fn just_updated() -> Option<String> { None }
pub fn check(_: &eframe::egui::Context, _: bool) -> Option<std::sync::mpsc::Receiver<Found>> { None }
pub fn apply(_: &Ready) {}
