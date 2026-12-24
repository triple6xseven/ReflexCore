use std::time::Duration;
use tokio::sync::watch;
type Checked<T> = Result<T, &'static str>;
const CANCEL:&str="Download cancelled.";
fn active(stop: &watch::Receiver<()>) -> Checked<()> {
    if stop.has_changed().unwrap_or(true) {
        Err(CANCEL)
    } else {
        Ok(())
    }
}

fn publish_while_active<T>(
    stop: &watch::Receiver<()>,
    commit: impl FnOnce() -> Checked<T>,
) -> Checked<T> {
    // Queue Stop is ordered by the journal lock; the manual stdin owner
    // signals independently. Order its last check and rename as well.
    // The loan covers only the final publication, not transfer or decode.
    let _publication = stop.borrow();
    active(stop)?;
    commit()
}



fn main() {
 use std::sync::mpsc;
 use std::thread;
 use std::fs;
 let args:Vec<_>=std::env::args().collect();
 let p=std::path::Path::new(&args[1]);fs::create_dir(p).unwrap();
 let stage=p.join("stage.partial");let output=p.join("output.bin");
 fs::write(&stage,b"generated-fixture").unwrap();
 let (signal,stop)=watch::channel(());let signaller=signal.clone();
 let (entered,open)=mpsc::channel();
 let (attempting,attempted)=mpsc::channel();
 let (sent,received)=mpsc::channel();
 thread::scope(|threads|{
 let worker=threads.spawn(move||{open.recv().unwrap();attempting.send(()).unwrap();signaller.send(()).unwrap();sent.send(()).unwrap();});
 let mut confirmed_before=false;
 publish_while_active(&stop,||{
 entered.send(()).unwrap();attempted.recv().unwrap();
 confirmed_before=received.recv_timeout(Duration::from_millis(250)).is_ok();
 fs::rename(&stage,&output).unwrap();
 Ok(())
 }).unwrap();
 worker.join().unwrap();
 println!("send confirmed before actual fixture rename: {}; published bytes={:?}; stage present={}",confirmed_before,String::from_utf8_lossy(&fs::read(&output).unwrap()),stage.exists());
 assert_eq!(fs::read(&output).unwrap(),b"generated-fixture");
 assert!(!stage.exists());
 assert_eq!(active(&stop),Err(CANCEL));
 });
}
