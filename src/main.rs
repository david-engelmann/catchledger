//! The `catchledger` command line over the Rust scorecard library.
//!
//! This binary exposes the flat command surface for building ledgers,
//! Markdown scorecards, per-check evidence packs, and optional token
//! cost documents, as well as the `--check-ledger`, `--check-report`,
//! `--check-packs`, and `--check-token-cost` verification modes. A
//! usage refusal exits with code 2 and prints the short usage line on
//! standard error, a tool refusal exits with code 2 and prints the
//! `catchledger error` line on standard error, and a clean run exits
//! with code 0 in silence. Argument values stay in operating system
//! string form end to end so path bytes reach the filesystem intact.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use catchledger::decimal::DecimalValue;
use catchledger::digest::sha256_bytes;
use catchledger::ingest::{
    ci_repo_label, parse_ci_document, parse_git_log, read_git_history_from_clone, GIT_TIME_LIMIT,
};
use catchledger::jsonvalue::JsonValue;
use catchledger::ledger::{
    build_evidence_packs, build_ledger, validate_evidence_pack, validate_evidence_packs,
    validate_ledger, LedgerInputs, DEFAULT_COST_PER_MINUTE,
};
use catchledger::reader::{could_not_be_read_wording, not_valid_json_wording, read_json_document};
use catchledger::render::render_json;
use catchledger::report::{build_report, validate_report};
use catchledger::{
    build_token_figures, read_token_price, read_token_usage, token_cost_document,
    validate_token_cost,
};
use catchledger::{validate_canary_document, CatchledgerError};

const USAGE: &str = "usage: catchledger --ci-history PATH (--git-log PATH | --git-repo PATH) [--canaryfield-results PATH] --output PATH --report PATH --packs-dir DIR [--repo-label TEXT] [--cost-per-minute TEXT] [--token-usage PATH --token-output PATH] [--price-per-input-token TEXT] [--price-per-output-token TEXT] [--check-token-cost PATH] [--check-report PATH] [--check-packs DIR] [--check-ledger PATH]";

const HELP: &str = "usage: catchledger --ci-history PATH (--git-log PATH | --git-repo PATH) [--canaryfield-results PATH] --output PATH --report PATH --packs-dir DIR [--repo-label TEXT] [--cost-per-minute TEXT] [--token-usage PATH --token-output PATH] [--price-per-input-token TEXT] [--price-per-output-token TEXT] [--check-token-cost PATH] [--check-report PATH] [--check-packs DIR] [--check-ledger PATH]

build a conservative per check scorecard from local CI and Git history
";

struct FlagSpec {
    name: &'static str,
    required: bool,
}

const EVIDENCE_PACKS_READ: &str = "the evidence packs could not be read";
const CHECK_USAGE_MESSAGE: &str = "the check mode stands on a usage document";

const FLAGS: &[FlagSpec] = &[
    FlagSpec {
        name: "ci-history",
        required: true,
    },
    FlagSpec {
        name: "git-log",
        required: false,
    },
    FlagSpec {
        name: "git-repo",
        required: false,
    },
    FlagSpec {
        name: "canaryfield-results",
        required: false,
    },
    FlagSpec {
        name: "output",
        required: true,
    },
    FlagSpec {
        name: "report",
        required: true,
    },
    FlagSpec {
        name: "packs-dir",
        required: true,
    },
    FlagSpec {
        name: "repo-label",
        required: false,
    },
    FlagSpec {
        name: "cost-per-minute",
        required: false,
    },
    FlagSpec {
        name: "token-usage",
        required: false,
    },
    FlagSpec {
        name: "token-output",
        required: false,
    },
    FlagSpec {
        name: "price-per-input-token",
        required: false,
    },
    FlagSpec {
        name: "price-per-output-token",
        required: false,
    },
    FlagSpec {
        name: "check-token-cost",
        required: false,
    },
    FlagSpec {
        name: "check-report",
        required: false,
    },
    FlagSpec {
        name: "check-packs",
        required: false,
    },
    FlagSpec {
        name: "check-ledger",
        required: false,
    },
];

/// The values of the door reading, each standing as the operating
/// system handed it over.
type Values = HashMap<&'static str, OsString>;

fn token_bytes(token: &OsString) -> Cow<'_, [u8]> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Cow::Borrowed(token.as_os_str().as_bytes())
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        Cow::Owned(
            token
                .as_os_str()
                .encode_wide()
                .map(|unit| if unit < 0x80 { unit as u8 } else { 0x80 })
                .collect(),
        )
    }
    #[cfg(not(any(unix, windows)))]
    {
        Cow::Owned(token.to_string_lossy().into_owned().into_bytes())
    }
}

