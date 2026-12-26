use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

/// The header the captured script gives each case, when it signs the request at all.
pub fn tokens(script: &Path, cases: &[Value]) -> Vec<Option<String>> {
    run(&[script], cases)
}

/// What `snippet` evaluates to in the browser of `case`.
pub fn evaluate(script: &Path, snippet: &Path, case: &Value) -> String {
    let results = run(&[script, snippet], std::slice::from_ref(case));
    results.into_iter().next().flatten().unwrap()
}

fn run(scripts: &[&Path], cases: &[Value]) -> Vec<Option<String>> {
    let mut node = Command::new("node")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/integrity/oracle.js"))
        .args(scripts)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("node is required for this test");

    let input = serde_json::to_vec(cases).unwrap();
    node.stdin.take().unwrap().write_all(&input).unwrap();
    let output = node.wait_with_output().unwrap();
    assert!(output.status.success());

    serde_json::from_slice(&output.stdout).unwrap()
}
