//! ffmpeg must not reach anything but the video it should read.
#![cfg(target_os = "linux")]

use std::{fs, net::TcpListener, process::Command};

fn run(port: u16, command: &[&str]) -> (bool, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_porchside"))
        .args(["sandbox", &port.to_string()])
        .args(command)
        .env("PORCHSIDE_SETUP_CODE", "secret")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    (output.status.success(), text)
}

#[test]
fn only_reaches_programs_and_one_port() {
    let (_, status) = run(1, &["--check"]);
    assert!(status.starts_with("yes"), "{status}");

    let private = std::env::temp_dir().join(format!("porchside-{}", std::process::id()));
    fs::write(&private, "secret").unwrap();
    let path = private.to_str().unwrap();
    let (worked, text) = run(1, &["cat", path]);
    assert!(!worked && text.is_empty(), "it read a private file: {text}");
    let (worked, _) = run(1, &["touch", &format!("{path}-new")]);
    assert!(!worked, "it made a file");
    let (worked, _) = run(1, &["head", "-c", "1", "/usr/bin/env"]);
    assert!(worked, "it can't even read programs");
    let (_, text) = run(1, &["env"]);
    assert!(!text.contains("secret"), "it saw the settings: {text}");
    fs::remove_file(&private).unwrap();

    let [ours, other] = [(); 2].map(|()| TcpListener::bind("127.0.0.1:0").unwrap());
    let [ours, other] = [&ours, &other].map(|port| port.local_addr().unwrap().port());
    let connect = |to: u16| {
        let script = format!("exec 3<>/dev/tcp/127.0.0.1/{to}");
        run(ours, &["bash", "-c", &script]).0
    };
    assert!(connect(ours), "it can't reach Porchside");
    assert!(!connect(other), "it reached something else");
}
