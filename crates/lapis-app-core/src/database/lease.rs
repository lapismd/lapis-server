use std::fs::File;

pub(super) struct Lease(pub(super) File);

impl Drop for Lease {
    fn drop(&mut self) {
        // A concurrently spawning child can retain this open-file description.
        // Closing only our descriptor would leave its flock alive after teardown.
        let _ = self.0.unlock();
    }
}
