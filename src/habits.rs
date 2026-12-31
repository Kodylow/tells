//! Finds the phrases professional editors change most often in AI drafts, and the ones only chatbots use.
use crate::text::{Kind, Token, tokenize};
use std::{borrow::Cow, ops::Range, sync::LazyLock};

/// Each is at least 100 times more common in chatbot replies than in human text from before ChatGPT.
/// `^` starts a sentence.
const CHATBOT: [&str; 12] = [
    "as an ai language model",
    "as an ai assistant",
    "as an ai model",
    "as a large language model",
    "^ certainly !",
    "^ sure ! ^ here",
    "^ sure ! here",
    "^ here's a comprehensive",
    "i hope this email finds you",
    "i hope this message finds you",
    "as of my last update",
    "my knowledge cutoff",
];

/// A phrase worth a second look.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Bytes of the source.
    pub range: Range<usize>,
    /// How many times professional editors changed the phrase, and how many times they met it.
    /// `None` for a phrase only chatbots use.
    pub changed: Option<(u32, u32)>,
    pub fix: &'static str,
}

struct Rule {
    words: Vec<&'static str>,
    changed: Option<(u32, u32)>,
    fix: &'static str,
}

/// Each line of the file holds a phrase, how often editors changed it, how often they met it, and a fix.
static RULES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    let chatbot = CHATBOT.iter().map(|p| Rule { words: p.split(' ').collect(), changed: None, fix: "Delete it. Only chatbots say this." });
    let edited = include_str!("../rules.tsv").lines().map(|line| {
        let [words, changed, met, fix] = line.split('\t').collect::<Vec<_>>()[..] else { panic!("bad rule: {line}") };
        Rule { words: words.split(' ').collect(), changed: Some((changed.parse().unwrap(), met.parse().unwrap())), fix }
    });
    chatbot.chain(edited).collect()
});

/// A token as the rules spell it. Empty when no rule can hold it.
fn name<'a>(src: &'a str, t: &Token) -> Cow<'a, str> {
    match t.kind {
        Kind::Word => t.text(src).replace('’', "'").to_lowercase().into(),
        Kind::Mark(_) => t.text(src).into(),
        Kind::Start => "^".into(),
        _ => "".into(),
    }
}

/// Phrases worth a second look, in order, from Markdown or plain text.
///
/// ```
/// let found = tells::check("The market is a complex landscape.");
/// assert_eq!(found[0].range, 24..33);
/// assert_eq!(found[0].fix, "Name the market, field or place.");
/// ```
pub fn check(src: &str) -> Vec<Finding> {
    let toks = tokenize(src);
    let names: Vec<_> = toks.iter().map(|t| name(src, t)).collect();
    let mut out: Vec<Finding> = vec![];
    for i in 0..toks.len() {
        let Some(r) = RULES.iter().find(|r| names[i..].len() >= r.words.len() && names[i..].iter().zip(&r.words).all(|(a, b)| a == b)) else { continue };
        // A sentence start is an empty token, and may lie before the space.
        let first = i + usize::from(r.words[0] == "^");
        out.push(Finding { range: toks[first].start as usize..toks[i + r.words.len() - 1].end as usize, changed: r.changed, fix: r.fix });
    }
    out
}
