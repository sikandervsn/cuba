//! Cuba installer for Windows: per-user install (no admin), PATH, file associations, shortcuts,
//! an Apps & Features entry and an uninstaller. `cuba-setup --silent` installs with defaults;
//! `uninstall.exe --uninstall [--silent]` removes everything it added.
#![cfg_attr(windows, windows_subsystem = "windows")]

use eframe::egui::{self, Color32, RichText, Vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const APP_Z: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/cuba.z"));
const GUIDE: &str = include_str!("../AGENT_GUIDE.md");
const ICON: &[u8] = include_bytes!("../assets/icon-64.rgba");
const EXAMPLES: [(&str, &str); 6] = [
    ("f450_frame.json", include_str!("../examples/f450_frame.json")),
    ("interceptor_drone.json", include_str!("../examples/interceptor_drone.json")),
    ("bracket.json", include_str!("../examples/bracket.json")),
    ("holes.json", include_str!("../examples/holes.json")),
    ("assembly.json", include_str!("../examples/assembly.json")),
    ("sweep_loft.json", include_str!("../examples/sweep_loft.json")),
];
/// Files the installer writes (the uninstaller removes exactly these, never whole folders).
const LICENSE: &str = include_str!("../../LICENSE");
const NOTICES: &str = include_str!("../../THIRD_PARTY_LICENSES.txt");
const FILES: [&str; 6] = ["cuba.exe", "cuba-sim.exe", "AGENT_GUIDE.md", "LICENSE.txt", "THIRD_PARTY_LICENSES.txt", "uninstall.exe"]; // cuba-sim.exe: removed by uninstall if an older version left it
const MESH_EXTS: [&str; 6] = [".stl", ".3mf", ".step", ".stp", ".igs", ".iges"];
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Cuba";

#[derive(Clone)]
struct Opts { dir: PathBuf, path: bool, cuba_files: bool, open_with: bool, start_menu: bool, desktop: bool }

fn default_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Cuba")).join("Programs").join("Cuba")
}

fn main() {
    // Installers run from Downloads: never load DLLs (e.g. opengl32) planted next to us.
    #[cfg(windows)]
    unsafe { windows_sys::Win32::System::LibraryLoader::SetDefaultDllDirectories(windows_sys::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_SYSTEM32); }
    let args: Vec<String> = std::env::args().skip(1).map(|a| a.to_ascii_lowercase()).collect();
    let silent = args.iter().any(|a| a == "--silent" || a == "/s");
    let uninstall = args.iter().any(|a| a == "--uninstall");
    if silent {
        // Silent (winget, scripts, Cuba's own updates): update an existing install where it is, and
        // wait for a running Cuba to close instead of failing on its locked files.
        WAIT.store(true, std::sync::atomic::Ordering::Relaxed);
        let r = if uninstall { uninstall_all() } else { install(&Opts { dir: installed_dir().unwrap_or_else(default_dir), path: true, cuba_files: true, open_with: true, start_menu: true, desktop: false }, &|_| {}) };
        if let Err(e) = r { eprintln!("cuba setup: {e}"); std::process::exit(1); }
        return;
    }
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([560.0, 430.0]).with_resizable(false).with_title(if uninstall { "Uninstall Cuba" } else { "Cuba Setup" })
            .with_icon(std::sync::Arc::new(egui::IconData { rgba: ICON.to_vec(), width: 64, height: 64 })),
        ..Default::default()
    };
    let _ = eframe::run_native("Cuba Setup", opts, Box::new(move |cc| {
        cc.egui_ctx.set_visuals(egui::Visuals::dark());
        Ok(Box::new(Wizard::new(uninstall)))
    }));
}

#[derive(PartialEq)]
enum Stage { Ask, Working, Done, Failed(String) }

