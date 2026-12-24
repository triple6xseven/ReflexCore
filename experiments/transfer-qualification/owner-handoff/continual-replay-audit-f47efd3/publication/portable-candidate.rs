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


#[test]
fn manual_stop_and_publication_have_a_single_order() {
    use std::sync::mpsc;
    use std::thread;

    let (signal, stop) = watch::channel(());
    let signaller = signal.clone();
    let (entered, open) = mpsc::channel();
    let (attempting, attempted) = mpsc::channel();
    let (sent, received) = mpsc::channel();
    thread::scope(|threads| {
        let worker = threads.spawn(move || {
            open.recv().unwrap();
            attempting.send(()).unwrap();
            signaller.send(()).unwrap();
            sent.send(()).unwrap();
        });
        let mut published = false;
        let mut signalled_before_publication = false;
        publish_while_active(&stop, || {
            entered.send(()).unwrap();
            attempted.recv().unwrap();
            match received.recv_timeout(Duration::from_millis(250)) {
                Ok(()) => signalled_before_publication = true,
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                Err(error) => panic!("unexpected sender exit: {error}"),
            }
            published = true; // the ordered publication boundary
            Ok(())
        })
        .unwrap();
        worker.join().unwrap();
        assert!(published);
        assert!(!signalled_before_publication);
        assert_eq!(active(&stop), Err(CANCEL));
    });
    let mut attempted = false;
    assert_eq!(
        publish_while_active(&stop, || {
            attempted = true;
            Ok(())
        }),
        Err(CANCEL)
    );
    assert!(!attempted);
}
