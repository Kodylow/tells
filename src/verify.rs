//! Did an edit keep the facts? Compares a revision with its original.
use crate::text::{Kind, Token, tokenize};
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ChangeKind {
    /// A number, name, link or code span is gone.
    Missing,
    /// A number, name, link or code span is new.
    Added,
    /// Two facts traded places.
    Swapped,
    /// A sentence gained or lost its negation.
    Negation,
    /// A limit such as "may", "about", "only" or "most" is gone or new.
    Qualifier,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub kind: ChangeKind,
    /// The fact or qualifier, as written.
    pub what: String,
    /// Byte offset: in the revision for `Added`, otherwise in the original.
    pub at: usize,
}

const NUMBERS: [&str; 11] = ["two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
const NEGATION: &str = " no not never none nor neither nobody nothing nowhere non cannot without isn't aren't wasn't weren't don't doesn't didn't can't won't couldn't wouldn't shouldn't hasn't haven't hadn't isnt wasnt dont doesnt didnt cant wont unable fails failed ";
/// Words in a row mean the same thing here, so trading one for another is not a change.
const QUALIFIERS: &[&str] = &[
    " may might could possibly perhaps maybe potentially ",
    " probably likely presumably ",
    " approximately roughly nearly almost estimated around about circa ",
    " only solely exclusively just ",
    " unless except excluding ",
    " some several certain ",
    " most mostly mainly majority largely ",
    " all every each always entirely ",
    " often usually typically generally sometimes frequently commonly ",
    " must required requires mandatory ",
    " least minimum ",
    " alleged allegedly reportedly claimed claims ",
];

struct Fact {
    id: String,
    tok: usize,
    number: bool,
}

struct Doc<'a> {
    src: &'a str,
    /// All of the text, quotes and code included, in lowercase without accents.
    all: String,
    toks: Vec<Token>,
    words: Vec<String>,
    facts: Vec<Fact>,
    sentences: Vec<Sentence>,
}

#[derive(Default)]
struct Sentence {
    at: usize,
    stems: HashSet<String>,
    negated: bool,
    qualifiers: BTreeMap<usize, (String, usize)>,
}

fn stem(w: &str) -> String {
    w.chars().take(5).collect()
}

/// A number without commas or closing zeros: "1,000" is "1000" and "2.50" is "2.5".
fn plain_number(w: &str) -> String {
    let w = w.replace(',', "");
    let digits = w.find(char::is_alphabetic).unwrap_or(w.len());
    let (n, unit) = w.split_at(digits);
    let n = if n.contains('.') { n.trim_end_matches('0').trim_end_matches('.') } else { n };
    format!("{n}{unit}")
}

/// Lowercase, without the common accents.
fn plain_letters(s: &str) -> String {
    let plain = |c| match c {
        'à'..='å' => 'a',
        'è'..='ë' => 'e',
        'ì'..='ï' => 'i',
        'ò'..='ö' => 'o',
        'ù'..='ü' => 'u',
        'ç' => 'c',
        'ñ' => 'n',
        '’' => '\'',
        c => c,
    };
    s.to_lowercase().chars().map(plain).collect()
}

/// Function words carry no topic, so they do not help to pair sentences up.
fn is_content(w: &str) -> bool {
    w.len() > 3 && !crate::text::FUNCTION.split(' ').any(|f| f == w)
}

impl<'a> Doc<'a> {
    fn new(src: &'a str) -> Self {
        let toks = tokenize(src);
        let words: Vec<String> = toks.iter().map(|t| t.text(src).replace('’', "'").to_lowercase()).collect();
        let mut d = Doc { src, all: plain_letters(src), toks, words, facts: vec![], sentences: vec![] };
        for i in 0..d.toks.len() {
            d.fact(i);
        }
        d.split();
        d
    }