struct Wizard { uninstall: bool, o: Opts, stage: Stage, launch: bool, rx: Option<mpsc::Receiver<Result<(), String>>>, msg: mpsc::Receiver<String>, tx_msg: mpsc::Sender<String>, step: String, dir_text: String, logo: Option<egui::TextureHandle> }

impl Wizard {
    fn new(uninstall: bool) -> Self {
        let (tx_msg, msg) = mpsc::channel();
        let dir = installed_dir().unwrap_or_else(default_dir);
        Wizard { uninstall, dir_text: dir.display().to_string(), o: Opts { dir, path: true, cuba_files: true, open_with: true, start_menu: true, desktop: true }, stage: Stage::Ask, launch: true, rx: None, msg, tx_msg, step: String::new(), logo: None }
    }
}

impl eframe::App for Wizard {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        while let Ok(m) = self.msg.try_recv() { self.step = m; }
        if let Some(rx) = &self.rx {
            if let Ok(r) = rx.try_recv() { self.stage = match r { Ok(()) => Stage::Done, Err(e) => Stage::Failed(e) }; self.rx = None; }
        }
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default().show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let logo = self.logo.get_or_insert_with(|| ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([64, 64], ICON), egui::TextureOptions::LINEAR)).clone();
                ui.add(egui::Image::new(&logo).fit_to_exact_size(Vec2::splat(52.0)));
                ui.vertical(|ui| {
                    ui.label(RichText::new(format!("Cuba {VERSION}")).size(24.0).strong().color(Color32::WHITE));
                    ui.label(RichText::new("Lightweight parametric CAD for people and AI agents").size(13.0).color(Color32::from_gray(170)));
                });
            });
            ui.add_space(14.0);
            match &self.stage {
                Stage::Ask if self.uninstall => {
                    ui.label(format!("This removes Cuba from {}, its shortcuts, file associations and PATH entry.", self.o.dir.display()));
                    ui.add_space(6.0);
                    ui.label(RichText::new("Your own designs (.cuba files) are not touched.").color(Color32::from_gray(170)));
                }
                Stage::Ask => {
                    ui.label("Install to");
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.dir_text).desired_width(400.0));
                        if ui.button("Browse…").clicked() {
                            if let Some(d) = rfd::FileDialog::new().pick_folder() {
                                let d = if d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("cuba")) { d } else { d.join("Cuba") };
                                self.dir_text = d.display().to_string();
                            }
                        }
                    });
                    ui.add_space(10.0);
                    ui.checkbox(&mut self.o.path, "Add Cuba to PATH (use `cuba` and `cuba mcp` from any terminal or AI agent)");
                    ui.checkbox(&mut self.o.cuba_files, "Open .cuba design files with Cuba");
                    ui.checkbox(&mut self.o.open_with, "Add \"Open with Cuba\" for STL, 3MF, STEP and IGES files");
                    ui.checkbox(&mut self.o.start_menu, "Start menu shortcut");
                    ui.checkbox(&mut self.o.desktop, "Desktop shortcut");
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("Needs about {} MB. Installs for this user only, no administrator rights.", APP_Z.len() * 25 / 10 / 1_000_000)).size(12.0).color(Color32::from_gray(150)));
                }
                Stage::Working => { ui.horizontal(|ui| { ui.spinner(); ui.label(&self.step); }); }
                Stage::Done if self.uninstall => { ui.label(RichText::new("Cuba has been removed.").size(16.0)); }
                Stage::Done => {
                    ui.label(RichText::new("Cuba is installed.").size(16.0).color(Color32::from_rgb(120, 210, 140)));
                    ui.add_space(6.0);
                    if self.o.path { ui.label("Open a new terminal and run `cuba --help`. For AI agents: `cuba agent-guide`, or connect with `claude mcp add cuba -- cuba mcp`."); }
                    ui.add_space(8.0);
                    ui.checkbox(&mut self.launch, "Launch Cuba now");
                }
                Stage::Failed(e) => { ui.label(RichText::new(format!("Something went wrong: {e}")).color(Color32::from_rgb(240, 120, 110))); }
            }
            ui.with_layout(egui::Layout::bottom_up(egui::Align::RIGHT), |ui| {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    match self.stage {
                        Stage::Ask => {
                            let label = if self.uninstall { "Uninstall" } else { "Install" };
                            if ui.add(egui::Button::new(RichText::new(label).strong()).min_size(Vec2::new(96.0, 30.0)).fill(Color32::from_rgb(40, 110, 220))).clicked() {
                                self.o.dir = PathBuf::from(self.dir_text.trim());
                                let (tx, rx) = mpsc::channel();
                                let (o, un, txm) = (self.o.clone(), self.uninstall, self.tx_msg.clone());
                                let c = ctx.clone();
                                std::thread::spawn(move || {
                                    let say = |m: &str| { let _ = txm.send(m.to_string()); c.request_repaint(); };
                                    let r = if un { uninstall_all() } else { install(&o, &say) };
                                    let _ = tx.send(r);
                                    c.request_repaint();
                                });
                                self.rx = Some(rx);
                                self.stage = Stage::Working;
                            }
                            if ui.add(egui::Button::new("Cancel").min_size(Vec2::new(80.0, 30.0))).clicked() { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                        }
                        Stage::Working => {}
                        _ => {
                            if ui.add(egui::Button::new(RichText::new("Finish").strong()).min_size(Vec2::new(96.0, 30.0))).clicked() {
                                if self.stage == Stage::Done && !self.uninstall && self.launch { let _ = std::process::Command::new(self.o.dir.join("cuba.exe")).spawn(); }
                                if self.stage == Stage::Done && self.uninstall { schedule_self_delete(&self.o.dir); }
                                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                            }
                        }
                    }
                });
            });
        });
    }
}

