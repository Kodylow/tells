//! Markdown to tokens, in one pass over the bytes.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Word,
    Number,
    /// Sentence start. Paragraphs, list items and `.!?` all produce one.
    Start,
    Code,
    Url,
    Quote,
    /// A dash, hyphen or ellipsis.
    Other,
    /// One of `, ; : ( ) . ! ?`
    Mark(u8),
}

#[derive(Clone, Copy, Debug)]
pub struct Token {
    pub start: u32,
    pub end: u32,
    pub kind: Kind,
}

impl Token {
    pub fn text<'a>(&self, src: &'a str) -> &'a str {
        &src[self.start as usize..self.end as usize]
    }
}

const SPACE: u8 = 0;
const WORD: u8 = 1;
const DIGIT: u8 = 2;
const NEWLINE: u8 = 3;
const HIGH: u8 = 4;
const MARK: u8 = 5;
const STOP: u8 = 6;
const OTHER: u8 = 7;

static CLASS: [u8; 256] = {
    let mut t = [SPACE; 256];
    let mut i = 0;
    while i < 256 {
        let b = i as u8;
        t[i] = match b {
            b'a'..=b'z' | b'A'..=b'Z' => WORD,
            b'0'..=b'9' => DIGIT,
            b'\n' => NEWLINE,
            0x80.. => HIGH,
            b',' | b';' | b':' | b'(' | b')' => MARK,
            b'.' | b'!' | b'?' => STOP,
            b'`' | b'-' | b'"' | b'<' => OTHER,
            _ => SPACE,
        };
        i += 1;
    }
    t
};

const CURLY: &[u8] = "’".as_bytes();

/// Characters that show nothing, so they can split a word without a reader noticing.
fn invisible(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}')
}

fn char_at(b: &[u8], i: usize) -> Option<char> {
    let end = (i + 4).min(b.len());
    match std::str::from_utf8(&b[i..end]) {
        Ok(s) => s.chars().next(),
        Err(e) if e.valid_up_to() > 0 => std::str::from_utf8(&b[i..i + e.valid_up_to()]).ok()?.chars().next(),
        Err(_) => None,
    }
}

fn find(b: &[u8], needle: &[u8]) -> Option<usize> {
    b.windows(needle.len()).position(|w| w == needle)
}

struct Lexer<'a> {
    b: &'a [u8],
    out: Vec<Token>,
    fence: Option<u8>,
    blank: bool,
    /// The last token was a sentence start.
    fresh: bool,
}

pub fn tokenize(src: &str) -> Vec<Token> {
    assert!(u32::try_from(src.len()).is_ok(), "documents are limited to 4 GiB");
    let mut l = Lexer { b: src.as_bytes(), out: Vec::with_capacity(src.len() / 4 + 8), fence: None, blank: true, fresh: false };
    l.run();
    l.out
}

