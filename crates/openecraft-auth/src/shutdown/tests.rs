use super::*;
use std::time::Duration;

/// One test for both signals: they go to the whole test process.
#[tokio::test]
async fn sigterm_and_ctrl_c_stop_the_server() {
    for signal in ["TERM", "INT"] {
        let mut stop = std::pin::pin!(stop_requested());
        // The first poll sets the handlers; without them the signal would end the tests.
        assert!(tokio::time::timeout(Duration::from_millis(50), &mut stop).await.is_err(), "stopped before {signal}");
        let sent = std::process::Command::new("sh").args(["-c", &format!("kill -{signal} {}", std::process::id())]).status().unwrap();
        assert!(sent.success());
        assert!(tokio::time::timeout(Duration::from_secs(30), stop).await.is_ok(), "{signal} does not stop the server");
    }
}