fn inline_os_value(token: &OsString, after_equal: &[u8]) -> OsString {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        let _ = token;
        OsString::from_vec(after_equal.to_vec())
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::{OsStrExt, OsStringExt};
        let _ = after_equal;
        let wide: Vec<u16> = token.as_os_str().encode_wide().collect();
        let equal = wide
            .iter()
            .position(|unit| *unit == u16::from(b'='))
            .expect("an inline value follows an equals sign");
        OsString::from_wide(&wide[equal + 1..])
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = token;
        OsString::from(String::from_utf8_lossy(after_equal).into_owned())
    }
}

/// The negative number shapes the Python argument reader does not
/// treat as option strings, a minus then digits with an optional
/// fractional part.
fn is_negative_number(token: &[u8]) -> bool {
    if token.first() != Some(&b'-') {
        return false;
    }
    let body = &token[1..];
    if body.is_empty() {
        return false;
    }
    if body.iter().all(|byte| byte.is_ascii_digit()) {
        return true;
    }
    match body.iter().position(|byte| *byte == b'.') {
        Some(dot) => {
            let (whole, fraction) = (&body[..dot], &body[dot + 1..]);
            whole.iter().all(|byte| byte.is_ascii_digit())
                && !fraction.is_empty()
                && fraction.iter().all(|byte| byte.is_ascii_digit())
        }
        None => false,
    }
}

/// Whether a token standing after a flag reads as a further option
/// string to the argument reader, in which case the flag stands
/// without its value.
fn looks_like_option(token: &[u8]) -> bool {
    token.len() > 1 && token[0] == b'-' && !is_negative_number(token)
}

/// Whether a single dash token is the help flag standing first in
/// a cluster of short flags. The Python argument reader expands a
/// cluster letter by letter, so the help flag fires where it
/// stands first, ahead of any letter it does not know, and a
/// cluster that carries an equals sign after the help letter is
/// the help flag carrying an explicit value, which that reader
/// refuses rather than answers.
fn is_help_cluster(token: &[u8]) -> bool {
    token.len() > 1
        && token[0] == b'-'
        && token[1] != b'-'
        && !is_negative_number(token)
        && token[1] == b'h'
        && (token.len() == 2 || token[2] != b'=')
}

enum LongMatch {
    Flag(usize),
    Help,
    Ambiguous,
    Unknown,
}

/// Match a long flag name against the flags of the door and the
/// help flag, exactly first and then by a prefix that names one
/// alone.
fn match_long(name: &[u8]) -> LongMatch {
    if name.is_empty() {
        return LongMatch::Unknown;
    }
    if name == b"help" {
        return LongMatch::Help;
    }
    for (index, spec) in FLAGS.iter().enumerate() {
        if spec.name.as_bytes() == name {
            return LongMatch::Flag(index);
        }
    }
    let mut found: Option<LongMatch> = None;
    let mut ambiguous = false;
    if b"help".starts_with(name) {
        found = Some(LongMatch::Help);
    }
    for (index, spec) in FLAGS.iter().enumerate() {
        if spec.name.as_bytes().starts_with(name) {
            if found.is_some() {
                ambiguous = true;
            }
            found = Some(LongMatch::Flag(index));
        }
    }
    if ambiguous {
        LongMatch::Ambiguous
    } else {
        found.unwrap_or(LongMatch::Unknown)
    }
}

enum Scan {
    Help,
    UsageError,
    Parsed(Values),
}

