//! Windows tests only. No account, payload, prompt or provider data in timing output.
use std::io::ErrorKind;
use std::net::{TcpListener, TcpStream};
use std::sync::{Mutex, MutexGuard, OnceLock, TryLockError};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub(super) fn note(port: u16, phase: &'static str) {
    static CLOCK: OnceLock<Instant> = OnceLock::new();
    let elapsed = CLOCK.get_or_init(Instant::now).elapsed();
    eprintln!(
        "Focused fixture port={port} elapsed_us={} phase={phase}",
        elapsed.as_micros()
    );
}

// Keep simultaneous CI tests from launching a burst of Windows PowerShell
// processes. Never take this lock in a production request or inside its timer.
pub(super) fn legacy_slot() -> MutexGuard<'static, ()> {
    static SLOT: Mutex<()> = Mutex::new(());
    let start = Instant::now();
    loop {
        match SLOT.try_lock() {
            Ok(held) => {
                eprintln!(
                    "Focused fixture legacy_slot_wait_us={}",
                    start.elapsed().as_micros()
                );
                return held;
            }
            Err(TryLockError::Poisoned(err)) => return err.into_inner(),
            Err(TryLockError::WouldBlock) => {
                assert!(
                    start.elapsed() < Duration::from_secs(90),
                    "legacy fixture slot did not retire"
                );
                thread::sleep(Duration::from_millis(10));
            }
        }
    }
}

pub(super) fn accept(listener: &TcpListener) -> TcpStream {
    let port = listener.local_addr().unwrap().port();
    listener.set_nonblocking(true).unwrap();
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        match listener.accept() {
            Ok((socket, _)) => {
                socket.set_nonblocking(false).unwrap();
                socket
                    .set_write_timeout(Some(Duration::from_secs(2)))
                    .unwrap();
                return socket;
            }
            Err(err) if err.kind() == ErrorKind::WouldBlock => {
                assert!(
                    Instant::now() < until,
                    "no connection to the owned mock on port {port}"
                );
                thread::sleep(Duration::from_millis(5));
            }
            Err(err) => panic!("owned mock accept failed: {err}"),
        }
    }
}

pub(super) fn finish(server: JoinHandle<()>, port: u16) {
    let until = Instant::now() + Duration::from_secs(4);
    while !server.is_finished() {
        assert!(
            Instant::now() < until,
            "owned mock did not retire on port {port}"
        );
        thread::sleep(Duration::from_millis(5));
    }
    server.join().unwrap();
    note(port, "mock_joined");
}

pub(super) fn expect_close(mut stream: TcpStream) {
    use std::io::Read;
    let port = stream.local_addr().unwrap().port();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    match stream.read(&mut [0u8; 1]) {
        Ok(0) => {}
        Err(err)
            if matches!(
                err.kind(),
                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
            ) => {}
        other => panic!("expected client closure after a witnessed request: {other:?}"),
    }
    note(port, "client_closed");
}

thread_local! {
    static DELAY_START: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(super) fn delay_next_start() {
    DELAY_START.with(|delay| delay.set(true));
}

pub(super) fn script() -> &'static str {
    if DELAY_START.with(|delay| delay.replace(false)) {
        concat!(
            "Start-Sleep -Milliseconds 1800\n",
            include_str!("focused_transport.ps1")
        )
    } else {
        super::TRANSPORT
    }
}
