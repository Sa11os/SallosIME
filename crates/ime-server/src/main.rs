#![windows_subsystem = "windows"]
mod tray;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

fn main() {
    #[cfg(debug_assertions)]
    if std::env::args().nth(1).as_deref() == Some("--check-tray") {
        std::process::exit(tray::check());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let running = stop.clone();
    let (tx, rx) = mpsc::channel();
    let server = std::thread::spawn(move || {
        let _ = sallos_ime_server::serve(running.clone(), move || {
            let _ = tx.send(());
        });
        running.store(true, Ordering::Release);
    });
    if rx.recv().is_ok() && sallos_ime_ipc::isolated_dir().is_none() {
        tray::run(stop);
    }
    let _ = server.join();
}
