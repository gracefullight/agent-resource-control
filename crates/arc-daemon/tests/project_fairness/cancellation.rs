use super::{queue_state, Owned};

pub(super) const BATCH: usize = 4;

pub(super) fn signal(waiter: &Owned) {
    assert_eq!(
        unsafe { libc::kill(waiter.child.id() as i32, libc::SIGTERM) },
        0
    );
}

pub(super) fn cancel_queued(queued: &mut [Owned], db: &rusqlite::Connection) {
    // B holds the only permit. Reap and verify each independent cancellation
    // before issuing the next batch to the daemon.
    for batch in queued.chunks_mut(BATCH) {
        for waiter in batch.iter() {
            signal(waiter);
        }
        for waiter in batch {
            let pid = waiter.child.id();
            let status = waiter.wait("cancelled project A wrapper").unwrap();
            assert!(!status.success(), "wrapper {pid}: {status:?}");
            assert_eq!(
                queue_state(db, pid).as_deref(),
                Some("CANCELLED"),
                "wrapper {pid}"
            );
        }
    }
}
