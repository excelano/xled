// Author: David M. Anderson
// Built with AI assistance (Claude, Anthropic)

//! The REPL: a live buffer edited in place, saved deliberately. Word commands —
//! `preview <cmd>`, `undo`, `write [path]`, `help`, `quit` — sit alongside ordinary
//! `address command` lines. Nothing is written to disk until `write`.

use rustyline::error::ReadlineError;
use rustyline::DefaultEditor;
use xled::{model::Buffer, parser, session::Session, XledError};

/// Whether the loop reads another line.
#[derive(Debug, PartialEq)]
enum Next {
    Prompt,
    Quit,
}

pub fn run(buf: Buffer, source: Option<String>) -> xled::Result<()> {
    let mut sess = Session::new(buf, source);
    let mut rl = DefaultEditor::new().map_err(|e| XledError::Io(e.to_string()))?;

    let mut warned = false;
    loop {
        match rl.readline("xled> ") {
            Ok(line) => {
                warned = false;
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let _ = rl.add_history_entry(line);
                if handle(&mut sess, line) == Next::Quit {
                    break;
                }
            }
            Err(ReadlineError::Interrupted) | Err(ReadlineError::Eof) => {
                if interrupt(&sess, &mut warned) == Next::Quit {
                    break;
                }
            }
            Err(e) => return Err(XledError::Io(e.to_string())),
        }
    }
    Ok(())
}

/// Answer Ctrl-C or Ctrl-D. Unsaved changes hold the session open once; a second press with
/// no line entered in between discards them.
fn interrupt(sess: &Session, warned: &mut bool) -> Next {
    if !sess.dirty || *warned {
        return Next::Quit;
    }
    eprintln!("unsaved changes — `write` to save, or press again to discard");
    *warned = true;
    Next::Prompt
}

/// Carry out one trimmed, non-empty line.
fn handle(sess: &mut Session, line: &str) -> Next {
    let (word, rest) = split_word(line);
    match word {
        "quit" | "q" => {
            if !sess.dirty {
                return Next::Quit;
            }
            eprintln!("unsaved changes — `write` to save, or `quit!` to discard");
        }
        "quit!" | "q!" => return Next::Quit,
        "help" => print_help(),
        "undo" => {
            if sess.undo() {
                println!("reverted last change");
            } else {
                println!("nothing to undo");
            }
        }
        "write" => {
            let path = if rest.is_empty() { None } else { Some(rest) };
            match sess.save(path) {
                Ok(p) => println!("wrote {} rows to {p}", sess.buf.nrows()),
                Err(e) => eprintln!("{e}"),
            }
        }
        "preview" => match parser::parse_program(rest).and_then(|p| sess.preview(&p)) {
            Ok(out) => println!("{out}"),
            Err(e) => eprintln!("{e}"),
        },
        _ => match parser::parse_program(line).and_then(|p| sess.run(&p)) {
            Ok(out) => {
                for o in out.output {
                    println!("{o}");
                }
                for n in out.notices {
                    eprintln!("{n}");
                }
            }
            Err(e) => eprintln!("{e}"),
        },
    }
    Next::Prompt
}

/// Split a line into its first word and the remainder (trimmed).
fn split_word(line: &str) -> (&str, &str) {
    match line.split_once(char::is_whitespace) {
        Some((w, rest)) => (w, rest.trim()),
        None => (line, ""),
    }
}

fn print_help() {
    println!(
        "xled — sed and awk for tabular data\n\
         \n\
         address command   edit:    [price] s/\\$//g · /active/i [status] = \"done\" · 3 del\n\
         address           inspect: [price] · 2:4 · B2:C3 · /tools/\n\
         \n\
         preview <cmd>      show what a command would do, without committing\n\
         undo               revert the last change\n\
         write [path]       save the buffer (to the source file, or a given path)\n\
         help               this text\n\
         quit / quit!       exit (quit! discards unsaved changes)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    const CSV: &str = "id,name\n1,ann\n2,bob\n";
    const EDITED: &str = "id,name\n1,X\n2,bob\n";
    const EDIT: &str = "B1 s/ann/X/";

    /// A file holding `CSV`, and a session opened on it.
    fn open(name: &str) -> (PathBuf, Session) {
        let path = std::env::temp_dir().join(format!("xled-repl-{name}-{}", std::process::id()));
        std::fs::write(&path, CSV).unwrap();
        let buf = xled::io::read_str(CSV, b',', true).unwrap();
        let sess = Session::new(buf, Some(path.to_str().unwrap().to_string()));
        (path, sess)
    }

    fn contents(sess: &Session) -> String {
        xled::io::serialize(&sess.buf)
    }

    #[test]
    fn quit_leaves_a_clean_session() {
        let (path, mut sess) = open("clean");
        assert_eq!(handle(&mut sess, "quit"), Next::Quit);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn quit_stays_while_changes_are_unsaved() {
        let (path, mut sess) = open("dirty");
        assert_eq!(handle(&mut sess, EDIT), Next::Prompt);
        assert_eq!(handle(&mut sess, "quit"), Next::Prompt);
        assert_eq!(handle(&mut sess, "q"), Next::Prompt);
        assert_eq!(contents(&sess), EDITED);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn quit_with_a_bang_leaves_without_writing() {
        let (path, mut sess) = open("bang");
        handle(&mut sess, EDIT);
        assert_eq!(handle(&mut sess, "quit!"), Next::Quit);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), CSV);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn an_interrupt_leaves_a_clean_session_at_once() {
        let (path, sess) = open("interrupt-clean");
        assert_eq!(interrupt(&sess, &mut false), Next::Quit);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn unsaved_changes_take_two_interrupts_to_discard() {
        let (path, mut sess) = open("interrupt-dirty");
        handle(&mut sess, EDIT);
        let mut warned = false;
        assert_eq!(interrupt(&sess, &mut warned), Next::Prompt);
        assert_eq!(interrupt(&sess, &mut warned), Next::Quit);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn write_saves_to_the_source_and_allows_quit() {
        let (path, mut sess) = open("write");
        handle(&mut sess, EDIT);
        handle(&mut sess, "write");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), EDITED);
        assert_eq!(handle(&mut sess, "quit"), Next::Quit);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn write_to_another_path_leaves_the_source_unsaved() {
        let (path, mut sess) = open("copy");
        let copy = path.with_extension("copy");
        handle(&mut sess, EDIT);
        handle(&mut sess, &format!("write {}", copy.display()));
        assert_eq!(std::fs::read_to_string(&copy).unwrap(), EDITED);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), CSV);
        assert_eq!(handle(&mut sess, "quit"), Next::Prompt);
        std::fs::remove_file(copy).unwrap();
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn preview_changes_nothing_and_undo_reverts_an_edit() {
        let (path, mut sess) = open("undo");
        handle(&mut sess, &format!("preview {EDIT}"));
        assert_eq!(contents(&sess), CSV);
        handle(&mut sess, EDIT);
        assert_eq!(contents(&sess), EDITED);
        handle(&mut sess, "undo");
        assert_eq!(contents(&sess), CSV);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_bad_line_keeps_the_session_open_and_unchanged() {
        let (path, mut sess) = open("bad");
        assert_eq!(handle(&mut sess, "[nope] del"), Next::Prompt);
        assert_eq!(handle(&mut sess, "B1 frobnicate"), Next::Prompt);
        assert_eq!(contents(&sess), CSV);
        assert!(!sess.dirty);
        std::fs::remove_file(path).unwrap();
    }
}