fn inflate(z: &[u8]) -> Result<Vec<u8>, String> { miniz_oxide::inflate::decompress_to_vec(z).map_err(|e| format!("corrupt installer payload: {e:?}")) }

/// Silent mode: retry files that are in use (Cuba still closing) for up to two minutes.
static WAIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    let busy = |e: &std::io::Error| e.kind() == std::io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32 | 33));
    let mut tries = 0;
    let r = loop {
        match std::fs::write(path, data) {
            Err(e) if busy(&e) && WAIT.load(std::sync::atomic::Ordering::Relaxed) && tries < 240 => { tries += 1; std::thread::sleep(std::time::Duration::from_millis(500)); }
            r => break r,
        }
    };
    r.map_err(|e| if e.kind() == std::io::ErrorKind::PermissionDenied { format!("{} is in use: close Cuba and try again", path.display()) } else { format!("{}: {e}", path.display()) })
}

fn install(o: &Opts, say: &dyn Fn(&str)) -> Result<(), String> {
    let dir = &o.dir;
    if dir.as_os_str().is_empty() || dir.parent().is_none() { return Err("choose an install folder".into()); }
    std::fs::create_dir_all(dir.join("examples")).map_err(|e| format!("{}: {e}", dir.display()))?;
    say("Copying Cuba…");
    write(&dir.join("cuba.exe"), &inflate(APP_Z)?)?;
    write(&dir.join("AGENT_GUIDE.md"), GUIDE.as_bytes())?;
    write(&dir.join("LICENSE.txt"), LICENSE.as_bytes())?;
    write(&dir.join("THIRD_PARTY_LICENSES.txt"), NOTICES.as_bytes())?;
    for (n, t) in EXAMPLES { write(&dir.join("examples").join(n), t.as_bytes())?; }
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if me != dir.join("uninstall.exe") { std::fs::copy(&me, dir.join("uninstall.exe")).map_err(|e| format!("uninstaller: {e}"))?; }
    say("Registering…");
    os::register(o)?;
    if o.start_menu || o.desktop { say("Creating shortcuts…"); os::shortcuts(o)?; }
    Ok(())
}

