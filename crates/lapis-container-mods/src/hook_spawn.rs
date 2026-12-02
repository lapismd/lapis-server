use std::{
    io,
    process::{Child, Command},
    thread,
    time::Duration,
};

/// Linux may briefly retain a writable inode reference inherited by a concurrent
/// fork. ETXTBSY means exec never started; never retry a started child's wait.
pub(crate) fn spawn(command: &mut Command) -> io::Result<Child> {
    retry_busy(
        || command.spawn(),
        || thread::sleep(Duration::from_millis(10)),
    )
}

fn retry_busy<T>(
    mut spawn: impl FnMut() -> io::Result<T>,
    mut pause: impl FnMut(),
) -> io::Result<T> {
    for attempt in 0..6 {
        match spawn() {
            Err(error) if error.raw_os_error() == Some(libc::ETXTBSY) && attempt < 5 => pause(),
            result => return result,
        }
    }
    unreachable!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn busy_before_exec_can_recover_without_replaying_an_accepted_process() {
        let mut attempts = 0;
        let mut pauses = 0;
        let result = retry_busy(
            || {
                attempts += 1;
                if attempts < 3 {
                    Err(io::Error::from_raw_os_error(libc::ETXTBSY))
                } else {
                    Ok("one accepted child")
                }
            },
            || pauses += 1,
        )
        .unwrap();
        assert_eq!(result, "one accepted child");
        assert_eq!((attempts, pauses), (3, 2));
    }

    #[test]
    fn a_permanently_busy_executable_has_a_finite_failure_budget() {
        let mut attempts = 0;
        let result: io::Result<()> = retry_busy(
            || {
                attempts += 1;
                Err(io::Error::from_raw_os_error(libc::ETXTBSY))
            },
            || {},
        );
        assert_eq!(result.unwrap_err().raw_os_error(), Some(libc::ETXTBSY));
        assert_eq!(attempts, 6);
    }

    #[test]
    fn other_spawn_failures_are_never_retried() {
        let mut attempts = 0;
        let result: io::Result<()> = retry_busy(
            || {
                attempts += 1;
                Err(io::Error::from_raw_os_error(libc::ENOENT))
            },
            || panic!("no retry"),
        );
        assert_eq!(result.unwrap_err().raw_os_error(), Some(libc::ENOENT));
        assert_eq!(attempts, 1);
    }
}