/// Read the arguments of the door the way the Python argument
/// reader reads them. An ambiguous prefix and a flag standing
/// without its value refuse the reading at the point they stand,
/// and so does the second of the two history source flags, whose
/// conflict the Python reader raises as it takes the second one.
/// A word or flag the door does not take is set aside and refuses
/// the reading once the scan ends, so a help flag standing after
/// one still answers. The separator word ends the option reading
/// and every word after it is set aside the same way. A flag given
/// more than once keeps its last value. A single dash token reads
/// as a cluster of short flags, the help flag firing where it
/// stands first in one.
fn scan(args: &[OsString]) -> Scan {
    let mut values: Values = HashMap::new();
    let mut refused_at_end = false;
    let mut after_separator = false;
    let mut position = 0;
    while position < args.len() {
        let token = &args[position];
        let tok_cow = token_bytes(token);
        let tok: &[u8] = &tok_cow;
        if after_separator {
            refused_at_end = true;
            position += 1;
            continue;
        }
        if tok == b"--" {
            after_separator = true;
            refused_at_end = true;
            position += 1;
            continue;
        }
        if tok == b"-h" || is_help_cluster(tok) {
            return Scan::Help;
        }
        if let Some(long) = tok.strip_prefix(b"--") {
            let (name, inline) = match long.iter().position(|byte| *byte == b'=') {
                Some(equal) => (
                    &long[..equal],
                    Some(inline_os_value(token, &long[equal + 1..])),
                ),
                None => (long, None),
            };
            match match_long(name) {
                LongMatch::Help => {
                    if inline.is_some() {
                        return Scan::UsageError;
                    }
                    return Scan::Help;
                }
                LongMatch::Ambiguous => return Scan::UsageError,
                LongMatch::Unknown => {
                    refused_at_end = true;
                    position += 1;
                }
                LongMatch::Flag(index) => {
                    let spec = &FLAGS[index];
                    let value = match inline {
                        Some(value) => {
                            position += 1;
                            value
                        }
                        None => match args.get(position + 1) {
                            Some(value) if !looks_like_option(&token_bytes(value)) => {
                                let value = value.clone();
                                position += 2;
                                value
                            }
                            _ => return Scan::UsageError,
                        },
                    };
                    // The two history sources exclude each other, and
                    // the Python reader raises that conflict as it
                    // takes the second one, ahead of any help flag
                    // standing later in the line.
                    let other = match spec.name {
                        "git-log" => Some("git-repo"),
                        "git-repo" => Some("git-log"),
                        _ => None,
                    };
                    if let Some(other) = other {
                        if values.contains_key(other) {
                            return Scan::UsageError;
                        }
                    }
                    values.insert(spec.name, value);
                }
            }
            continue;
        }
        refused_at_end = true;
        position += 1;
    }
    if refused_at_end {
        return Scan::UsageError;
    }
    let checking_token = values.contains_key("check-token-cost");
    let checking_report = values.contains_key("check-report");
    let checking_packs = values.contains_key("check-packs");
    let checking_ledger = values.contains_key("check-ledger");
    let checking = checking_token || checking_report || checking_packs || checking_ledger;
    for spec in FLAGS {
        if spec.required && !values.contains_key(spec.name) {
            if checking && matches!(spec.name, "output" | "report" | "packs-dir") {
                continue;
            }
            return Scan::UsageError;
        }
    }
    if values.contains_key("git-log") == values.contains_key("git-repo") {
        return Scan::UsageError;
    }
    if checking_token {
        if !values.contains_key("token-usage")
            || values.contains_key("token-output")
            || values.contains_key("output")
            || values.contains_key("report")
            || values.contains_key("packs-dir")
            || checking_report
            || checking_packs
            || checking_ledger
        {
            return Scan::UsageError;
        }
    } else if checking_report {
        if values.contains_key("token-output")
            || values.contains_key("output")
            || values.contains_key("report")
            || values.contains_key("packs-dir")
            || checking_packs
            || checking_ledger
        {
            return Scan::UsageError;
        }
    } else if checking_packs {
        if values.contains_key("token-output")
            || values.contains_key("output")
            || values.contains_key("report")
            || values.contains_key("packs-dir")
            || checking_ledger
        {
            return Scan::UsageError;
        }
    } else if checking_ledger {
        if values.contains_key("token-output")
            || values.contains_key("output")
            || values.contains_key("report")
            || values.contains_key("packs-dir")
        {
            return Scan::UsageError;
        }
    } else if values.contains_key("token-usage") != values.contains_key("token-output") {
        return Scan::UsageError;
    }
    Scan::Parsed(values)
}

fn need<'a>(values: &'a Values, name: &str) -> &'a OsString {
    values
        .get(name)
        .expect("a required flag stands once the reading accepts")
}

fn path_of(values: &Values, name: &str) -> PathBuf {
    PathBuf::from(need(values, name))
}

/// The text of the price word. The shell reads three classes of
/// word and this helper carries only the price. The path words
/// never pass through it, standing as bytes for the filesystem
/// end to end. The repository label word stands apart in the
/// door, refused there where it is not UTF-8 text, because the
/// label flows into the outputs as data no grammar reads. The
/// price word a decimal grammar reads, and no price that grammar
/// accepts can contain the replacement character, so a word
/// carrying a byte that is not UTF-8 reads here with that
/// character standing in it and refuses as no price, while a
/// word that stands whole as UTF-8 passes through unchanged.
fn word_text(value: &OsString) -> String {
    value.to_string_lossy().into_owned()
}

