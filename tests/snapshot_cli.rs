use std::process::Command;

#[test]
fn snapshot_cli_emits_json_with_processes() {
    let output = Command::new(env!("CARGO_BIN_EXE_taskmgr"))
        .arg("--snapshot")
        .output()
        .expect("run snapshot");
    assert!(output.status.success(), "exit {:?}", output.status);
    let text = String::from_utf8_lossy(&output.stdout);
    for needle in [
        "\"cpu_pct\"",
        "\"per_core_pct\"",
        "\"mem_total_bytes\"",
        "\"processes\"",
        "\"process_count\"",
    ] {
        assert!(text.contains(needle), "missing {needle} in {text}");
    }
    assert!(text.contains("\"pid\":"));
}

#[test]
fn version_flag() {
    let output = Command::new(env!("CARGO_BIN_EXE_taskmgr"))
        .arg("--version")
        .output()
        .expect("run version");
    assert!(output.status.success());
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.starts_with("taskmgr "), "got {text}");
}
