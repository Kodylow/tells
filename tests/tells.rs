use std::{
    io::Write,
    path::PathBuf,
    process::{Command, Output, Stdio},
};
use tells::{ChangeKind, check, verify};

const CLEAN: &str = "We moved the reminder to 6 p.m. in April. Twelve people missed their visit that month, down from 31. \
    I called nine of them and most said they'd just forgot, so I'm not sure the time of day did it. Ana thinks it's the parking.";
const CHATBOT: &str = "As an AI language model, I can't open the file.";

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn run(cwd: &PathBuf, args: &[&str], stdin: &str) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_tells"))
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A run that stops at a bad option never reads its input, so this write may fail.
    let _ = c.stdin.take().unwrap().write_all(stdin.as_bytes());
    c.wait_with_output().unwrap()
}

fn kinds(old: &str, new: &str) -> Vec<ChangeKind> {
    verify(old, new).into_iter().map(|c| c.kind).collect()
}

#[test]
fn only_a_chatbot_leftover_is_certain() {
    assert!(check(CLEAN).is_empty() && check("").is_empty());
    let found = check(CHATBOT);
    assert_eq!((found.len(), found[0].range.clone(), found[0].changed), (1, 0..23, None));
    let found = check("A comprehensive plan navigated the landscape.");
    assert!(found.len() == 3 && found.iter().all(|f| f.changed.is_some()), "{found:?}");
}

#[test]
fn a_phrase_matches_whole_words_in_any_case_and_only_in_prose() {
    assert_eq!(check("PALPABLE").len(), 1);
    assert_eq!(check("Here’s a comprehensive guide.")[0].range, 0..24);
    for clean in ["impalpable", "`palpable`", "```\npalpable\n```", "> palpable", "---\npalpable\n---\n", "https://example.com/palpable"] {
        assert!(check(clean).is_empty(), "{clean}");
    }
}

#[test]
fn a_phrase_after_a_blank_starts_at_its_first_letter() {
    assert_eq!(check("Yes.  Certainly! Go on.")[0].range, 6..16);
}

#[test]
fn any_text_is_safe_to_check() {
    let parts = [
        ", suggesting",
        "—",
        " - ",
        "’",
        "'",
        "é",
        "日本語",
        "🎉",
        "\n\n",
        "```",
        "`",
        "[a](",
        ")",
        "https://",
        "#",
        "- ",
        "1,000.5",
        "\"",
        "“",
        ";",
        ".",
        " ",
        "\r\n",
        "\0",
        "|",
        "<b>",
        "---\n",
        "palpable",
        "certainly!",
    ];
    let mut x = 7u64;
    for _ in 0..20_000 {
        let mut s = String::new();
        for _ in 0..x % 14 {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            s.push_str(parts[(x >> 33) as usize % parts.len()]);
        }
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        for f in check(&s) {
            assert!(s.get(f.range).is_some_and(|t| !t.is_empty()), "{s:?}");
        }
        assert!(verify(&s, &s).is_empty(), "{s:?}");
    }
}

#[test]
fn verify_sees_each_kind_of_change() {
    let old = "Ana said the cache may drop about 40 keys. Latency fell from 18 ms to 2 ms.";
    assert_eq!(kinds(old, old), []);
    assert!(kinds(old, &old.replace("40", "45")).contains(&ChangeKind::Missing));
    assert!(kinds(old, &old.replace("40", "45")).contains(&ChangeKind::Added));
    assert!(kinds(old, "Ana said the cache may drop about 40 keys. Latency fell from 2 ms to 18 ms.").contains(&ChangeKind::Swapped));
    assert!(kinds(old, &old.replace("may drop", "will drop")).contains(&ChangeKind::Qualifier));
    assert!(kinds(old, &old.replace("may drop", "may not drop")).contains(&ChangeKind::Negation));
}

