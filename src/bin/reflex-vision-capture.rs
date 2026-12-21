#[cfg(windows)]
#[path = "../vision/rvf1.rs"]
mod rvf1;
#[cfg(windows)]
#[path = "reflex-vision-capture/wgc.rs"]
mod wgc;

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    wgc::run()
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Windows Graphics Capture requires Windows 10 version 1903 or later");
    std::process::exit(2);
}
