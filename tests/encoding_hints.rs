// Author: David M. Anderson
// Built with AI assistance (Claude, Anthropic)

//! A file that is not UTF-8 is refused, and the message names the `iconv` command that
//! converts it.

use std::path::PathBuf;
use std::process::Command;

/// Run an inspect over a file holding `bytes`; return its path and stderr.
fn refusal(name: &str, bytes: &[u8]) -> (PathBuf, String) {
    let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/target/test-tmp"));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_xled"))
        .arg("A")
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    (path, String::from_utf8(out.stderr).unwrap())
}

#[test]
fn a_recognized_encoding_is_named_in_the_hint() {
    let mut bytes = vec![0xff, 0xfe];
    bytes.extend("name\ncafé\n".encode_utf16().flat_map(u16::to_le_bytes));
    let (path, e) = refusal("hint-utf16.csv", &bytes);
    assert!(e.contains("appears to be UTF-16"), "{e}");
    assert!(e.contains("hint: iconv -f UTF-16LE -t UTF-8"), "{e}");
    assert!(e.contains(path.to_str().unwrap()), "{e}");
}

#[test]
fn an_unidentified_encoding_gets_a_suggested_conversion() {
    let (_, e) = refusal("hint-latin1.csv", b"name\ncaf\xe9\n");
    assert!(e.contains("its encoding could not be identified"), "{e}");
    assert!(e.contains("iconv -f WINDOWS-1252 -t UTF-8"), "{e}");
}
