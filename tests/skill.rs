// Author: David M. Anderson
// Built with AI assistance (Claude, Anthropic)

//! `--install-skill` and `--uninstall-skill`, run against a throwaway home directory. The
//! installed skill's stamp and `-V` have to name the same revision, or the stamp would call
//! a current skill stale.

use std::path::{Path, PathBuf};
use std::process::Command;

fn run(args: &[&str], home: &Path) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_xled"))
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "{args:?} failed");
    String::from_utf8(out.stdout).unwrap()
}

/// An empty home directory, unique to this test and process.
fn fresh_home(test: &str) -> PathBuf {
    let home = std::env::temp_dir().join(format!("xled-skill-{test}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home).unwrap();
    home
}

#[test]
fn the_stamp_names_the_revision_version_prints() {
    let home = fresh_home("stamp");

    let version = run(&["-V"], &home);
    let revision = version
        .trim()
        .strip_suffix(')')
        .and_then(|v| v.rsplit_once("(skill "))
        .map(|(_, r)| r.to_string())
        .unwrap_or_else(|| panic!("no skill revision in {version:?}"));
    assert_eq!(revision.len(), 8, "{version:?}");

    run(&["--install-skill"], &home);
    let skill = std::fs::read_to_string(home.join(".claude/skills/xled/SKILL.md")).unwrap();
    assert!(
        skill.contains(&format!("> This skill is revision {revision}.")),
        "the stamp does not match {version:?}"
    );
    assert!(run(&["--install-skill"], &home).contains("already current"));

    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn an_install_over_a_stale_skill_names_the_revision_it_replaced() {
    let home = fresh_home("update");
    let dest = home.join(".claude/skills/xled");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(
        dest.join("SKILL.md"),
        "> This skill is revision 0123abcd.\n",
    )
    .unwrap();

    let out = run(&["--install-skill"], &home);
    assert!(out.contains("(0123abcd → "), "{out}");
    let skill = std::fs::read_to_string(dest.join("SKILL.md")).unwrap();
    assert!(!skill.contains("0123abcd"));

    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn uninstall_removes_the_skill_and_leaves_its_neighbors() {
    let home = fresh_home("uninstall");
    let skills = home.join(".claude/skills");
    let neighbor = skills.join("other/SKILL.md");
    std::fs::create_dir_all(neighbor.parent().unwrap()).unwrap();
    std::fs::write(&neighbor, "other").unwrap();

    run(&["--install-skill"], &home);
    assert!(run(&["--uninstall-skill"], &home).contains("removed the skill"));
    assert!(!skills.join("xled").exists());
    assert!(neighbor.exists());
    assert!(run(&["--uninstall-skill"], &home).contains("no skill installed"));

    std::fs::remove_dir_all(&home).unwrap();
}

/// A symlinked skill points at a working tree: install must not write through it, and
/// uninstall must remove the link without touching the tree.
#[cfg(unix)]
#[test]
fn a_symlinked_skill_never_loses_its_target() {
    let home = fresh_home("symlink");
    let tree = home.join("tree");
    let link = home.join(".claude/skills/xled");
    std::fs::create_dir_all(&tree).unwrap();
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    std::fs::write(tree.join("SKILL.md"), "working copy").unwrap();
    std::os::unix::fs::symlink(&tree, &link).unwrap();

    assert!(run(&["--install-skill"], &home).contains("leaving it alone"));
    assert!(run(&["--uninstall-skill"], &home).contains("removed the symlink"));
    assert!(std::fs::symlink_metadata(&link).is_err());
    assert_eq!(
        std::fs::read_to_string(tree.join("SKILL.md")).unwrap(),
        "working copy"
    );

    std::fs::remove_dir_all(&home).unwrap();
}
