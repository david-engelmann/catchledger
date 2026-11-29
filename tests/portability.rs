//! Cross-platform portability pins for inline OS-string flag values.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

fn inline_flag(prefix: &str, path: &Path) -> OsString {
    let mut arg = OsString::from(prefix);
    arg.push(path.as_os_str());
    arg
}

fn scratch_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "catchledger-portability-{}-{tag}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the scratch directory stands");
    dir
}

const SYNTHETIC_RUNS: &str = "{\"workflow_runs\": [{\
    \"id\": 101, \
    \"name\": \"unit-checks\", \
    \"head_sha\": \"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\", \
    \"conclusion\": \"success\", \
    \"created_at\": \"2026-01-01T00:00:00Z\", \
    \"run_started_at\": \"2026-01-01T00:00:00Z\", \
    \"updated_at\": \"2026-01-01T00:01:00Z\"\
}]}\n";

const SYNTHETIC_GITLOG: &str =
    "commit aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nparents \ndate 2026-01-01T00:00:00Z\nsubject Initial synthetic commit\nA\tsrc/lib.rs\n";

#[test]
fn inline_equals_flags_build_scorecard_across_platforms() {
    let dir = scratch_dir("inline");
    let runs = dir.join("runs.json");
    let gitlog = dir.join("gitlog.txt");
    let ledger = dir.join("out").join("ledger.json");
    let report = dir.join("out").join("report.md");
    let packs = dir.join("out").join("packs");
    std::fs::write(&runs, SYNTHETIC_RUNS).expect("runs write");
    std::fs::write(&gitlog, SYNTHETIC_GITLOG).expect("gitlog writes");

    let output = Command::new(env!("CARGO_BIN_EXE_catchledger"))
        .arg(inline_flag("--ci-history=", &runs))
        .arg(inline_flag("--git-log=", &gitlog))
        .arg(inline_flag("--output=", &ledger))
        .arg(inline_flag("--report=", &report))
        .arg(inline_flag("--packs-dir=", &packs))
        .output()
        .expect("catchledger runs");
    assert_eq!(output.status.code(), Some(0));
    assert!(output.stderr.is_empty());
    assert!(ledger.exists());
    assert!(report.exists());
    assert!(packs.join("001-unit-checks.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(windows)]
#[test]
fn windows_inline_flag_preserves_unpaired_utf16_surrogate_path() {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    let dir = scratch_dir("wide-surrogate");
    let mut wide_name: Vec<u16> = "runs-".encode_utf16().collect();
    wide_name.push(0xD800);
    wide_name.extend(".json".encode_utf16());
    let runs = dir.join(OsString::from_wide(&wide_name));
    let gitlog = dir.join("gitlog.txt");
    let ledger = dir.join("out").join("ledger.json");
    let report = dir.join("out").join("report.md");
    let packs = dir.join("out").join("packs");
    std::fs::write(&runs, SYNTHETIC_RUNS).expect("surrogate-named runs write on NTFS");
    std::fs::write(&gitlog, SYNTHETIC_GITLOG).expect("gitlog writes");

    let mut ci_arg: Vec<u16> = "--ci-history=".encode_utf16().collect();
    ci_arg.extend(runs.as_os_str().encode_wide());

    let output = Command::new(env!("CARGO_BIN_EXE_catchledger"))
        .arg(OsString::from_wide(&ci_arg))
        .arg(inline_flag("--git-log=", &gitlog))
        .arg(inline_flag("--output=", &ledger))
        .arg(inline_flag("--report=", &report))
        .arg(inline_flag("--packs-dir=", &packs))
        .output()
        .expect("catchledger runs");
    assert_eq!(output.status.code(), Some(0));
    assert!(ledger.exists());
    let _ = std::fs::remove_dir_all(&dir);
}
