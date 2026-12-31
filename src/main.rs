use std::{
    fmt::Write as _,
    fs,
    io::{self, Read, Write as _},
    path::{Path, PathBuf},
    process::ExitCode,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};
use tells::{ChangeKind, check, verify};

const HELP: &str = "\
tells: a second look at AI drafts

  tells check [FILE | DIR | -]...
      List the phrases professional editors change most often in AI drafts, with
      a fix. These are suggestions. Only chatbot leftovers, such as \"As an AI
      language model\", exit with 1.
  tells verify OLD NEW
      List facts an edit dropped, added, swapped or negated. Exits with 1 if any.
Exit code 2 is an error.
";

/// Line and column of a byte, from 1.
fn place(src: &str, byte: usize) -> (usize, usize) {
    let line = src[..byte].rfind('\n').map_or(0, |i| i + 1);
    (src[..byte].matches('\n').count() + 1, src[line..byte].chars().count() + 1)
}

/// Adds a file, or every prose file under a directory.
fn collect(path: &Path, named: bool, out: &mut Vec<PathBuf>) -> Result<(), String> {
    if path.is_dir() {
        let mut entries: Vec<_> = fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?.filter_map(|e| Some(e.ok()?.path())).collect();
        entries.sort();
        for e in entries {
            let name = e.file_name().and_then(|n| n.to_str()).unwrap_or(".");
            if !name.starts_with('.') && !matches!(name, "node_modules" | "target" | "vendor") && !e.is_symlink() {
                collect(&e, false, out)?;
            }
        }
    } else if named || path.extension().is_some_and(|e| ["md", "mdx", "markdown", "txt", "rst"].iter().any(|x| e == *x)) {
        out.push(path.into());
    }
    Ok(())
}

fn read(path: &Path) -> Result<String, String> {
    let text = if path == Path::new("-") {
        let mut s = String::new();
        io::stdin().read_to_string(&mut s).map(|_| s)
    } else {
        fs::read_to_string(path)
    };
    text.map_err(|e| format!("{}: {e}", path.display()))
}

/// Runs `f` on every item, in parallel when there are enough to pay for the threads. Keeps their order.
fn each<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = if items.len() < 16 { 1 } else { thread::available_parallelism().map_or(1, usize::from) };
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = vec![];
        while let i = next.fetch_add(1, Ordering::Relaxed)
            && let Some(x) = items.get(i)
        {
            done.push((i, f(x)));
        }
        done
    };
    let mut done = thread::scope(|s| {
        let jobs: Vec<_> = (1..threads).map(|_| s.spawn(work)).collect();
        let mut done = work();
        done.extend(jobs.into_iter().flat_map(|j| j.join().unwrap()));
        done
    });
    done.sort_unstable_by_key(|d| d.0);
    done.into_iter().map(|d| d.1).collect()
}

/// The files that the arguments name, or stdin.
fn files(args: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut out = vec![];
    for a in args {
        if a.starts_with("--") {
            return Err(format!("unknown option {a}"));
        }
        collect(Path::new(a), true, &mut out)?;
    }
    if args.is_empty() {
        out.push("-".into());
    }
    Ok(out)
}

fn cmd_check(args: &[String]) -> Result<bool, String> {
    let one = |path: &PathBuf| {
        let (src, mut out, mut passed) = (read(path)?, String::new(), true);
        // Findings arrive in source order. Count each character only once.
        let (mut previous, mut line, mut col) = (0, 1usize, 1usize);
        for f in check(&src) {
            for c in src[previous..f.range.start].chars() {
                if c == '\n' {
                    line += 1;
                    col = 1;
                } else {
                    col += 1;
                }
            }
            previous = f.range.start;
            let phrase = src[f.range].split_whitespace().collect::<Vec<_>>().join(" ");
            let changed = f.changed.map_or(String::new(), |(n, of)| format!(" (editors changed {n} of {of})"));
            let _ = writeln!(out, "{}:{line}:{col}: \"{phrase}\"{changed} {}", path.display(), f.fix);
            passed &= f.changed.is_some();
        }
        Ok((out, passed))
    };
    let done = each(&files(args)?, one).into_iter().collect::<Result<Vec<_>, String>>()?;
    print(&done.iter().map(|d| d.0.as_str()).collect::<String>())?;
    Ok(done.iter().all(|d| d.1))
}

fn cmd_verify(args: &[String]) -> Result<bool, String> {
    let [old, new] = args else { return Err("verify needs OLD and NEW".into()) };
    let (old, new) = (read(Path::new(old))?, read(Path::new(new))?);
    let changes = verify(&old, &new);
    let mut out = String::new();
    for c in &changes {
        let (file, src) = if c.kind == ChangeKind::Added { ("new", &new) } else { ("old", &old) };
        let name = match c.kind {
            ChangeKind::Missing => "missing",
            ChangeKind::Added => "added",
            ChangeKind::Swapped => "swapped",
            ChangeKind::Negation => "negation changed",
            ChangeKind::Qualifier => "qualifier",
        };
        let _ = writeln!(out, "  {file}:{}  {name}: {}", place(src, c.at).0, c.what);
    }
    print(if changes.is_empty() { "facts kept\n" } else { &out })?;
    Ok(changes.is_empty())
}

/// A closed pipe is the reader's choice, not an error.
fn print(s: &str) -> Result<(), String> {
    match io::stdout().lock().write_all(s.as_bytes()) {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(e.to_string()),
        _ => Ok(()),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("check") => cmd_check(&args[1..]),
        Some("verify") => cmd_verify(&args[1..]),
        Some("--version" | "-V") => print(concat!("tells ", env!("CARGO_PKG_VERSION"), "\n")).map(|()| true),
        Some("--help" | "-h" | "help") => print(HELP).map(|()| true),
        Some(c) => Err(format!("unknown command {c}\n\n{HELP}")),
        None => Err(HELP.into()),
    };
    match result {
        Ok(passed) => ExitCode::from(u8::from(!passed)),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
