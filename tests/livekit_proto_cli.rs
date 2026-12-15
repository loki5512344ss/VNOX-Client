#![cfg(feature = "livekit-proto")]

//! CLI contract tests for the `vnox-livekit-proto` binary.
//! Only compiled with the `livekit-proto` feature, when the binary exists.

use std::process::Command;

fn proto_bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_vnox-livekit-proto"))
}

#[test]
fn help_lists_all_flags() -> anyhow::Result<()> {
    let output = proto_bin().arg("--help").output()?;
    assert!(output.status.success(), "--help must exit 0: {output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    for flag in ["--url", "--token", "--room"] {
        assert!(
            stdout.contains(flag),
            "--help output missing {flag}: {stdout}"
        );
    }
    Ok(())
}

#[test]
fn missing_required_args_exit_nonzero() -> anyhow::Result<()> {
    let output = proto_bin().output()?;
    assert!(!output.status.success(), "running without args must fail");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("--url"),
        "error should name --url: {stderr}"
    );
    Ok(())
}
