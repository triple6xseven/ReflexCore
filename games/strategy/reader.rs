//! One transient reader per explicit Studio study, using the existing vision owner.
//! Input has a 40-byte envelope followed by an exact BGRA frame. The response
//! is always 360 bytes. Never request capture or interact with a window here.
#[path = "lib.rs"]
pub mod strategy;
mod stream;

#[cfg(not(test))]
fn main() -> std::io::Result<()> {
    use std::io;
    if std::env::args_os().len() != 1 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    stream::run(io::stdin().lock(), io::stdout().lock())
}