#[test]
fn verify_ignores_how_a_number_is_written() {
    for (old, new) in [
        ("It took 40 ms.", "It took 40ms."),
        ("It costs $5 million.", "It costs $5M."),
        ("It costs 2.50 a seat.", "It costs 2.5 a seat."),
        ("We sold 1,000.", "We sold 1000."),
    ] {
        assert_eq!(kinds(old, new), [], "{old}");
    }
    assert_eq!(kinds("It took 40ms.", "It took 40s."), [ChangeKind::Missing, ChangeKind::Added]);
    assert_eq!(kinds("It costs 100.", "It costs 10."), [ChangeKind::Missing, ChangeKind::Added]);
}

#[test]
fn verify_ignores_how_a_name_is_written() {
    for (old, new) in [
        ("Press C-n to go on.", "Press `C-n` to go on."),
        ("We saw Moliere there.", "We saw Molière there."),
        ("We called Harper Collins.", "We called HarperCollins."),
        ("She told Ana to stay.", "She said:\n\n> Ana, stay."),
    ] {
        assert_eq!(kinds(old, new), [], "{old}");
    }
    assert_eq!(kinds("We asked Ana for it.", "We asked for analysis."), [ChangeKind::Missing]);
}

#[test]
fn suggestions_pass_and_leftovers_fail() {
    let d = dir("exit");
    let out = run(&d, &["check"], "First.\n\nThe tension was palpable.");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8(out.stdout).unwrap(), "-:3:17: \"palpable\" (editors changed 37 of 73) Cut it, or show the sign of it.\n");
    assert_eq!(run(&d, &["check", "-"], CHATBOT).status.code(), Some(1));
    assert_eq!(run(&d, &["check", "-"], CLEAN).stdout, b"");
    assert_eq!(run(&d, &["check", "nope.md"], "").status.code(), Some(2));
    assert_eq!(run(&d, &["check", "--nope"], "").status.code(), Some(2));
}

#[test]
fn a_directory_reports_its_prose_files_in_order() {
    let d = dir("tree");
    for i in 10..60 {
        std::fs::write(d.join(format!("{i}.md")), if i % 2 == 0 { "It was palpable." } else { CLEAN }).unwrap();
    }
    std::fs::write(d.join("skip.rs"), "palpable").unwrap();
    let out = String::from_utf8(run(&d, &["check", "."], "").stdout).unwrap();
    let files: Vec<&str> = out.lines().map(|l| &l[..7]).collect();
    assert_eq!(files, (10..60).step_by(2).map(|i| format!("./{i}.md")).collect::<Vec<_>>());
}

#[test]
fn check_tracks_unicode_columns_across_findings_and_blank_lines() {
    let out = run(&dir("columns"), &["check"], "Été palpable. 🌧 palpable.\r\n\r\n雪 palpable.");
    let stdout = String::from_utf8(out.stdout).unwrap();
    let positions: Vec<_> = stdout.lines().map(|line| line.split_once(": ").unwrap().0).collect();
    assert_eq!(positions, ["-:1:5", "-:1:17", "-:3:3"]);
}

#[test]
fn repeated_topics_keep_their_own_negation() {
    let old = "The cache may fail. The cache will not fail.";
    assert!(verify(old, old).is_empty());
    assert!(verify(old, "The cache might fail. The cache will not fail.").is_empty());
    let changes = verify(old, "The cache may not fail. The cache will not fail.");
    assert_eq!(changes.len(), 1);
    assert_eq!((changes[0].kind, changes[0].at), (ChangeKind::Negation, 0));
}

#[test]
fn sure_here_matches_across_the_sentence_boundary() {
    for phrase in ["Sure! Here", "Sure!Here", "Sure!\nHere"] {
        let src = format!("{phrase} is the answer.");
        let found = check(&src);
        assert_eq!(found.len(), 1, "{src}");
        assert_eq!((&src[found[0].range.clone()], found[0].changed), (phrase, None));
    }
    assert!(check("I'm sure! Here we go.").is_empty());
}

#[test]
fn negation_points_to_the_changed_line() {
    let d = dir("negation");
    std::fs::write(d.join("old"), "First sentence.\nThe cache will fail.").unwrap();
    std::fs::write(d.join("new"), "First sentence.\nThe cache will not fail.").unwrap();
    let out = run(&d, &["verify", "old", "new"], "");
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stdout, b"  old:2  negation changed: The cache will fail.\n");
}