fn refusal(error: CatchledgerError) -> String {
    error.message().to_string()
}

/// Read one JSON document under its label exactly as the Python
/// reader does, the bytes as they stand on disk, refusing a read
/// failure and a decode failure in the reader wordings, and
/// returning the document beside the digest of its bytes.
fn read_document(path: &std::path::Path, label: &str) -> Result<(JsonValue, String), String> {
    let data = std::fs::read(path).map_err(|_| could_not_be_read_wording(label))?;
    let digest = sha256_bytes(&data);
    let text = String::from_utf8(data).map_err(|_| not_valid_json_wording(label))?;
    let document = read_json_document(&text, label).map_err(refusal)?;
    Ok((document, digest))
}

/// Write one output file the way the Python write helper does,
/// creating the directory path where it does not stand, with the
/// one refusal wording every write failure carries.
fn write_text(path: &std::path::Path, text: &str) -> Result<(), String> {
    let outcome = (|| -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)?;
            }
        }
        std::fs::write(path, text)
    })();
    outcome.map_err(|_| "an output could not be written".to_string())
}

fn door(values: &Values) -> Result<(), String> {
    let (ci_document, ci_digest) =
        read_document(&path_of(values, "ci-history"), "workflow run export")?;
    let runs = parse_ci_document(&ci_document).map_err(refusal)?;

    let (commits, git_digest) = match values.get("git-log") {
        Some(log_path) => {
            let git_data = std::fs::read(PathBuf::from(log_path))
                .map_err(|_| "the Git history export could not be read".to_string())?;
            let git_text = String::from_utf8(git_data.clone())
                .map_err(|_| "the Git history export is not UTF-8 text".to_string())?;
            let digest = sha256_bytes(&git_data);
            let commits = parse_git_log(&git_text).map_err(refusal)?;
            (commits, digest)
        }
        None => read_git_history_from_clone(&path_of(values, "git-repo"), GIT_TIME_LIMIT)
            .map_err(refusal)?,
    };

    let (canary_document, canary_digest) = match values.get("canaryfield-results") {
        Some(path) => {
            let (document, digest) = read_document(&PathBuf::from(path), "canaryfield result")?;
            validate_canary_document(&document).map_err(refusal)?;
            (Some(document), Some(digest))
        }
        None => (None, None),
    };

    let (usage, usage_digest) = match values.get("token-usage") {
        Some(path) => {
            let (document, digest) = read_document(&PathBuf::from(path), "token usage")?;
            let usage = read_token_usage(&document).map_err(refusal)?;
            (Some(usage), Some(digest))
        }
        None => (None, None),
    };
    let input_price_text = match values.get("price-per-input-token") {
        Some(text) => word_text(text),
        None => "0".to_string(),
    };
    let output_price_text = match values.get("price-per-output-token") {
        Some(text) => word_text(text),
        None => "0".to_string(),
    };
    let (input_price, output_price) = match &usage {
        Some(_) => (
            read_token_price(&input_price_text, "input").map_err(refusal)?,
            read_token_price(&output_price_text, "output").map_err(refusal)?,
        ),
        None => (DecimalValue::from_i64(0), DecimalValue::from_i64(0)),
    };

    // The label is the one argument word that flows into the
    // outputs as data, so a label whose bytes are not UTF-8 text
    // refuses here where the label is resolved, ahead of every
    // write. An empty label and an absent label fall back to the
    // document label, as the Python truthiness reading does.
    let repo = match values.get("repo-label") {
        Some(label) => match label.to_str() {
            Some(text) if !text.is_empty() => text.to_string(),
            Some(_) => ci_repo_label(&ci_document),
            None => return Err("the repository label is not UTF-8 text".to_string()),
        },
        None => ci_repo_label(&ci_document),
    };
    let price = match values.get("cost-per-minute") {
        Some(text) => word_text(text),
        None => DEFAULT_COST_PER_MINUTE.to_string(),
    };
    let inputs = LedgerInputs {
        repo,
        cost_per_minute: price,
        ci_history_sha256: Some(ci_digest),
        git_history_sha256: Some(git_digest),
        canaryfield_results_sha256: canary_digest,
        canaryfield_document: canary_document,
    };
    let ledger = build_ledger(&runs, &commits, &inputs).map_err(refusal)?;
    let packs = build_evidence_packs(&ledger).map_err(|error| error.message().to_string())?;
    let figures = match &usage {
        Some(usage) => Some(
            build_token_figures(&ledger, &runs, usage, &input_price, &output_price)
                .map_err(refusal)?,
        ),
        None => None,
    };

    let ledger_text = render_json(&ledger);
    if let Some(check_path) = values.get("check-token-cost") {
        let (supplied, _supplied_digest) = read_document(&PathBuf::from(check_path), "token cost")?;
        let figures = figures.expect(CHECK_USAGE_MESSAGE);
        let usage_digest = usage_digest.expect(CHECK_USAGE_MESSAGE);
        validate_token_cost(
            &supplied,
            &figures,
            &inputs.repo,
            &input_price_text,
            &output_price_text,
            &usage_digest,
            &sha256_bytes(ledger_text.as_bytes()),
        )
        .map_err(refusal)?;
        return Ok(());
    }
    if let Some(check_path) = values.get("check-report") {
        let supplied = std::fs::read(PathBuf::from(check_path))
            .map_err(|_| "the report could not be read".to_string())?;
        validate_report(&supplied, &ledger, figures.as_ref()).map_err(refusal)?;
        return Ok(());
    }
    if let Some(check_dir) = values.get("check-packs") {
        let entries = std::fs::read_dir(PathBuf::from(check_dir))
            .map_err(|_| EVIDENCE_PACKS_READ.to_string())?;
        let mut supplied = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|_| EVIDENCE_PACKS_READ.to_string())?;
            let filename = entry.file_name().to_string_lossy().into_owned();
            if filename.ends_with(".json") {
                let (document, _digest) = read_document(&entry.path(), "evidence pack")?;
                supplied.push((filename, document));
            }
        }
        validate_evidence_packs(&supplied, &ledger).map_err(|error| error.message().to_string())?;
        return Ok(());
    }
    if let Some(check_path) = values.get("check-ledger") {
        let (supplied, _supplied_digest) = read_document(&PathBuf::from(check_path), "ledger")?;
        validate_ledger(&supplied, &ledger).map_err(refusal)?;
        return Ok(());
    }
    write_text(&path_of(values, "output"), &ledger_text)?;
    let report = build_report(&ledger, figures.as_ref()).map_err(refusal)?;
    write_text(&path_of(values, "report"), &report)?;
    let packs_dir = path_of(values, "packs-dir");
    std::fs::create_dir_all(&packs_dir)
        .map_err(|_| "the evidence pack directory could not be created".to_string())?;
    for (filename, pack) in &packs {
        write_text(&packs_dir.join(filename), &render_json(pack))?;
    }
    for (filename, _) in &packs {
        let (written, _digest) = read_document(&packs_dir.join(filename), "written evidence pack")?;
        validate_evidence_pack(&written, &ledger).map_err(|error| error.message().to_string())?;
    }
    if let (Some(figures), Some(usage_digest)) = (&figures, &usage_digest) {
        let document = token_cost_document(
            figures,
            &inputs.repo,
            &input_price_text,
            &output_price_text,
            usage_digest,
            &sha256_bytes(ledger_text.as_bytes()),
        );
        write_text(&path_of(values, "token-output"), &render_json(&document))?;
    }
    Ok(())
}

fn print_stdout(text: &str) {
    let stdout = std::io::stdout();
    let mut handle = stdout.lock();
    let _ = handle.write_all(text.as_bytes());
    let _ = handle.flush();
}

fn print_stderr(bytes: &[u8]) {
    let stderr = std::io::stderr();
    let mut handle = stderr.lock();
    let _ = handle.write_all(bytes);
    let _ = handle.flush();
}

fn run(args: &[OsString]) -> u8 {
    match scan(args) {
        Scan::Help => {
            print_stdout(HELP);
            0
        }
        Scan::UsageError => {
            print_stderr(USAGE.as_bytes());
            print_stderr(b"\n");
            2
        }
        Scan::Parsed(values) => match door(&values) {
            Ok(()) => 0,
            Err(message) => {
                print_stderr(format!("catchledger error: {message}\n").as_bytes());
                2
            }
        },
    }
}

const WORKER_STACK_BYTES: usize = 64 * 1024 * 1024;

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let code = std::thread::Builder::new()
        .stack_size(WORKER_STACK_BYTES)
        .spawn(move || run(&args))
        .expect("the worker thread spawns")
        .join()
        .expect("the worker thread finishes");
    ExitCode::from(code)
}