fn installed_dir() -> Option<PathBuf> { os::installed_dir().filter(|d| d.join("cuba.exe").exists()) }

fn uninstall_all() -> Result<(), String> {
    let dir = installed_dir().or_else(|| std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf))).ok_or("Cuba is not installed")?;
    os::unregister(&dir)?;
    for f in FILES.iter().filter(|f| **f != "uninstall.exe") { let _ = std::fs::remove_file(dir.join(f)); }
    for (n, _) in EXAMPLES { let _ = std::fs::remove_file(dir.join("examples").join(n)); }
    let _ = std::fs::remove_dir(dir.join("examples")); // only if empty: user files stay
    Ok(())
}

/// The uninstaller can't delete itself while running: a hidden cmd removes it (and the folder,
/// only if it is then empty) a moment after we exit.
fn schedule_self_delete(dir: &Path) {
    let me = dir.join("uninstall.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let script = format!("ping 127.0.0.1 -n 3 >nul & del /f /q \"{}\" & rmdir \"{}\"", me.display(), dir.display());
        let _ = std::process::Command::new("cmd").args(["/d", "/c"]).raw_arg(script).creation_flags(0x0800_0000).spawn();
    }
    #[cfg(not(windows))]
    let _ = std::fs::remove_file(me);
}

#[cfg(windows)]
mod os {
    use super::*;
    use winreg::enums::*;
    use winreg::RegKey;

    fn hkcu() -> RegKey { RegKey::predef(HKEY_CURRENT_USER) }
    fn e(x: std::io::Error) -> String { format!("registry: {x}") }

    pub fn installed_dir() -> Option<PathBuf> {
        hkcu().open_subkey(UNINSTALL_KEY).ok()?.get_value::<String, _>("InstallLocation").ok().map(PathBuf::from)
    }

    fn set_command(cls: &RegKey, prog: &str, name: &str, exe: &str) -> Result<(), String> {
        let (k, _) = cls.create_subkey(prog).map_err(e)?;
        k.set_value("", &name).map_err(e)?;
        k.create_subkey("DefaultIcon").map_err(e)?.0.set_value("", &format!("\"{exe}\",0")).map_err(e)?;
        k.create_subkey(r"shell\open\command").map_err(e)?.0.set_value("", &format!("\"{exe}\" \"%1\"")).map_err(e)?;
        Ok(())
    }

