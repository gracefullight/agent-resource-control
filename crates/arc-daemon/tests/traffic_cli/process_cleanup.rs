// Include the helpers here so the cleanup tests keep their existing libtest paths.
include!("process_cleanup_support.rs");

#[cfg(test)]
mod capture_retry_tests {
    use super::*;

    #[test]
    fn transient_unknown_identity_can_recover_without_becoming_absence() {
        let identity = ProcessIdentity::capture(std::process::id()).unwrap();
        let mut observations = 0;
        let result = retry_capture_with(
            || {
                observations += 1;
                capture_with(
                    identity.pid,
                    |_| {
                        if observations == 1 {
                            Err(io::Error::other("transition"))
                        } else {
                            Ok(identity.clone())
                        }
                    },
                    |_| Ok(false),
                )
            },
            || true,
        )
        .unwrap();
        assert_eq!(result, Some(identity));
        assert_eq!(observations, 2);
    }

    #[test]
    fn retry_returns_absence_only_after_an_independent_disappearance_probe() {
        let mut observations = 0;
        let result = retry_capture_with(
            || {
                observations += 1;
                capture_with(
                    42,
                    |_| Err(io::Error::other("transition")),
                    |_| Ok(observations == 2),
                )
            },
            || true,
        )
        .unwrap();
        assert_eq!(result, None);
        assert_eq!(observations, 2);
    }

    #[test]
    fn persistent_denial_exhausts_the_retry_bound_and_remains_an_error() {
        let mut observations = 0;
        let mut retries = 2;
        let result = retry_capture_with(
            || {
                observations += 1;
                capture_with(
                    42,
                    |_| Err(io::Error::from(io::ErrorKind::PermissionDenied)),
                    |_| Ok(false),
                )
            },
            || {
                let more = retries > 0;
                retries -= i32::from(more);
                more
            },
        );
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::PermissionDenied);
        assert_eq!(observations, 3);
    }
}
