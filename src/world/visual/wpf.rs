//! Ownership boundary for the nonactivating WPF visual fixture.
use super::super::{FixtureProcess, Hwnd};
use crate::{local_files, observer, skill_registry, task_integrity, uia_actions, Result};
use std::{
    io::Read,
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

const FIXTURE: &str = "tools/ReflexCore-WpfVisualFixture.ps1";
const SOURCE: &[u8] = include_bytes!("../../../tools/ReflexCore-WpfVisualFixture.ps1");

pub(super) enum Mode {
    Geometry,
    Status,
    Discrepancy,
}

pub(super) fn start(
    title: &str,
    foreground: Hwnd,
    mode: Mode,
) -> Result<(FixtureProcess, String)> {
    if observer::find_window_handle(title, None).is_some() {
        return Err("The WPF fixture title is already occupied".into());
    }
    let path = std::env::current_dir()?.join(FIXTURE);
    let _parent =
        local_files::Directory::owned_parent(path.parent().ok_or("Missing fixture parent")?)?;
    let mut source = local_files::open_for_readback(&path)?;
    let mut bytes = Vec::new();
    (&mut source).take(16_385).read_to_end(&mut bytes)?;
    if skill_registry::admission::normalize_lines(&bytes)
        != skill_registry::admission::normalize_lines(SOURCE)
    {
        return Err("Owned WPF fixture differs from the compiled source".into());
    }
    let mut child = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-Sta",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(&path)
        .env("REFLEXCORE_WPF_VISUAL_TITLE", title)
        .env(
            "REFLEXCORE_WPF_VISUAL_STATUS",
            match mode {
                Mode::Geometry => "0",
                Mode::Status => "1",
                Mode::Discrepancy => "discrepancy",
            },
        )
        .creation_flags(CREATE_NO_WINDOW.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let job = match uia_actions::session::contain(&child) {
        Ok(job) => job,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let mut process = FixtureProcess { child, _job: job };
    let deadline = Instant::now() + Duration::from_secs(8);
    let pid = process.child.id();
    loop {
        task_integrity::check_cancel()?;
        if observer::foreground_window() != foreground {
            return Err("WPF fixture could not preserve the foreground window".into());
        }
        if process.child.try_wait()?.is_some() {
            return Err("The WPF process exited before binding its own window".into());
        }
        if let Some(hwnd) = observer::find_window_handle(title, Some(pid)) {
            observer::require_owned_window(title, &hwnd, pid)?;
            return Ok((process, hwnd));
        }
        if Instant::now() >= deadline {
            return Err("No unique window from the contained WPF process".into());
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}