    pub fn register(o: &Opts) -> Result<(), String> {
        let dir = o.dir.display().to_string();
        let exe = o.dir.join("cuba.exe").display().to_string();
        let (cls, _) = hkcu().create_subkey(r"Software\Classes").map_err(e)?;
        // Windows "Open with" knows the app, its name and the types it handles.
        let (app, _) = cls.create_subkey(r"Applications\cuba.exe").map_err(e)?;
        app.set_value("FriendlyAppName", &"Cuba").map_err(e)?;
        app.create_subkey(r"shell\open\command").map_err(e)?.0.set_value("", &format!("\"{exe}\" \"%1\"")).map_err(e)?;
        let (st, _) = app.create_subkey("SupportedTypes").map_err(e)?;
        for x in std::iter::once(".cuba").chain(MESH_EXTS) { st.set_value(x, &"").map_err(e)?; }
        if o.cuba_files {
            set_command(&cls, "Cuba.Design", "Cuba design", &exe)?;
            cls.create_subkey(".cuba").map_err(e)?.0.set_value("", &"Cuba.Design").map_err(e)?;
        }
        if o.open_with {
            set_command(&cls, "Cuba.Model", "3D model", &exe)?;
            for x in MESH_EXTS {
                let (k, _) = cls.create_subkey(format!(r"{x}\OpenWithProgids")).map_err(e)?;
                k.set_raw_value("Cuba.Model", &winreg::RegValue { vtype: REG_NONE, bytes: vec![].into() }).map_err(e)?;
            }
        }
        // Win+R "cuba" and ShellExecute find it even without PATH.
        let (ap, _) = hkcu().create_subkey(r"Software\Microsoft\Windows\CurrentVersion\App Paths\cuba.exe").map_err(e)?;
        ap.set_value("", &exe).map_err(e)?;
        ap.set_value("Path", &dir).map_err(e)?;
        if o.path { edit_path(|parts| { if !parts.iter().any(|p| same(p, &dir)) { parts.push(dir.clone()); } })?; }
        let (u, _) = hkcu().create_subkey(UNINSTALL_KEY).map_err(e)?;
        u.set_value("DisplayName", &"Cuba").map_err(e)?;
        u.set_value("DisplayVersion", &VERSION).map_err(e)?;
        u.set_value("Publisher", &"Cuba").map_err(e)?;
        u.set_value("DisplayIcon", &format!("\"{exe}\",0")).map_err(e)?;
        u.set_value("InstallLocation", &dir).map_err(e)?;
        u.set_value("UninstallString", &format!("\"{}\" --uninstall", o.dir.join("uninstall.exe").display())).map_err(e)?;
        u.set_value("QuietUninstallString", &format!("\"{}\" --uninstall --silent", o.dir.join("uninstall.exe").display())).map_err(e)?;
        u.set_value("URLInfoAbout", &"https://github.com/sikandervsn/cuba").map_err(e)?;
        let kb = std::fs::metadata(o.dir.join("cuba.exe")).map(|m| m.len() / 1024).unwrap_or(0) as u32 + 600;
        u.set_value("EstimatedSize", &kb).map_err(e)?;
        u.set_value("NoModify", &1u32).map_err(e)?;
        u.set_value("NoRepair", &1u32).map_err(e)?;
        notify();
        Ok(())
    }

    pub fn unregister(dir: &Path) -> Result<(), String> {
        let d = dir.display().to_string();
        let cls = hkcu().open_subkey_with_flags(r"Software\Classes", KEY_ALL_ACCESS).map_err(e)?;
        for k in [r"Applications\cuba.exe", "Cuba.Design", "Cuba.Model"] { let _ = cls.delete_subkey_all(k); }
        if let Ok(k) = cls.open_subkey_with_flags(".cuba", KEY_ALL_ACCESS) {
            if k.get_value::<String, _>("").is_ok_and(|v| v == "Cuba.Design") { drop(k); let _ = cls.delete_subkey_all(".cuba"); }
        }
        for x in MESH_EXTS { if let Ok(k) = cls.open_subkey_with_flags(format!(r"{x}\OpenWithProgids"), KEY_ALL_ACCESS) { let _ = k.delete_value("Cuba.Model"); } }
        let _ = hkcu().delete_subkey_all(r"Software\Microsoft\Windows\CurrentVersion\App Paths\cuba.exe");
        edit_path(|parts| parts.retain(|p| !same(p, &d)))?;
        let _ = hkcu().delete_subkey_all(UNINSTALL_KEY);
        // Only our own shortcuts: a user's Cuba.lnk pointing elsewhere stays.
        let exe = dir.join("cuba.exe").display().to_string();
        for lnk in shortcut_paths().into_iter().filter(|l| l.exists()) {
            let target = ps("(New-Object -ComObject WScript.Shell).CreateShortcut($env:CUBA_LNK).TargetPath", &[("CUBA_LNK", &lnk.display().to_string())]).unwrap_or_default();
            if same(target.trim(), &exe) { let _ = std::fs::remove_file(lnk); }
        }
        notify();
        Ok(())
    }

    fn same(a: &str, b: &str) -> bool { a.trim_end_matches('\\').eq_ignore_ascii_case(b.trim_end_matches('\\')) }

