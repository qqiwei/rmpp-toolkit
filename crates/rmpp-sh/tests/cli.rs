//! End-to-end checks for the CLI's contract: exit codes and the essentials of
//! the usage text. These run the real binary, so a broken format string or a
//! bad exit code is caught before a user sees it.

use std::process::Command;

fn run(args: &[&str]) -> std::process::Output {
    run_with(args, &[])
}

fn run_with(args: &[&str], envs: &[(&str, &str)]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rmpp-sh"));
    command.args(args);
    for (key, value) in envs {
        command.env(key, value);
    }
    command.output().expect("the rmpp-sh binary must run")
}

fn stderr(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn help_lists_every_option() {
    let out = run(&["--help"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let order = [
        "--sh=COMMAND",
        "--push LOCAL REMOTE",
        "--through=usb|wifi|auto",
        "--host=HOST",
        "--scan=rmpp|all",
        "--wifi=on|off",
        "--version",
        "--help",
    ];
    let mut last = 0;
    for needle in order {
        let at = stdout
            .find(needle)
            .unwrap_or_else(|| panic!("missing {needle:?} in:\n{stdout}"));
        assert!(at >= last, "{needle:?} is out of order in:\n{stdout}");
        last = at;
    }
}

#[test]
fn help_examples_stop_after_the_sh_group() {
    let out = run(&["--help"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    let examples = stdout
        .split_once("EXAMPLES:")
        .map(|(_, examples)| examples)
        .expect("EXAMPLES section");

    assert!(
        examples.contains("--sh='rm-ssh-over-wlan on'"),
        "examples:\n{examples}"
    );
    for absent in ["--push", "--through", "--host", "--scan", "--wifi"] {
        assert!(
            !examples.contains(absent),
            "{absent:?} should not be in the examples:\n{examples}"
        );
    }
}

#[test]
fn help_and_version_are_available_as_long_options() {
    let out = run(&["--help"]);
    assert!(out.status.success());

    let out = run(&["--version"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains(env!("CARGO_PKG_VERSION")),
        "stdout:\n{stdout}"
    );
}

#[test]
fn options_work_alongside_help() {
    let out = run(&["--through=usb", "--help"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("--through=usb|wifi|auto"),
        "stdout:\n{stdout}"
    );
}

#[test]
fn bare_words_point_at_the_replacement_options() {
    let out = run(&["push"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("not an option"),
        "stderr:\n{}",
        stderr(&out)
    );

    let out = run(&["uname -a"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("--sh"), "stderr:\n{}", stderr(&out));
}

#[test]
fn push_requires_both_values() {
    let out = run(&["--push", "./only-source"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("--push <local> <remote>"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn push_rejects_a_missing_local_path_before_touching_the_network() {
    let out = run(&["--push", "/nonexistent/rmpp-sh-test", "/home/root/x/"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("no such file or directory"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn push_rejects_unknown_flags() {
    let out = run(&["--push", "./a", "/b", "--force"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("unknown flag"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn push_explains_the_legacy_transport_flag() {
    let out = run(&["--push", "./a", "/b", "--usb"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("--through=usb"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn unknown_flags_are_reported_without_touching_the_network() {
    let out = run(&["--bogus"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("unknown flag"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn legacy_usb_flag_points_at_through() {
    let out = run(&["--usb"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("--through=usb"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn bare_wifi_points_at_the_transport_and_the_switch() {
    let out = run(&["--wifi"]);
    assert!(!out.status.success());
    let text = stderr(&out);
    assert!(
        text.contains("--through=wifi") && text.contains("on or off"),
        "stderr:\n{text}"
    );
}

#[test]
fn wifi_switch_rejects_misuse_before_touching_the_device() {
    let out = run(&["--wifi=off", "--host", "192.0.2.2"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("drop --host"),
        "stderr:\n{}",
        stderr(&out)
    );

    let out = run(&["--wifi=on", "--through=wifi"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("USB cable"),
        "stderr:\n{}",
        stderr(&out)
    );

    let out = run(&["--wifi=maybe"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("on or off"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn through_reaches_push_from_anywhere_on_the_line() {
    let out = run(&[
        "--through=usb",
        "--push",
        "/nonexistent/rmpp-sh-test",
        "/home/root/x/",
    ]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("no such file or directory"),
        "stderr:\n{}",
        stderr(&out)
    );

    let out = run(&[
        "--push",
        "/nonexistent/rmpp-sh-test",
        "/home/root/x/",
        "--through=wifi",
    ]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("no such file or directory"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn actions_are_mutually_exclusive() {
    let out = run(&["--wifi=on", "--push", "./a", "/b"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("choose one action"),
        "stderr:\n{}",
        stderr(&out)
    );

    let out = run(&["--wifi=off", "--scan"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("choose one action"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn a_bad_through_value_is_rejected() {
    let out = run(&["--through=lan"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("usb, wifi or auto"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn through_and_host_cannot_be_combined() {
    let out = run(&["--through=usb", "--host=10.11.99.1"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("alternatives"),
        "stderr:\n{}",
        stderr(&out)
    );

    let out = run(&["--host=10.11.99.1", "--through=wifi"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("--through"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[cfg(unix)]
#[test]
fn scan_consumes_lan_scan_jsonl_when_it_is_available() {
    use std::os::unix::fs::PermissionsExt;

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("rmpp-sh-lan-scan-{stamp}"));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("lan-scan");
    std::fs::write(
        &script,
        "#!/bin/sh\nprintf '%s\\n' '{\"schema\": 1, \"ip\": \"10.11.99.7\", \"port\": 22, \"kind\": \"ssh\", \"detail\": \"unlocked · SSH-2.0-dropbear\", \"evidence\": {\"gate\": \"unlocked\", \"banner\": \"SSH-2.0-dropbear\"}}'\n",
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    let out = run_with(
        &["--scan", "--through=wifi"],
        &[("LAN_SCAN", script.to_str().unwrap())],
    );
    let _ = std::fs::remove_dir_all(&dir);

    assert!(out.status.success(), "stderr:\n{}", stderr(&out));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("10.11.99.7"), "stdout:\n{stdout}");
    assert!(stdout.contains("unlocked"), "stdout:\n{stdout}");
}

#[test]
fn scan_rejects_unknown_flags() {
    let out = run(&["--scan", "--widen"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("unknown flag"),
        "stderr:\n{}",
        stderr(&out)
    );

    let out = run(&["--scan=maybe"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("rmpp or all"),
        "stderr:\n{}",
        stderr(&out)
    );
}

#[test]
fn legacy_all_points_at_the_scan_value() {
    let out = run(&["--all"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("--scan=all"),
        "stderr:\n{}",
        stderr(&out)
    );
}
