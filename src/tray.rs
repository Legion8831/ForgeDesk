use crate::App;
use eframe::egui;
use std::{
    cell::{Cell, RefCell},
    io::{self, BufRead},
    os::unix::net::UnixDatagram,
    path::PathBuf,
    process::{Child, Command, Stdio},
    rc::Rc,
    sync::{
        mpsc::{self, Receiver, RecvTimeoutError},
        Arc, Mutex,
    },
    thread,
    time::Duration,
};
fn address() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(crate::audio::config_path)
        .join("forgedesk-ui.sock")
}
pub fn signal(action: &str) -> io::Result<()> {
    UnixDatagram::unbound()?.send_to(action.as_bytes(), address())?;
    Ok(())
}
struct Endpoint(PathBuf);
impl Drop for Endpoint {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}
struct Indicator(Child);
impl Drop for Indicator {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn start_indicator() -> io::Result<Indicator> {
    let mut child = Command::new("/usr/bin/python3")
        .args(["-I", "-u", "-c", include_str!("tray.py")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let output = child.stdout.take().unwrap();
    thread::spawn(move || {
        for line in io::BufReader::new(output).lines().map_while(Result::ok) {
            if line == "show" || line == "quit" {
                let _ = signal(&line);
            }
        }
    });
    Ok(Indicator(child))
}
struct Window {
    app: Rc<RefCell<Option<App>>>,
    actions: Rc<Receiver<bool>>,
    quitting: Rc<Cell<bool>>,
}
impl eframe::App for Window {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        for quit in self.actions.try_iter() {
            if quit {
                self.quitting.set(true);
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        self.app.borrow_mut().as_mut().unwrap().update(ctx, frame);
    }
}
pub fn run() -> eframe::Result<()> {
    let path = address();
    // The instance lock is held before cleaning up a stale socket.
    let _ = std::fs::remove_file(&path);
    let socket = UnixDatagram::bind(&path).map_err(|e| eframe::Error::AppCreation(Box::new(e)))?;
    let _endpoint = Endpoint(path);
    let (tx, rx) = mpsc::channel();
    let active_ctx: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let notify_ctx = active_ctx.clone();
    thread::spawn(move || {
        let mut data = [0; 16];
        while let Ok(n) = socket.recv(&mut data) {
            let quit = match &data[..n] {
                b"show" => false,
                b"quit" => true,
                _ => continue,
            };
            if tx.send(quit).is_err() {
                break;
            }
            if let Ok(guard) = notify_ctx.lock() {
                if let Some(ctx) = guard.as_ref() {
                    ctx.request_repaint();
                }
            }
        }
    });
    let screenshot = std::env::args().any(|a| a == "--screenshot");
    let _indicator = if screenshot {
        None
    } else {
        start_indicator().map_err(|e| eprintln!("Tray: {e}")).ok()
    };
    let pixels = image::load_from_memory(include_bytes!("../packaging/forgedesk.png"))
        .expect("bundled ForgeDesk icon")
        .into_rgba8();
    let icon = std::sync::Arc::new(egui::IconData {
        width: pixels.width(),
        height: pixels.height(),
        rgba: pixels.into_raw(),
    });
    let app = Rc::new(RefCell::new(None::<App>));
    let actions = Rc::new(rx);
    let quitting = Rc::new(Cell::new(false));
    loop {
        let window = Window {
            app: app.clone(),
            actions: actions.clone(),
            quitting: quitting.clone(),
        };
        let setup_ctx = active_ctx.clone();
        eframe::run_native(
            "ForgeDesk",
            eframe::NativeOptions {
                run_and_return: true,
                viewport: egui::ViewportBuilder::default()
                    .with_app_id("forgedesk")
                    .with_icon(icon.clone())
                    .with_inner_size([1440., 900.])
                    .with_min_inner_size([1000., 720.]),
                ..Default::default()
            },
            Box::new(move |cc| {
                if let Ok(mut guard) = setup_ctx.lock() {
                    *guard = Some(cc.egui_ctx.clone());
                }
                {
                    let mut state = window.app.borrow_mut();
                    if let Some(app) = state.as_mut() {
                        app.on_window_reopen(&cc.egui_ctx);
                    } else {
                        *state = Some(App::new(cc));
                    }
                }
                Ok(Box::new(window))
            }),
        )?;
        if let Ok(mut guard) = active_ctx.lock() {
            *guard = None;
        }
        // Only the explicit tray action keeps the worker alive after close.
        let hide = app
            .borrow_mut()
            .as_mut()
            .is_some_and(|state| std::mem::take(&mut state.hide_to_tray));
        if screenshot || quitting.get() || !hide {
            return Ok(());
        }
        loop {
            match actions.recv_timeout(Duration::from_millis(200)) {
                Ok(false) => break,
                Ok(true) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(state) = app.borrow_mut().as_mut() {
                        state.poll_background();
                    }
                }
            }
        }
    }
}