    fn fact(&mut self, i: usize) {
        let t = self.toks[i];
        let raw = t.text(self.src);
        let (id, number) = match t.kind {
            Kind::Number => (plain_number(&self.words[i]), true),
            Kind::Word => match NUMBERS.iter().position(|n| *n == self.words[i]) {
                Some(n) => ((n + 2).to_string(), true),
                None => {
                    // A capital at a sentence start says nothing, unless the word has another one inside.
                    let caps = raw.chars().filter(|c| c.is_uppercase()).count();
                    let opens = i == 0 || matches!(self.toks[i - 1].kind, Kind::Start | Kind::Quote | Kind::Mark(b':'));
                    let named = raw.starts_with(char::is_uppercase) && !opens || caps > 1 && raw.chars().any(char::is_lowercase);
                    if !named || self.words[i] == "i" || self.words[i].starts_with("i'") {
                        return;
                    }
                    (self.words[i].trim_end_matches("'s").to_owned(), false)
                }
            },
            Kind::Code | Kind::Url => (raw.to_owned(), false),
            _ => return,
        };
        self.facts.push(Fact { id, tok: i, number });
    }

    fn split(&mut self) {
        let mut cur = Sentence::default();
        for (i, t) in self.toks.iter().enumerate() {
            let w = self.words[i].as_str();
            match t.kind {
                Kind::Start => {
                    if !cur.stems.is_empty() {
                        self.sentences.push(std::mem::take(&mut cur));
                    }
                    let Some(first) = self.toks.get(i + 1) else { break };
                    cur = Sentence { at: first.start as usize, ..Sentence::default() };
                }
                Kind::Word => {
                    let padded = format!(" {w} ");
                    if is_content(w) {
                        cur.stems.insert(stem(w));
                    }
                    cur.negated ^= NEGATION.contains(&padded);
                    // "about 40" limits a number; "about cats" does not.
                    let limits = !matches!(w, "about" | "around") || self.toks.get(i + 1).is_some_and(|n| n.kind == Kind::Number);
                    if let Some(q) = QUALIFIERS.iter().position(|q| q.contains(&padded)).filter(|_| limits) {
                        cur.qualifiers.entry(q).or_insert((w.to_owned(), t.start as usize));
                    }
                }
                Kind::Number | Kind::Url | Kind::Code => {
                    cur.stems.insert(w.to_owned());
                }
                _ => {}
            }
        }
    }

    /// Whether a fact is anywhere in this document, however it is written.
    fn has(&self, f: &Fact) -> bool {
        if f.number {
            // "40 ms" and "40ms" are the same, but "40ms" and "40s" are not.
            let bare = |id: &str| id.trim_end_matches(char::is_alphabetic).to_owned();
            if self.facts.iter().any(|g| g.number && (g.id == f.id || g.id == bare(&f.id) || f.id == bare(&g.id))) {
                return true;
            }
        }
        let id = plain_letters(f.id.trim_matches('`'));
        let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
        // "Harper" counts inside "HarperCollins", but "Ana" does not inside "analysis".
        let long = !f.number && id.len() >= 5;
        let whole = |(i, _): (usize, &str)| {
            let (before, after) = (edge(self.all[..i].chars().next_back()), edge(self.all[i + id.len()..].chars().next()));
            before && after || long && (before || after)
        };
        if id.is_empty() || self.all.match_indices(&id).any(whole) {
            return true;
        }
        // "HarperCollins" counts as "Harper Collins". It is long enough not to turn up by chance.
        let joined = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        !f.number && joined(&id).len() >= 8 && joined(&self.all).contains(&joined(&id))
    }

    fn shown(&self, f: &Fact) -> String {
        self.toks[f.tok].text(self.src).to_owned()
    }

    /// The words around a fact: neighbors on each side count double, the rest of the clause once.
    fn context(&self, f: &Fact) -> (String, String, HashSet<String>) {
        let near = |i: Option<usize>| i.and_then(|i| self.words.get(i)).cloned().unwrap_or_default();
        let lo = (0..f.tok).rev().take(8).take_while(|&i| self.toks[i].kind != Kind::Start);
        let hi = (f.tok + 1..self.toks.len()).take(8).take_while(|&i| self.toks[i].kind != Kind::Start);
        let around = lo.chain(hi).filter(|&i| self.toks[i].kind == Kind::Word && is_content(&self.words[i])).map(|i| stem(&self.words[i])).collect();
        (near(f.tok.checked_sub(1)), near(Some(f.tok + 1)), around)
    }
}

type Context = (String, String, HashSet<String>);

fn alike(a: &Context, b: &Context) -> i32 {
    let side = |x: &str, y: &str| if !x.is_empty() && x == y { 2 } else { 0 };
    side(&a.0, &b.0) + side(&a.1, &b.1) + a.2.intersection(&b.2).count() as i32
}