    /// Edit the user PATH keeping its registry type (REG_EXPAND_SZ entries like %USERPROFILE% stay unexpanded).
    fn edit_path(f: impl FnOnce(&mut Vec<String>)) -> Result<(), String> {
        let env = hkcu().open_subkey_with_flags("Environment", KEY_READ | KEY_WRITE).map_err(e)?;
        let (raw, vtype) = match env.get_raw_value("Path") {
            Ok(v) => { let w: Vec<u16> = v.bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect(); (String::from_utf16_lossy(&w).trim_end_matches('\0').to_string(), v.vtype) }
            Err(_) => (String::new(), REG_EXPAND_SZ),
        };
        let mut parts: Vec<String> = raw.split(';').filter(|s| !s.is_empty()).map(str::to_string).collect();
        let before = parts.clone();
        f(&mut parts);
        if parts == before { return Ok(()); }
        let joined = parts.join(";");
        let bytes: Vec<u8> = joined.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect();
        env.set_raw_value("Path", &winreg::RegValue { vtype, bytes: bytes.into() }).map_err(e)
    }

    /// Tell Explorer and running programs about new associations and environment.
    fn notify() {
        use windows_sys::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
        use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, HWND_BROADCAST, SMTO_ABORTIFHUNG, WM_SETTINGCHANGE};
        let env: Vec<u16> = "Environment\0".encode_utf16().collect();
        unsafe {
            SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, std::ptr::null(), std::ptr::null());
            let mut r = 0usize;
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, env.as_ptr() as isize, SMTO_ABORTIFHUNG, 2000, &mut r);
        }
    }

    fn known_folder(name: &str) -> Option<PathBuf> {
        // Desktop may be redirected (OneDrive): ask the shell.
        let out = ps(&format!("[Environment]::GetFolderPath('{name}')"), &[]).ok()?;
        let s = out.trim();
        (!s.is_empty()).then(|| PathBuf::from(s))
    }

    fn shortcut_paths() -> Vec<PathBuf> {
        let mut v = Vec::new();
        if let Some(p) = known_folder("Programs") { v.push(p.join("Cuba.lnk")); }
        if let Some(p) = known_folder("Desktop") { v.push(p.join("Cuba.lnk")); }
        v
    }

    /// Run a PowerShell snippet hidden; values go in through environment variables, never spliced into code.
    fn ps(script: &str, vars: &[(&str, &str)]) -> Result<String, String> {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("powershell");
        c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script]).creation_flags(0x0800_0000);
        for (k, v) in vars { c.env(k, v); }
        let o = c.output().map_err(|e| format!("powershell: {e}"))?;
        if !o.status.success() { return Err(String::from_utf8_lossy(&o.stderr).trim().to_string()); }
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    }

    pub fn shortcuts(o: &Opts) -> Result<(), String> {
        let exe = o.dir.join("cuba.exe").display().to_string();
        let dir = o.dir.display().to_string();
        let mut targets = Vec::new();
        if o.start_menu { if let Some(p) = known_folder("Programs") { targets.push(p.join("Cuba.lnk")); } }
        if o.desktop { if let Some(p) = known_folder("Desktop") { targets.push(p.join("Cuba.lnk")); } }
        for lnk in targets {
            ps("$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:CUBA_LNK); $s.TargetPath = $env:CUBA_EXE; $s.WorkingDirectory = $env:CUBA_DIR; $s.IconLocation = $env:CUBA_EXE + ',0'; $s.Description = 'Cuba - lightweight CAD'; $s.Save()",
                &[("CUBA_LNK", &lnk.display().to_string()), ("CUBA_EXE", &exe), ("CUBA_DIR", &dir)])?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod os {
    use super::*;
    pub fn installed_dir() -> Option<PathBuf> { None }
    pub fn register(_: &Opts) -> Result<(), String> { Ok(()) }
    pub fn unregister(_: &Path) -> Result<(), String> { Ok(()) }
    pub fn shortcuts(_: &Opts) -> Result<(), String> { Ok(()) }
}
