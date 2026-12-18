//! Live check for the original launcher's closed-stdio guard.
//!
//! `entry` @ 0x1000005A8 calls `sub_100000608` @ 0x100000608 first; that
//! routine `fstat`s fds 0, 1 and 2 and, on `EBADF`, reopens the stream on
//! `/dev/null` (`"r"` for stdin, `"w"` for stdout/stderr). macOS starts a
//! Finder-launched app with those descriptors closed, so this test starts the
//! real binary the same way and checks it still draws its window and writes a
//! screenshot.

#![cfg(target_os = "macos")]

use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};

#[test]
fn the_app_starts_with_stdin_stdout_and_stderr_closed() {
    let dir = std::env::temp_dir().join(format!(
        "apifox-stdio-guard-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).expect("create temp folder");
    let png = dir.join("shot.png");

    let mut command = Command::new(env!("CARGO_BIN_EXE_apifox-studio"));
    command.arg("--screenshot").arg(&png);
    // SAFETY: the closure only calls `close` on inherited descriptors before
    // exec; it allocates nothing and touches no shared state.
    unsafe {
        command.pre_exec(|| {
            for fd in 0..=2 {
                libc::close(fd);
            }
            Ok(())
        });
    }
    let mut child = command.spawn().expect("start the app");

    let deadline = Instant::now() + Duration::from_secs(30);
    let status = loop {
        match child.try_wait().expect("wait for the app") {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                panic!("the app did not finish with stdio closed");
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    };

    let bytes = std::fs::read(&png)
        .unwrap_or_else(|error| panic!("no screenshot with stdio closed ({status:?}): {error}"));
    assert!(
        status.success(),
        "the app exited with {status:?} after reopening closed stdio"
    );
    assert!(
        bytes.len() > 1_000,
        "screenshot was only {} bytes",
        bytes.len()
    );
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n", "not a PNG");

    let _ = std::fs::remove_dir_all(&dir);
}