impl Lexer<'_> {
    fn push(&mut self, start: usize, end: usize, kind: Kind) {
        self.fresh = false;
        self.out.push(Token { start: start as u32, end: end as u32, kind });
    }

    fn sentence(&mut self, at: usize) {
        if !self.fresh {
            self.push(at, at, Kind::Start);
            self.fresh = true;
        }
    }

    fn line_end(&self, i: usize) -> usize {
        self.b[i..].iter().position(|&c| c == b'\n').map_or(self.b.len(), |j| i + j + 1)
    }

    fn run(&mut self) {
        let mut i = 0;
        // YAML front matter.
        if self.b.starts_with(b"---\n")
            && let Some(j) = find(&self.b[3..], b"\n---")
        {
            i = self.line_end(3 + j + 1);
        }
        while i < self.b.len() {
            i = self.line(i);
        }
        self.sentence(self.b.len());
    }

    /// Decide what kind of block a line belongs to, then lex it. Returns the start of the next line.
    fn line(&mut self, at: usize) -> usize {
        let b = self.b;
        let mut i = at;
        while i < b.len() && matches!(b[i], b' ' | b'\t' | b'\r') {
            i += 1;
        }
        let c = b.get(i).copied().unwrap_or(b'\n');
        let run = |c: u8| b[i..].iter().take_while(|&&x| x == c).count();
        if let Some(f) = self.fence {
            if c == f && run(f) >= 3 {
                self.fence = None;
            }
            return self.line_end(i);
        }
        if c == b'\n' {
            self.blank = true;
            return i + 1;
        }
        if (c == b'`' || c == b'~') && run(c) >= 3 {
            self.fence = Some(c);
            self.sentence(at);
            return self.line_end(i);
        }
        // Quotations, tables and indented code are not the author's prose.
        if c == b'>' || c == b'|' || self.blank && i - at >= 4 {
            return self.line_end(i);
        }
        let bullet = match c {
            b'#' => run(b'#'),
            b'-' | b'*' | b'+' if b.get(i + 1) == Some(&b' ') => 1,
            b'0'..=b'9' => {
                let n = b[i..].iter().take_while(|x| x.is_ascii_digit()).count();
                if n < 3 && matches!(b.get(i + n), Some(b'.' | b')')) && b.get(i + n + 1) == Some(&b' ') { n + 1 } else { 0 }
            }
            _ => 0,
        };
        if self.blank || bullet > 0 {
            self.sentence(at);
        }
        self.blank = false;
        self.inline(i + bullet)
    }

    fn inline(&mut self, mut i: usize) -> usize {
        let b = self.b;
        while i < b.len() {
            let c = b[i];
            match CLASS[c as usize] {
                SPACE => i += 1,
                WORD => i = self.word(i, i + 1),
                DIGIT => i = self.number(i),
                NEWLINE => return i + 1,
                MARK => {
                    self.push(i, i + 1, Kind::Mark(c));
                    i += 1;
                }
                STOP => i = self.stop(i),
                HIGH => i = self.high(i),
                _ => i = self.other(i),
            }
        }
        i
    }

    /// Letters, plus apostrophes and digits between them. The caller has read up to `i`.
    fn word(&mut self, start: usize, mut i: usize) -> usize {
        let b = self.b;
        loop {
            i += b[i..].iter().take_while(|c| c.is_ascii_alphabetic()).count();
            let Some(&c) = b.get(i) else { break };
            match c {
                b'\'' if b.get(i + 1).is_some_and(u8::is_ascii_alphabetic) => i += 2,
                b'0'..=b'9' => i += 1,
                b':' if b[i..].starts_with(b"://") && matches!(&b[start..i], b"http" | b"https") => {
                    let mut e = i;
                    while e < b.len() && !b[e].is_ascii_whitespace() && b[e] != b')' && b[e] != b'>' {
                        e += 1;
                    }
                    while matches!(b[e - 1], b'.' | b',' | b';' | b':' | b'!' | b'?') {
                        e -= 1;
                    }
                    self.push(start, e, Kind::Url);
                    return e;
                }
                0x80.. => {
                    if b[i..].starts_with(CURLY) {
                        match char_at(b, i + 3) {
                            Some(n) if n.is_alphanumeric() => i += 3 + n.len_utf8(),
                            _ => break,
                        }
                    } else {
                        match char_at(b, i) {
                            Some(n) if n.is_alphanumeric() => i += n.len_utf8(),
                            Some(n) if invisible(n) && char_at(b, i + n.len_utf8()).is_some_and(char::is_alphanumeric) => i += n.len_utf8(),
                            _ => break,
                        }
                    }
                }
                _ => break,
            }
        }
        self.push(start, i, Kind::Word);
        i
    }

    /// `1,000`, `3.5`, `10x`, `2nd`
    fn number(&mut self, start: usize) -> usize {
        let b = self.b;
        let mut i = start + 1;
        while i < b.len()
            && (b[i].is_ascii_alphanumeric() || matches!(b[i], b'.' | b',') && b[i - 1].is_ascii_digit() && b.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            i += 1;
        }
        self.push(start, i, Kind::Number);
        i
    }

    fn stop(&mut self, i: usize) -> usize {
        let b = self.b;
        let e = i + b[i..].iter().take_while(|&&c| CLASS[c as usize] == STOP).count();
        if b[i] == b'.' && e - i > 2 {
            self.push(i, e, Kind::Other);
            return e;
        }
        self.push(i, i + 1, Kind::Mark(b[i]));
        // A closing quote or bracket belongs to the sentence that just ended.
        if b.get(e).is_none_or(|c| c.is_ascii_whitespace() || matches!(c, b'"' | b')' | b'*' | b'_')) || b[e..].starts_with("”".as_bytes()) {
            self.sentence(e);
        }
        e
    }

    fn high(&mut self, i: usize) -> usize {
        let Some(c) = char_at(self.b, i) else { return i + 1 };
        let e = i + c.len_utf8();
        match c {
            '—' | '‑' | '…' => self.push(i, e, Kind::Other),
            '–' if self.b[..i].ends_with(b" ") && self.b[e..].starts_with(b" ") => self.push(i, e, Kind::Other),
            '“' | '”' => self.push(i, e, Kind::Quote),
            c if c.is_alphanumeric() => return self.word(i, e),
            _ => {}
        }
        e
    }

    fn other(&mut self, i: usize) -> usize {
        let b = self.b;
        match b[i] {
            b'`' => {
                let e = b[i + 1..].iter().position(|&c| c == b'`').map_or(i + 1, |j| i + j + 2);
                self.push(i, e, Kind::Code);
                e
            }
            b'-' => {
                let e = i + b[i..].iter().take_while(|&&c| c == b'-').count();
                self.push(i, e, Kind::Other);
                e
            }
            b'"' => {
                self.push(i, i + 1, Kind::Quote);
                i + 1
            }
            _ if b[i..].starts_with(b"<!--") => find(&b[i..], b"-->").map_or(b.len(), |j| i + j + 3),
            _ => i + 1,
        }
    }
}

/// Words that carry no topic.
pub const FUNCTION: &str = "a an the this that these those it its it's that's there here i you he she we they me him her us them my your his our their \
who what which when where why how if whether because so than then as and or but nor yet not no never without with within of in on at by for from to into onto over under about \
between through during before after while until since is are was were be been being am isn't aren't wasn't weren't don't doesn't didn't can't won't couldn't wouldn't shouldn't \
do does did has have had can could will would should may might must just only even still also too very more most less least much many some any all each every both either neither \
one two three first second other another such same like rather instead i'm you're we're they're he's she's what's there's here's let's i've we've you've i'll you'll we'll";
