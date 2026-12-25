use std::future::poll_fn;
use std::task::Poll;

use super::waited;
use crate::GpuError;

#[test]
fn a_device_that_is_not_ready_at_once_is_waited_for() {
    let mut asked = 0;
    let slow = poll_fn(|_| {
        asked += 1;
        if asked < 3 {
            return Poll::Pending;
        }
        Poll::Ready(Err(GpuError::NoDevice("asked three times".into())))
    });
    assert!(matches!(waited(slow), Err(GpuError::NoDevice(_))));
    assert_eq!(asked, 3);
}