/// List what a revision changed besides the wording.
///
/// ```
/// use tells::{verify, ChangeKind};
/// let c = verify("Latency fell from 18 ms to 2 ms.", "Latency fell from 2 ms to 18 ms.");
/// assert_eq!(c[0].kind, ChangeKind::Swapped);
/// assert!(verify("It costs $5, and it works.", "It works, and it costs $5.").is_empty());
/// ```
pub fn verify(old: &str, new: &str) -> Vec<Change> {
    let (a, b) = (Doc::new(old), Doc::new(new));
    let mut out = Vec::new();
    for (from, to, kind) in [(&a, &b, ChangeKind::Missing), (&b, &a, ChangeKind::Added)] {
        let mut seen = HashSet::new();
        for f in &from.facts {
            if seen.insert(&f.id) && !to.has(f) {
                out.push(Change { kind, what: from.shown(f), at: from.toks[f.tok].start as usize });
            }
        }
    }
    swaps(&a, &b, &mut out);
    sentences(&a, &b, &mut out);
    out
}

/// Facts that occur once in both versions, where each now sits where the other was.
fn swaps(a: &Doc, b: &Doc, out: &mut Vec<Change>) {
    let once = |d: &Doc| {
        let mut n: BTreeMap<String, (usize, usize)> = BTreeMap::new();
        for (i, f) in d.facts.iter().enumerate() {
            n.entry(f.id.clone()).or_insert((i, 0)).1 += 1;
        }
        n.retain(|_, v| v.1 == 1);
        n
    };
    let (na, nb) = (once(a), once(b));
    let both: Vec<(&Fact, Context, Context)> =
        na.iter().filter_map(|(id, (i, _))| nb.get(id).map(|(j, _)| (&a.facts[*i], a.context(&a.facts[*i]), b.context(&b.facts[*j])))).collect();
    for (i, x) in both.iter().enumerate() {
        for y in &both[i + 1..] {
            if x.0.number != y.0.number {
                continue;
            }
            let stayed = alike(&x.1, &x.2) + alike(&y.1, &y.2);
            let traded = (alike(&x.1, &y.2), alike(&y.1, &x.2));
            if traded.0 >= 2 && traded.1 >= 2 && traded.0 + traded.1 - stayed >= 3 {
                out.push(Change { kind: ChangeKind::Swapped, what: format!("{} / {}", a.shown(x.0), a.shown(y.0)), at: a.toks[x.0.tok].start as usize });
            }
        }
    }
}

fn sentences(a: &Doc, b: &Doc, out: &mut Vec<Change>) {
    for (i, s) in a.sentences.iter().enumerate() {
        if s.stems.len() < 2 {
            continue;
        }
        // On equal topic matches, prefer the sentence closest to the original position.
        let score = |(j, t): (usize, &Sentence)| {
            let shared = s.stems.intersection(&t.stems).count();
            let percent = shared * 100 / t.stems.len().max(s.stems.len());
            (percent, shared, std::cmp::Reverse(i.abs_diff(j)), j)
        };
        let Some((percent, _, _, j)) = b.sentences.iter().enumerate().map(score).max() else { return };
        if percent < 60 {
            continue;
        }
        let best = &b.sentences[j];
        if s.negated != best.negated {
            out.push(Change { kind: ChangeKind::Negation, what: a.src[s.at..].lines().next().unwrap_or("").chars().take(60).collect(), at: s.at });
        }
        // An edit may move a qualifier to the sentence next door.
        let near = &b.sentences[j.saturating_sub(1)..(j + 2).min(b.sentences.len())];
        for (q, (w, at)) in &s.qualifiers {
            if !near.iter().any(|t| t.qualifiers.contains_key(q)) {
                out.push(Change { kind: ChangeKind::Qualifier, what: format!("\"{w}\" is gone"), at: *at });
            }
        }
        for (q, (w, _)) in &best.qualifiers {
            if !s.qualifiers.contains_key(q) && !a.sentences.iter().any(|t| t.qualifiers.contains_key(q)) {
                out.push(Change { kind: ChangeKind::Qualifier, what: format!("\"{w}\" is new"), at: s.at });
            }
        }
    }
}
