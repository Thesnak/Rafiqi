//! Pages of PDF files into a new one, as they are: the objects each page needs
//! are copied, so text stays text. Nothing is drawn, and the files are only read.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::{self, Write};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use miniz_oxide::inflate::decompress_to_vec_zlib_with_limit;

#[derive(Debug)]
pub enum Trouble {
    Stopped,
    /// It has a password, or may not be changed.
    Locked,
    /// Not a PDF, or too broken.
    Broken,
    Write(io::Error),
}

type Res<T> = Result<T, Trouble>;

/// Objects inside objects, deeper than any real file has them.
const DEEPEST: usize = 100;
/// What a packed list of objects may unpack to. (Pages' contents stay packed.)
const LARGEST: usize = 256 * 1024 * 1024;

type Dict = Vec<(Vec<u8>, Obj)>;

/// An object. Numbers, strings and names are kept as they are written.
#[derive(Clone, Debug, PartialEq)]
enum Obj {
    /// A number, true, false or null.
    Plain(Vec<u8>),
    /// With its brackets.
    Str(Vec<u8>),
    /// With its slash.
    Name(Vec<u8>),
    Arr(Vec<Obj>),
    Dict(Dict),
    Ref(u32),
}

fn null() -> Obj {
    Obj::Plain(b"null".to_vec())
}

fn key<'a>(d: &'a Dict, name: &[u8]) -> Option<&'a Obj> {
    d.iter().find(|(k, _)| k == name).map(|(_, v)| v)
}

fn number(o: &Obj) -> Option<usize> {
    match o {
        Obj::Plain(n) => std::str::from_utf8(n).ok()?.parse().ok(),
        _ => None,
    }
}

fn is_space(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_plain(b: u8) -> bool {
    !is_space(b) && !b"()<>[]{}/%".contains(&b)
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let first = *needle.first()?;
    let mut at = from;
    loop {
        at += hay.get(at..)?.iter().position(|b| *b == first)?;
        if hay[at..].starts_with(needle) {
            return Some(at);
        }
        at += 1;
    }
}

fn rfind(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).rposition(|w| w == needle)
}

/// Reads objects from `b`, at `at`.
struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(b: &'a [u8], at: usize) -> Self {
        Reader { b, at: at.min(b.len()) }
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.at).copied()
    }

    fn skip(&mut self) {
        while let Some(c) = self.peek() {
            if c == b'%' {
                while self.peek().is_some_and(|c| c != b'\n' && c != b'\r') {
                    self.at += 1;
                }
            } else if is_space(c) {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    /// Whether `word` is next; then it is read.
    fn word(&mut self, word: &[u8]) -> bool {
        self.skip();
        let is = self.b.get(self.at..).is_some_and(|r| r.starts_with(word));
        if is {
            self.at += word.len();
        }
        is
    }

    fn plain(&mut self) -> &'a [u8] {
        let from = self.at;
        while self.peek().is_some_and(is_plain) {
            self.at += 1;
        }
        &self.b[from..self.at]
    }

    fn int(&mut self) -> Option<usize> {
        self.skip();
        std::str::from_utf8(self.plain()).ok()?.parse().ok()
    }

    /// "12 0 obj": the 12.
    fn heading(&mut self) -> Option<u32> {
        let n = self.int()?;
        self.int()?;
        self.word(b"obj").then_some(n as u32)
    }

    fn string(&mut self) -> Option<Obj> {
        let from = self.at;
        if self.peek()? == b'<' {
            self.at = find(self.b, b">", from)? + 1;
            return Some(Obj::Str(self.b[from..self.at].to_vec()));
        }
        let mut open = 0;
        loop {
            match self.peek()? {
                b'\\' => self.at += 1,
                b'(' => open += 1,
                b')' => open -= 1,
                _ => {}
            }
            self.at += 1;
            if open == 0 {
                return Some(Obj::Str(self.b.get(from..self.at)?.to_vec()));
            }
        }
    }

    fn object(&mut self, deep: usize) -> Option<Obj> {
        if deep > DEEPEST {
            return None;
        }
        self.skip();
        match self.peek()? {
            b'/' => {
                let from = self.at;
                self.at += 1;
                self.plain();
                Some(Obj::Name(self.b[from..self.at].to_vec()))
            }
            b'<' if self.b.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                let mut d = Dict::new();
                while !self.word(b">>") {
                    let Obj::Name(k) = self.object(deep + 1)? else { return None };
                    d.push((k, self.object(deep + 1)?));
                }
                Some(Obj::Dict(d))
            }
            b'(' | b'<' => self.string(),
            b'[' => {
                self.at += 1;
                let mut a = Vec::new();
                while !self.word(b"]") {
                    a.push(self.object(deep + 1)?);
                }
                Some(Obj::Arr(a))
            }
            _ => {
                let word = self.plain();
                if word.is_empty() {
                    return None;
                }
                // "12 0 R"?
                if word.iter().all(u8::is_ascii_digit) {
                    let after = self.at;
                    if self.int().is_some() && self.word(b"R") && !self.peek().is_some_and(is_plain) {
                        return std::str::from_utf8(word).ok()?.parse().ok().map(Obj::Ref);
                    }
                    self.at = after;
                }
                Some(Obj::Plain(word.to_vec()))
            }
        }
    }
}

/// Where an object is.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Place {
    At(usize),
    /// In a packed list: the list's number, and which one there.
    Packed(u32, usize),
}

/// A packed list, unpacked, and where each object starts in it.
struct Pack {
    bytes: Vec<u8>,
    starts: Vec<(u32, usize)>,
}

/// An object, and where the bytes of its stream are if it has one.
type Whole = (Obj, Option<(usize, usize)>);

pub struct Doc {
    b: Vec<u8>,
    places: HashMap<u32, Place>,
    trailer: Dict,
    packs: RefCell<HashMap<u32, Option<Rc<Pack>>>>,
    pages: Vec<Page>,
    /// Every page and list of pages, taken or not.
    tree: HashSet<u32>,
}

struct Page {
    id: Option<u32>,
    dict: Dict,
}

impl Doc {
    pub fn open(b: Vec<u8>) -> Res<Doc> {
        let mut doc = Doc { b, places: HashMap::new(), trailer: Dict::new(), packs: RefCell::default(), pages: Vec::new(), tree: HashSet::new() };
        let mut fine = doc.read_tables().is_some() && doc.places_are_right();
        if fine {
            doc.unlocked()?;
            fine = doc.read_pages().is_some();
        }
        if !fine {
            doc.search();
            doc.unlocked()?;
            doc.read_pages().ok_or(Trouble::Broken)?;
        }
        Ok(doc)
    }

    pub fn count(&self) -> usize {
        self.pages.len()
    }

    fn unlocked(&self) -> Res<()> {
        if key(&self.trailer, b"/Encrypt").is_some_and(|e| *self.get(e) != null()) { Err(Trouble::Locked) } else { Ok(()) }
    }

    /// Follows the tables from the end of the file, the newest first.
    fn read_tables(&mut self) -> Option<()> {
        let start = rfind(&self.b, b"startxref")? + 9;
        let mut next = vec![Reader::new(&self.b, start).int()?];
        let mut seen = HashSet::new();
        while let Some(at) = next.pop() {
            if !seen.insert(at) {
                continue;
            }
            let d = self.read_table(at)?;
            // What it points at comes before older tables.
            next.extend(key(&d, b"/Prev").and_then(number));
            next.extend(key(&d, b"/XRefStm").and_then(number));
            if self.trailer.is_empty() {
                self.trailer = d;
            }
        }
        key(&self.trailer, b"/Root").map(|_| ())
    }

    fn read_table(&mut self, at: usize) -> Option<Dict> {
        let mut found = Vec::new();
        let mut r = Reader::new(&self.b, at);
        let d = if r.word(b"xref") {
            while !r.word(b"trailer") {
                let (first, count) = (r.int()?, r.int()?);
                for i in 0..count {
                    let (offset, _) = (r.int()?, r.int()?);
                    r.skip();
                    // A free one hides an older one of its number.
                    let used = r.plain() == b"n";
                    found.push((first.saturating_add(i) as u32, used.then_some(Place::At(offset))));
                }
            }
            let Obj::Dict(d) = r.object(0)? else { return None };
            d
        } else {
            let (Obj::Dict(d), Some(data)) = self.whole_at(at)?.1 else { return None };
            let numbers = |name: &[u8]| match key(&d, name) {
                Some(Obj::Arr(a)) => a.iter().map(number).collect::<Option<Vec<_>>>(),
                _ => None,
            };
            let w = numbers(b"/W").filter(|w| w.len() == 3 && w.iter().all(|n| *n <= 8) && w.iter().sum::<usize>() > 0)?;
            let index = numbers(b"/Index").unwrap_or_else(|| vec![0, key(&d, b"/Size").and_then(number).unwrap_or(0)]);
            let bytes = self.unpacked(&d, data)?;
            let mut rows = bytes.chunks_exact(w.iter().sum());
            for part in index.chunks_exact(2) {
                for i in 0..part[1] {
                    let Some(row) = rows.next() else { break };
                    let field = |from: usize, len: usize| row[from..from + len].iter().fold(0usize, |n, b| n << 8 | usize::from(*b));
                    let kind = if w[0] == 0 { 1 } else { field(0, w[0]) };
                    let (a, b) = (field(w[0], w[1]), field(w[0] + w[1], w[2]));
                    let place = match kind {
                        1 => Some(Place::At(a)),
                        2 => Some(Place::Packed(a as u32, b)),
                        _ => None,
                    };
                    found.push((part[0].saturating_add(i) as u32, place));
                }
            }
            d
        };
        self.note(found);
        Some(d)
    }

    /// Keeps what a newer table hasn't said already.
    fn note(&mut self, found: Vec<(u32, Option<Place>)>) {
        for (n, place) in found {
            // A place of nowhere: gone.
            self.places.entry(n).or_insert(place.unwrap_or(Place::At(usize::MAX)));
        }
    }

    /// Whether every object is where the tables say.
    fn places_are_right(&self) -> bool {
        self.places.iter().all(|(n, p)| match p {
            Place::At(usize::MAX) => true,
            Place::At(at) => Reader::new(&self.b, *at).heading() == Some(*n),
            Place::Packed(list, _) => matches!(self.places.get(list), Some(Place::At(_))),
        })
    }

    /// Makes the table again, by looking for objects from start to end.
    fn search(&mut self) {
        self.places.clear();
        self.trailer.clear();
        self.packs.borrow_mut().clear();
        self.pages.clear();
        self.tree.clear();
        let (mut at, mut lists, mut root) = (0, Vec::new(), None);
        while let Some(hit) = find(&self.b, b"obj", at) {
            at = hit + 3;
            // Back over "12 0 " to where it starts.
            let mut from = hit;
            for _ in 0..2 {
                while from > 0 && is_space(self.b[from - 1]) {
                    from -= 1;
                }
                while from > 0 && self.b[from - 1].is_ascii_digit() {
                    from -= 1;
                }
            }
            let Some((n, (obj, data))) = self.whole_at(from) else { continue };
            // The last of a number counts.
            self.places.insert(n, Place::At(from));
            if let Some((_, end)) = data {
                at = end;
            }
            let Obj::Dict(d) = obj else { continue };
            match key(&d, b"/Type") {
                Some(Obj::Name(t)) if t == b"/ObjStm" => lists.push(n),
                Some(Obj::Name(t)) if t == b"/Catalog" => root = Some(n),
                Some(Obj::Name(t)) if t == b"/XRef" && key(&d, b"/Root").is_some() => self.trailer = d,
                _ => {}
            }
        }
        for list in lists.into_iter().rev() {
            for (i, (n, start)) in self.pack(list).map(|p| p.starts.clone()).unwrap_or_default().into_iter().enumerate() {
                self.places.entry(n).or_insert(Place::Packed(list, i));
                let catalog = || matches!(self.pack(list).and_then(|p| Reader::new(&p.bytes, start).object(0)), Some(Obj::Dict(d)) if key(&d, b"/Type") == Some(&Obj::Name(b"/Catalog".to_vec())));
                if root.is_none() && catalog() {
                    root = Some(n);
                }
            }
        }
        let mut at = 0;
        while let Some(hit) = find(&self.b, b"trailer", at) {
            at = hit + 7;
            if let Some(Obj::Dict(d)) = Reader::new(&self.b, at).object(0) {
                if key(&d, b"/Root").is_some() {
                    self.trailer = d;
                }
            }
        }
        if let (None, Some(root)) = (key(&self.trailer, b"/Root"), root) {
            self.trailer.push((b"/Root".to_vec(), Obj::Ref(root)));
        }
    }

    /// The object at this place in the file, with its number.
    fn whole_at(&self, at: usize) -> Option<(u32, Whole)> {
        let mut r = Reader::new(&self.b, at);
        let n = r.heading()?;
        let obj = r.object(0)?;
        let Obj::Dict(d) = &obj else { return Some((n, (obj, None))) };
        if !r.word(b"stream") {
            return Some((n, (obj, None)));
        }
        let mut from = r.at;
        if self.b.get(from) == Some(&b'\r') {
            from += 1;
        }
        if self.b.get(from) == Some(&b'\n') {
            from += 1;
        }
        // The length may be an object of its own, and may be wrong.
        let len = match key(d, b"/Length") {
            Some(Obj::Ref(l)) if *l != n => self.length(*l),
            Some(l) => number(l),
            None => None,
        };
        let ends = |end: &usize| self.b.len() >= *end && Reader::new(&self.b, *end).word(b"endstream");
        let end = len.and_then(|l| from.checked_add(l)).filter(ends).or_else(|| {
            let end = find(&self.b, b"endstream", from)?;
            // The line's end before it is not the stream's.
            let end = if end > from && self.b[end - 1] == b'\n' { end - 1 } else { end };
            Some(if end > from && self.b[end - 1] == b'\r' { end - 1 } else { end })
        })?;
        Some((n, (obj, Some((from, end)))))
    }

    /// A stream's length that stands elsewhere: a number, never a stream.
    fn length(&self, n: u32) -> Option<usize> {
        match self.places.get(&n)? {
            Place::At(at) => {
                let mut r = Reader::new(&self.b, *at);
                (r.heading()? == n).then(|| r.int())?
            }
            Place::Packed(..) => None,
        }
    }

    fn unpacked(&self, d: &Dict, (from, end): (usize, usize)) -> Option<Vec<u8>> {
        let raw = &self.b[from..end];
        let one = |o: Option<&Obj>| match o {
            Some(Obj::Arr(a)) if a.len() == 1 => a.first().cloned(),
            Some(Obj::Arr(a)) if a.is_empty() => None,
            o => o.map(|o| self.get(o).into_owned()),
        };
        match one(key(d, b"/Filter")) {
            None => return Some(raw.to_vec()),
            Some(Obj::Name(f)) if f == b"/FlateDecode" || f == b"/Fl" => {}
            _ => return None,
        }
        let bytes = decompress_to_vec_zlib_with_limit(raw, LARGEST).or_else(|e| if e.output.is_empty() { Err(()) } else { Ok(e.output) }).ok()?;
        let Some(Obj::Dict(how)) = one(key(d, b"/DecodeParms")) else { return Some(bytes) };
        let of = |name: &[u8], usual| key(&how, name).and_then(number).unwrap_or(usual);
        match of(b"/Predictor", 1) {
            1 => Some(bytes),
            10.. => unfiltered(&bytes, of(b"/Columns", 1), of(b"/Colors", 1).saturating_mul(of(b"/BitsPerComponent", 8)).div_ceil(8)),
            _ => None,
        }
    }

    fn pack(&self, n: u32) -> Option<Rc<Pack>> {
        if let Some(known) = self.packs.borrow().get(&n) {
            return known.clone();
        }
        // Known as missing while it is read, so that it can't ask for itself.
        self.packs.borrow_mut().insert(n, None);
        let read = || {
            let Some(Place::At(at)) = self.places.get(&n) else { return None };
            let (_, (Obj::Dict(d), Some(data))) = self.whole_at(*at)? else { return None };
            let bytes = self.unpacked(&d, data)?;
            let (count, first) = (number(key(&d, b"/N")?)?, number(key(&d, b"/First")?)?);
            let mut r = Reader::new(&bytes, 0);
            let starts = (0..count).map_while(|_| Some((r.int()? as u32, first.saturating_add(r.int()?)))).collect();
            Some(Rc::new(Pack { bytes, starts }))
        };
        let pack = read();
        self.packs.borrow_mut().insert(n, pack.clone());
        pack
    }

    fn whole(&self, n: u32) -> Option<Whole> {
        match *self.places.get(&n)? {
            Place::At(at) => self.whole_at(at).filter(|(m, _)| *m == n).map(|(_, w)| w),
            Place::Packed(list, i) => {
                let pack = self.pack(list)?;
                // Its place in the list may be wrong; its number isn't.
                let (_, start) = pack.starts.get(i).filter(|(m, _)| *m == n).or_else(|| pack.starts.iter().find(|(m, _)| *m == n))?;
                Some((Reader::new(&pack.bytes, *start).object(0)?, None))
            }
        }
    }

    /// The object itself, where `o` only says which.
    fn get<'a>(&self, o: &'a Obj) -> std::borrow::Cow<'a, Obj> {
        use std::borrow::Cow;
        let Obj::Ref(n) = o else { return Cow::Borrowed(o) };
        let mut n = *n;
        for _ in 0..DEEPEST {
            match self.whole(n) {
                Some((Obj::Ref(m), _)) => n = m,
                Some((o, _)) => return Cow::Owned(o),
                None => break,
            }
        }
        Cow::Owned(null())
    }

    fn dict(&self, o: Option<&Obj>) -> Option<Dict> {
        match self.get(o?).into_owned() {
            Obj::Dict(d) => Some(d),
            _ => None,
        }
    }

    fn list(&self, o: Option<&Obj>) -> Vec<Obj> {
        match o.map(|o| self.get(o).into_owned()) {
            Some(Obj::Arr(a)) => a,
            _ => Vec::new(),
        }
    }

    fn root(&self) -> Option<Dict> {
        self.dict(key(&self.trailer, b"/Root"))
    }

    fn read_pages(&mut self) -> Option<()> {
        let root = self.root()?;
        let (mut pages, mut tree) = (Vec::new(), HashSet::new());
        self.walk(key(&root, b"/Pages")?, &Dict::new(), 0, &mut pages, &mut tree)?;
        (self.pages, self.tree) = (pages, tree);
        (!self.pages.is_empty()).then_some(())
    }

    /// Collects the pages under `node`, with what they inherit. `None` when one
    /// is missing: a page must not go unnoticed.
    fn walk(&self, node: &Obj, given: &Dict, deep: usize, pages: &mut Vec<Page>, tree: &mut HashSet<u32>) -> Option<()> {
        const INHERITED: [&[u8]; 4] = [b"/Resources", b"/MediaBox", b"/CropBox", b"/Rotate"];
        let id = if let Obj::Ref(n) = node { Some(*n) } else { None };
        if deep > DEEPEST || id.is_some_and(|n| !tree.insert(n)) {
            return None;
        }
        let mut d = self.dict(Some(node))?;
        for (k, v) in given {
            if key(&d, k).is_none() {
                d.push((k.clone(), v.clone()));
            }
        }
        if key(&d, b"/Kids").is_none() {
            match key(&d, b"/Type") {
                Some(Obj::Name(t)) if t == b"/Catalog" => return None,
                // A list with nothing in it.
                Some(Obj::Name(t)) if t == b"/Pages" => return Some(()),
                _ => {}
            }
            pages.push(Page { id, dict: d });
            return Some(());
        }
        let given: Dict = d.iter().filter(|(k, _)| INHERITED.contains(&k.as_slice())).cloned().collect();
        self.list(key(&d, b"/Kids")).iter().try_for_each(|kid| self.walk(kid, &given, deep + 1, pages, tree))
    }

    /// The places the document has names for.
    fn names(&self) -> HashMap<Vec<u8>, Obj> {
        let mut out = HashMap::new();
        let Some(root) = self.root() else { return out };
        for (k, v) in self.dict(key(&root, b"/Dests")).unwrap_or_default() {
            out.insert(k, v);
        }
        let mut next: Vec<Obj> = self.dict(key(&root, b"/Names")).and_then(|n| key(&n, b"/Dests").cloned()).into_iter().collect();
        let mut seen = HashSet::new();
        while let Some(node) = next.pop() {
            if matches!(node, Obj::Ref(n) if !seen.insert(n)) {
                continue;
            }
            let Some(d) = self.dict(Some(&node)) else { continue };
            next.extend(self.list(key(&d, b"/Kids")));
            for pair in self.list(key(&d, b"/Names")).chunks_exact(2) {
                out.insert(spelled(&pair[0]), pair[1].clone());
            }
        }
        out
    }
}

/// Undoes PNG's filters: each row starts with which one it has.
fn unfiltered(bytes: &[u8], columns: usize, step: usize) -> Option<Vec<u8>> {
    let wide = columns.checked_mul(step.max(1)).filter(|w| (1..=bytes.len()).contains(w))?;
    let step = step.max(1);
    let (mut out, mut above) = (Vec::with_capacity(bytes.len()), vec![0u8; wide]);
    for row in bytes.chunks_exact(wide + 1) {
        let mut now = row[1..].to_vec();
        for i in 0..wide {
            let left = if i >= step { now[i - step] } else { 0 };
            let corner = if i >= step { above[i - step] } else { 0 };
            let up = above[i];
            let add = match row[0] {
                0 => 0,
                1 => left,
                2 => up,
                3 => ((u16::from(left) + u16::from(up)) / 2) as u8,
                4 => {
                    let p = i16::from(left) + i16::from(up) - i16::from(corner);
                    let off = |v: u8| (p - i16::from(v)).abs();
                    if off(left) <= off(up) && off(left) <= off(corner) { left } else if off(up) <= off(corner) { up } else { corner }
                }
                _ => return None,
            };
            now[i] = now[i].wrapping_add(add);
        }
        out.extend_from_slice(&now);
        above = now;
    }
    Some(out)
}

/// A string's own bytes, however it is written, or a name with its slash: to
/// tell whether two are the same.
fn spelled(o: &Obj) -> Vec<u8> {
    let raw = match o {
        Obj::Name(n) => return n.clone(),
        Obj::Str(s) => s,
        _ => return Vec::new(),
    };
    let inside = &raw[1..raw.len().max(2) - 1];
    if raw[0] == b'<' {
        let mut digits: Vec<u8> = inside.iter().filter_map(|c| (*c as char).to_digit(16)).map(|d| d as u8).collect();
        if digits.len() % 2 == 1 {
            digits.push(0);
        }
        return digits.chunks_exact(2).map(|d| d[0] << 4 | d[1]).collect();
    }
    let (mut out, mut i) = (Vec::new(), 0);
    while i < inside.len() {
        let c = inside[i];
        i += 1;
        if c != b'\\' {
            out.push(c);
            continue;
        }
        let Some(&c) = inside.get(i) else { break };
        i += 1;
        match c {
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'b' => out.push(8),
            b'f' => out.push(12),
            // The line goes on.
            b'\n' => {}
            b'\r' => i += usize::from(inside.get(i) == Some(&b'\n')),
            b'0'..=b'7' => {
                let mut v = u32::from(c - b'0');
                for _ in 0..2 {
                    let Some(d) = inside.get(i).filter(|d| (b'0'..=b'7').contains(d)) else { break };
                    v = v * 8 + u32::from(d - b'0');
                    i += 1;
                }
                out.push(v as u8);
            }
            c => out.push(c),
        }
    }
    out
}

/// A new PDF, written as it goes. Objects 1 and 2 are the catalogue and the list
/// of pages, written last.
pub struct Writer<W: Write> {
    out: W,
    at: u64,
    /// Where each object starts; 0: not yet written.
    starts: Vec<u64>,
    pages: Vec<u32>,
    fields: Vec<Obj>,
    /// What else the first document with a form says about it.
    form: Dict,
    layers: Vec<Obj>,
    hidden: Vec<Obj>,
    order: Vec<Obj>,
}

/// Copying from one document: what its objects are called in the new one.
struct Copying<'a> {
    doc: &'a Doc,
    names: HashMap<Vec<u8>, Obj>,
    new: HashMap<u32, u32>,
    left: Vec<(u32, u32)>,
}

impl Copying<'_> {
    /// `o` as it is in the new document.
    fn moved(&mut self, o: &Obj, starts: &mut Vec<u64>, deep: usize) -> Obj {
        if deep > 2 * DEEPEST {
            return null();
        }
        match o {
            Obj::Ref(n) => {
                if let Some(new) = self.new.get(n) {
                    return Obj::Ref(*new);
                }
                // A page that isn't taken stays behind, and so does what is missing.
                if self.doc.tree.contains(n) || matches!(self.doc.places.get(n), None | Some(Place::At(usize::MAX))) {
                    return null();
                }
                starts.push(0);
                let new = starts.len() as u32;
                self.new.insert(*n, new);
                self.left.push((*n, new));
                Obj::Ref(new)
            }
            Obj::Arr(a) => Obj::Arr(a.iter().map(|o| self.moved(o, starts, deep + 1)).collect()),
            Obj::Dict(d) => Obj::Dict(self.moved_dict(d, starts, deep + 1)),
            o => o.clone(),
        }
    }

    fn moved_dict(&mut self, d: &Dict, starts: &mut Vec<u64>, deep: usize) -> Dict {
        let goes = key(d, b"/S") == Some(&Obj::Name(b"/GoTo".to_vec()));
        d.iter()
            .map(|(k, v)| {
                let place = if k == b"/Dest" || goes && k == b"/D" { self.place(v) } else { None };
                (k.clone(), self.moved(place.as_ref().unwrap_or(v), starts, deep))
            })
            .collect()
    }

    /// Where a link by name goes.
    fn place(&self, name: &Obj) -> Option<Obj> {
        let name = self.doc.get(name);
        if !matches!(*name, Obj::Str(_) | Obj::Name(_)) {
            return None;
        }
        match self.doc.get(self.names.get(&spelled(&name))?).into_owned() {
            Obj::Dict(d) => key(&d, b"/D").cloned(),
            o => Some(o),
        }
    }
}

fn spell(o: &Obj, out: &mut Vec<u8>) {
    match o {
        Obj::Plain(b) | Obj::Str(b) | Obj::Name(b) => out.extend_from_slice(b),
        Obj::Ref(n) => out.extend_from_slice(format!("{n} 0 R").as_bytes()),
        Obj::Arr(a) => {
            out.push(b'[');
            for (i, o) in a.iter().enumerate() {
                if i > 0 {
                    out.push(b' ');
                }
                spell(o, out);
            }
            out.push(b']');
        }
        Obj::Dict(d) => {
            out.extend_from_slice(b"<<");
            for (k, v) in d {
                out.extend_from_slice(k);
                out.push(b' ');
                spell(v, out);
                out.push(b'\n');
            }
            out.extend_from_slice(b">>");
        }
    }
}

const PAGES: u32 = 2;

impl<W: Write> Writer<W> {
    pub fn new(out: W) -> Res<Writer<W>> {
        let (fields, form, layers, hidden, order) = Default::default();
        let mut w = Writer { out, at: 0, starts: vec![0; 2], pages: Vec::new(), fields, form, layers, hidden, order };
        w.put(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n")?;
        Ok(w)
    }

    fn put(&mut self, b: &[u8]) -> Res<()> {
        self.at += b.len() as u64;
        self.out.write_all(b).map_err(Trouble::Write)
    }

    fn write(&mut self, n: u32, o: &Obj, data: Option<&[u8]>) -> Res<()> {
        self.starts[n as usize - 1] = self.at;
        let mut b = format!("{n} 0 obj\n").into_bytes();
        spell(o, &mut b);
        if let Some(data) = data {
            b.extend_from_slice(b"\nstream\n");
            self.put(&b)?;
            self.put(data)?;
            b = b"\nendstream".to_vec();
        }
        b.extend_from_slice(b"\nendobj\n");
        self.put(&b)
    }

    /// Adds these pages of `doc` (from 0), in this order.
    pub fn add(&mut self, doc: &Doc, pages: &[usize], stop: &AtomicBool, progress: &dyn Fn(f32)) -> Res<()> {
        let taken: Vec<&Page> = pages.iter().filter_map(|i| doc.pages.get(*i)).collect();
        let mut c = Copying { doc, names: doc.names(), new: HashMap::new(), left: Vec::new() };
        // All of them first: they may link to each other.
        let first = self.starts.len() as u32 + 1;
        for (n, page) in (first..).zip(&taken) {
            self.starts.push(0);
            self.pages.push(n);
            if let Some(id) = page.id {
                c.new.entry(id).or_insert(n);
            }
        }
        for (i, (n, page)) in (first..).zip(&taken).enumerate() {
            let own: Dict = page.dict.iter().filter(|(k, _)| !matches!(k.as_slice(), b"/Parent" | b"/B" | b"/StructParents")).cloned().collect();
            let mut d = c.moved_dict(&own, &mut self.starts, 0);
            d.push((b"/Parent".to_vec(), Obj::Ref(PAGES)));
            self.write(n, &Obj::Dict(d), None)?;
            self.copy_left(&mut c, stop)?;
            progress((i + 1) as f32 / taken.len() as f32);
        }
        self.add_form(&mut c, &taken);
        self.add_layers(&mut c);
        self.copy_left(&mut c, stop)
    }

    /// Writes what the objects so far point at, and what that points at.
    fn copy_left(&mut self, c: &mut Copying, stop: &AtomicBool) -> Res<()> {
        while let Some((old, new)) = c.left.pop() {
            if stop.load(Ordering::Relaxed) {
                return Err(Trouble::Stopped);
            }
            let Some((obj, data)) = c.doc.whole(old) else {
                self.write(new, &null(), None)?;
                continue;
            };
            let mut obj = obj;
            if let (Obj::Dict(d), Some((from, end))) = (&mut obj, data) {
                // The one there was may be wrong, or an object of its own.
                d.retain(|(k, _)| k != b"/Length");
                d.push((b"/Length".to_vec(), Obj::Plain((end - from).to_string().into_bytes())));
            }
            let obj = c.moved(&obj, &mut self.starts, 0);
            self.write(new, &obj, data.map(|(from, end)| &c.doc.b[from..end]))?;
        }
        Ok(())
    }

    /// The form's fields that show on a page taken.
    fn add_form(&mut self, c: &mut Copying, taken: &[&Page]) {
        let Some(form) = c.doc.root().and_then(|r| c.doc.dict(key(&r, b"/AcroForm"))) else { return };
        let shown: HashSet<u32> = taken.iter().flat_map(|p| c.doc.list(key(&p.dict, b"/Annots"))).filter_map(|a| if let Obj::Ref(n) = a { Some(n) } else { None }).collect();
        for field in c.doc.list(key(&form, b"/Fields")) {
            let (mut next, mut seen, mut shows) = (vec![field.clone()], HashSet::new(), false);
            while let Some(f) = next.pop() {
                let Obj::Ref(n) = f else { continue };
                if seen.insert(n) {
                    shows |= shown.contains(&n);
                    next.extend(c.doc.dict(Some(&f)).map(|d| c.doc.list(key(&d, b"/Kids"))).unwrap_or_default());
                }
            }
            if shows {
                self.fields.push(c.moved(&field, &mut self.starts, 0));
            }
        }
        if self.form.is_empty() {
            let kept: Dict = form.into_iter().filter(|(k, _)| matches!(k.as_slice(), b"/DR" | b"/DA" | b"/Q" | b"/NeedAppearances")).collect();
            self.form = c.moved_dict(&kept, &mut self.starts, 0);
        }
    }

    /// Layers, and which of them are hidden: all would show otherwise.
    fn add_layers(&mut self, c: &mut Copying) {
        let Some(all) = c.doc.root().and_then(|r| c.doc.dict(key(&r, b"/OCProperties"))) else { return };
        let layers = c.doc.list(key(&all, b"/OCGs"));
        let how = c.doc.dict(key(&all, b"/D")).unwrap_or_default();
        let hidden = if key(&how, b"/BaseState") == Some(&Obj::Name(b"/OFF".to_vec())) {
            let on = c.doc.list(key(&how, b"/ON"));
            layers.iter().filter(|l| !on.contains(l)).cloned().collect()
        } else {
            c.doc.list(key(&how, b"/OFF"))
        };
        for (from, to) in [(layers, &mut self.layers), (hidden, &mut self.hidden), (c.doc.list(key(&how, b"/Order")), &mut self.order)] {
            to.extend(from.iter().map(|o| c.moved(o, &mut self.starts, 0)));
        }
    }

    /// Writes the rest; `W` for the caller to flush.
    pub fn finish(mut self) -> Res<W> {
        let name = |s: &str| Obj::Name(s.as_bytes().to_vec());
        let entry = |k: &str, v: Obj| (k.as_bytes().to_vec(), v);
        let kids = Obj::Arr(self.pages.iter().map(|n| Obj::Ref(*n)).collect());
        let count = Obj::Plain(self.pages.len().to_string().into_bytes());
        self.write(PAGES, &Obj::Dict(vec![entry("/Type", name("/Pages")), entry("/Count", count), entry("/Kids", kids)]), None)?;
        let mut root = vec![entry("/Type", name("/Catalog")), entry("/Pages", Obj::Ref(PAGES))];
        if !self.fields.is_empty() {
            let mut form = std::mem::take(&mut self.form);
            form.push(entry("/Fields", Obj::Arr(std::mem::take(&mut self.fields))));
            root.push(entry("/AcroForm", Obj::Dict(form)));
        }
        if !self.layers.is_empty() {
            let [all, off, order] = [&mut self.layers, &mut self.hidden, &mut self.order].map(|v| Obj::Arr(std::mem::take(v)));
            let how = Obj::Dict(vec![entry("/OFF", off), entry("/Order", order)]);
            root.push(entry("/OCProperties", Obj::Dict(vec![entry("/OCGs", all), entry("/D", how)])));
        }
        self.write(1, &Obj::Dict(root), None)?;
        let table = self.at;
        let mut b = format!("xref\n0 {}\n0000000000 65535 f \n", self.starts.len() + 1).into_bytes();
        for s in &self.starts {
            b.extend_from_slice(format!("{s:010} 00000 n \n").as_bytes());
        }
        b.extend_from_slice(format!("trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{table}\n%%EOF\n", self.starts.len() + 1).as_bytes());
        self.put(&b)?;
        Ok(self.out)
    }
}

/// The pages `text` names in a document of `count`, from 0 and in its order:
/// "1-3, 5", "8-" to the end, "-3" from the start. `None` when it names none, or
/// one there isn't.
pub fn chosen(text: &str, count: usize) -> Option<Vec<usize>> {
    // Arabic, Persian and Hindi digits, and the commas and dashes of keyboards elsewhere.
    let plain: String = text
        .chars()
        .map(|c| match c {
            '\u{660}'..='\u{669}' => (b'0' + (c as u32 - 0x660) as u8) as char,
            '\u{6F0}'..='\u{6F9}' => (b'0' + (c as u32 - 0x6F0) as u8) as char,
            '\u{966}'..='\u{96F}' => (b'0' + (c as u32 - 0x966) as u8) as char,
            '\u{FF10}'..='\u{FF19}' => (b'0' + (c as u32 - 0xFF10) as u8) as char,
            '،' | '、' | '，' | ';' | '؛' => ',',
            '\u{2010}'..='\u{2015}' | '－' | 'ー' => '-',
            c => c,
        })
        .collect();
    let page = |s: &str| s.parse::<usize>().ok().filter(|n| (1..=count).contains(n));
    let mut out = Vec::new();
    // "1 - 3" is one part, "1 3" two.
    let joined = plain.split('-').map(str::trim).collect::<Vec<_>>().join("-");
    for part in joined.split([',', ' ']).filter(|p| !p.is_empty()) {
        let (from, to) = match part.split_once('-') {
            None => (page(part)?, page(part)?),
            Some(("", "")) => return None,
            Some((from, to)) => (if from.is_empty() { 1 } else { page(from)? }, if to.is_empty() { count } else { page(to)? }),
        };
        let all: Vec<usize> = if from <= to { (from..=to).collect() } else { (to..=from).rev().collect() };
        out.extend(all.into_iter().map(|n| n - 1));
    }
    let mut seen = HashSet::new();
    out.retain(|n| seen.insert(*n));
    (!out.is_empty()).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    static GO: AtomicBool = AtomicBool::new(false);

    /// A PDF of these objects ("n: body"), with a table.
    fn file(objects: &[(u32, &str)], trailer: &str) -> Vec<u8> {
        let mut b = b"%PDF-1.4\n".to_vec();
        let mut places = Vec::new();
        for (n, body) in objects {
            places.push((*n, b.len()));
            b.extend_from_slice(format!("{n} 0 obj\n{body}\nendobj\n").as_bytes());
        }
        let table = b.len();
        b.extend_from_slice(b"xref\n");
        for (n, at) in places {
            b.extend_from_slice(format!("{n} 1\n{at:010} 00000 n \n").as_bytes());
        }
        b.extend_from_slice(format!("trailer\n<< {trailer} >>\nstartxref\n{table}\n%%EOF").as_bytes());
        b
    }

    const THREE: [(u32, &str); 9] = [
        (1, "<< /Type /Catalog /Pages 2 0 R /Names << /Dests << /Names [(last\\051) [8 0 R /Fit]] >> >> >>"),
        (2, "<< /Type /Pages /Count 3 /Kids [3 0 R 4 0 R] /MediaBox [0 0 200 100] /Rotate 90 >>"),
        (3, "<< /Type /Page /Parent 2 0 R /Contents 6 0 R /Annots [5 0 R << /Subtype /Link /Dest <6C61737429> >>] >>"),
        (4, "<< /Type /Pages /Parent 2 0 R /Count 2 /Kids [7 0 R 8 0 R] /MediaBox [0 0 50 50] >>"),
        (5, "<< /Subtype /Link /P 3 0 R /A << /S /GoTo /D [7 0 R /Fit] >> >>"),
        (6, "<< /Length 9 0 R >>\nstream\nfirst (page) endobj\nendstream"),
        (7, "<< /Type /Page /Parent 4 0 R /Rotate 0 /Note (second) >>"),
        (8, "<< /Type /Page /Parent 4 0 R /Note (third) >>"),
        (9, "19"),
    ];

    fn made(docs: &[(&Doc, &[usize])]) -> Vec<u8> {
        let mut w = Writer::new(Vec::new()).unwrap();
        for (doc, pages) in docs {
            w.add(doc, pages, &GO, &|_| {}).unwrap();
        }
        w.finish().unwrap()
    }

    fn has(b: &[u8], s: &str) -> bool {
        find(b, s.as_bytes(), 0).is_some()
    }

    fn text(o: Option<&Obj>) -> String {
        let mut b = Vec::new();
        spell(o.unwrap_or(&null()), &mut b);
        String::from_utf8(b).unwrap()
    }

    #[test]
    fn pages_are_found_in_order_with_what_they_inherit() {
        let doc = Doc::open(file(&THREE, "/Root 1 0 R")).unwrap();
        let of = |k: &str| doc.pages.iter().map(|p| text(key(&p.dict, k.as_bytes()))).collect::<Vec<_>>();
        assert_eq!(of("/MediaBox"), ["[0 0 200 100]", "[0 0 50 50]", "[0 0 50 50]"]);
        assert_eq!(of("/Rotate"), ["90", "0", "90"]);
    }

    #[test]
    fn a_page_taken_alone_brings_no_other_along() {
        let doc = Doc::open(file(&THREE, "/Root 1 0 R")).unwrap();
        let b = made(&[(&doc, &[0])]);
        assert!(has(&b, "stream\nfirst (page) endobj\nendstream") && !has(&b, "second") && !has(&b, "third"));
        let new = Doc::open(b).unwrap();
        assert_eq!(new.count(), 1);
        assert_eq!(text(key(&new.pages[0].dict, b"/Rotate")), "90");
    }

    #[test]
    fn links_between_pages_taken_still_go_there() {
        let doc = Doc::open(file(&THREE, "/Root 1 0 R")).unwrap();
        // The other way round.
        let new = Doc::open(made(&[(&doc, &[2, 1, 0])])).unwrap();
        let ids: Vec<u32> = new.pages.iter().filter_map(|p| p.id).collect();
        assert_eq!(new.pages.iter().map(|p| text(key(&p.dict, b"/Note"))).collect::<Vec<_>>(), ["(third)", "(second)", "null"]);
        let links = new.list(key(&new.pages[2].dict, b"/Annots"));
        let by_page = new.dict(links.first()).and_then(|l| new.dict(key(&l, b"/A"))).unwrap();
        assert_eq!(text(key(&by_page, b"/D")), format!("[{} 0 R /Fit]", ids[1]));
        // By name, and written another way than in the list of names.
        let by_name = new.dict(links.get(1)).unwrap();
        assert_eq!(text(key(&by_name, b"/Dest")), format!("[{} 0 R /Fit]", ids[0]));
    }

    #[test]
    fn several_documents_follow_each_other() {
        let doc = Doc::open(file(&THREE, "/Root 1 0 R")).unwrap();
        let new = Doc::open(made(&[(&doc, &[1]), (&doc, &[0, 1, 2])])).unwrap();
        assert_eq!(new.pages.iter().map(|p| text(key(&p.dict, b"/Note"))).collect::<Vec<_>>(), ["(second)", "null", "(second)", "(third)"]);
    }

    #[test]
    fn a_broken_table_is_made_again() {
        let good = file(&THREE, "/Root 1 0 R");
        // Bytes in front move everything; and a file cut off has no table at all.
        let moved = [b"junk\n", good.as_slice()].concat();
        let cut = good[..find(&good, b"xref\n", 0).unwrap()].to_vec();
        for b in [moved, cut] {
            let doc = Doc::open(b).unwrap();
            assert_eq!(doc.count(), 3);
            assert!(has(&made(&[(&doc, &[0])]), "first (page) endobj"));
        }
    }

    #[test]
    fn a_wrong_length_is_not_believed() {
        let mut objects = THREE;
        objects[8].1 = "4";
        let doc = Doc::open(file(&objects, "/Root 1 0 R")).unwrap();
        assert!(has(&made(&[(&doc, &[0])]), "stream\nfirst (page) endobj\nendstream"));
    }

    #[test]
    fn a_later_save_counts() {
        let mut b = file(&THREE, "/Root 1 0 R");
        let old = Reader::new(&b, rfind(&b, b"startxref").unwrap() + 9).int().unwrap();
        let at = b.len() + 1;
        b.extend_from_slice(b"\n7 0 obj\n<< /Type /Page /Note (new) >>\nendobj\n");
        let table = b.len();
        b.extend_from_slice(format!("xref\n7 1\n{at:010} 00000 n \ntrailer\n<< /Root 1 0 R /Prev {old} >>\nstartxref\n{table}\n%%EOF").as_bytes());
        let doc = Doc::open(b).unwrap();
        assert_eq!(text(key(&doc.pages[1].dict, b"/Note")), "(new)");
    }

    /// The same three pages with all but the contents packed, as new programs
    /// write them.
    fn packed(filter: bool) -> Vec<u8> {
        use miniz_oxide::deflate::compress_to_vec_zlib;
        let inside: Vec<(u32, &str)> = THREE.iter().filter(|(n, _)| *n != 6).copied().collect();
        let (mut head, mut body) = (String::new(), String::new());
        for (n, s) in &inside {
            head += &format!("{n} {} ", body.len());
            body += &format!("{s} ");
        }
        let list = compress_to_vec_zlib(format!("{head}{body}").as_bytes(), 6);
        let mut b = b"%PDF-1.5\n".to_vec();
        let content = b.len();
        b.extend_from_slice(b"6 0 obj\n<< /Length 19 >>\nstream\nfirst (page) endobj\nendstream\nendobj\n");
        let pack = b.len();
        b.extend_from_slice(format!("10 0 obj\n<< /Type /ObjStm /N {} /First {} /Filter /FlateDecode /Length {} >>\nstream\n", inside.len(), head.len(), list.len()).as_bytes());
        b.extend_from_slice(&list);
        b.extend_from_slice(b"\nendstream\nendobj\n");
        let table = b.len();
        let mut rows: Vec<[u8; 4]> = Vec::new();
        for n in 0..=11u32 {
            let at = |v: usize| [1, (v >> 8) as u8, v as u8, 0];
            rows.push(match n {
                0 => [0; 4],
                6 => at(content),
                10 => at(pack),
                11 => at(table),
                n => [2, 0, 10, inside.iter().position(|(m, _)| *m == n).unwrap() as u8],
            });
        }
        let mut plain = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            if filter {
                // PNG's "up": what differs from the row above.
                plain.push(2);
                plain.extend((0..4).map(|k| row[k].wrapping_sub(if i > 0 { rows[i - 1][k] } else { 0 })));
            } else {
                plain.extend_from_slice(row);
            }
        }
        let rows = compress_to_vec_zlib(&plain, 6);
        let how = if filter { "/DecodeParms << /Predictor 12 /Columns 4 >>" } else { "" };
        b.extend_from_slice(format!("11 0 obj\n<< /Type /XRef /Size 12 /W [1 2 1] /Root 1 0 R /Filter /FlateDecode {how} /Length {} >>\nstream\n", rows.len()).as_bytes());
        b.extend_from_slice(&rows);
        b.extend_from_slice(format!("\nendstream\nendobj\nstartxref\n{table}\n%%EOF").as_bytes());
        b
    }

    #[test]
    fn packed_objects_are_read_with_a_table_and_without() {
        let plain = Doc::open(file(&THREE, "/Root 1 0 R")).unwrap();
        let want = made(&[(&plain, &[0, 1, 2])]);
        for b in [packed(false), packed(true)] {
            assert!(Doc { b: b.clone(), places: HashMap::new(), trailer: Dict::new(), packs: RefCell::default(), pages: Vec::new(), tree: HashSet::new() }.read_tables().is_some());
            let cut = b[..rfind(&b, b"startxref").unwrap()].to_vec();
            for b in [b, cut] {
                let doc = Doc::open(b).unwrap();
                assert!(made(&[(&doc, &[0, 1, 2])]) == want);
            }
        }
    }

    #[test]
    fn a_form_and_hidden_layers_go_with_their_pages() {
        let objects = [
            (1, "<< /Pages 2 0 R /AcroForm << /DA (/F 9 Tf) /XFA (x) /Fields [5 0 R 6 0 R] >> /OCProperties << /OCGs [7 0 R 8 0 R] /D << /BaseState /OFF /ON [8 0 R] >> >> >>"),
            (2, "<< /Kids [3 0 R 4 0 R] >>"),
            (3, "<< /Annots [5 0 R] >>"),
            (4, "<< /Annots [9 0 R] >>"),
            (5, "<< /T (one) /P 3 0 R >>"),
            (6, "<< /T (two) /Kids [9 0 R] >>"),
            (7, "<< /Name (secret) >>"),
            (8, "<< /Name (seen) >>"),
            (9, "<< /Parent 6 0 R /P 4 0 R >>"),
        ];
        let doc = Doc::open(file(&objects, "/Root 1 0 R")).unwrap();
        let new = Doc::open(made(&[(&doc, &[1])])).unwrap();
        let root = new.root().unwrap();
        let form = new.dict(key(&root, b"/AcroForm")).unwrap();
        let names: Vec<String> = new.list(key(&form, b"/Fields")).iter().map(|f| text(key(&new.dict(Some(f)).unwrap(), b"/T"))).collect();
        assert_eq!(names, ["(two)"]);
        assert!(key(&form, b"/DA").is_some() && key(&form, b"/XFA").is_none());
        let how = new.dict(key(&root, b"/OCProperties")).and_then(|l| new.dict(key(&l, b"/D"))).unwrap();
        let off: Vec<String> = new.list(key(&how, b"/OFF")).iter().map(|l| text(key(&new.dict(Some(l)).unwrap(), b"/Name"))).collect();
        assert_eq!(off, ["(secret)"]);
    }

    #[test]
    fn what_is_locked_or_no_pdf_is_refused() {
        let locked = file(&THREE, "/Root 1 0 R /Encrypt << /Filter /Standard >>");
        assert!(matches!(Doc::open(locked), Err(Trouble::Locked)));
        for b in [&b""[..], b"hello", b"%PDF-1.4\nstartxref\n99999999999\n%%EOF", b"1 0 obj\n<< /Type /Catalog /Pages 1 0 R >>\nendobj"] {
            assert!(matches!(Doc::open(b.to_vec()), Err(Trouble::Broken)));
        }
        // Pages that hold themselves, and brackets without end.
        let round = [(1, "<< /Pages 2 0 R >>"), (2, "<< /Kids [2 0 R] >>")];
        assert!(matches!(Doc::open(file(&round, "/Root 1 0 R")), Err(Trouble::Broken)));
        assert!(matches!(Doc::open([b"1 0 obj ".to_vec(), vec![b'['; 100_000]].concat()), Err(Trouble::Broken)));
    }

    #[test]
    fn a_file_damaged_anywhere_never_brings_us_down() {
        for good in [file(&THREE, "/Root 1 0 R"), packed(true)] {
            for i in 0..good.len() {
                for new in [[0, b'9'], [b'<', 0xFF]][i % 2] {
                    let mut b = good.clone();
                    b[i] = new;
                    if let Ok(doc) = Doc::open(b) {
                        let all: Vec<usize> = (0..doc.count()).collect();
                        let _ = Writer::new(Vec::new()).and_then(|mut w| w.add(&doc, &all, &GO, &|_| {}).and_then(|()| w.finish()));
                    }
                }
            }
        }
    }

    #[test]
    fn a_stop_is_heard() {
        let doc = Doc::open(file(&THREE, "/Root 1 0 R")).unwrap();
        let mut w = Writer::new(Vec::new()).unwrap();
        assert!(matches!(w.add(&doc, &[0], &AtomicBool::new(true), &|_| {}), Err(Trouble::Stopped)));
    }

    #[test]
    fn pages_are_named_as_people_write_them() {
        let of = |s: &str| chosen(s, 9).map(|v| v.iter().map(|n| n + 1).collect::<Vec<_>>());
        assert_eq!(of("1-3, 5"), Some(vec![1, 2, 3, 5]));
        assert_eq!(of("8-"), Some(vec![8, 9]));
        assert_eq!(of("-2 7"), Some(vec![1, 2, 7]));
        // In the order asked for, and each once.
        assert_eq!(of("5,1,5"), Some(vec![5, 1]));
        assert_eq!(of("3 - 1"), Some(vec![3, 2, 1]));
        assert_eq!(of("١-٣، ٥"), Some(vec![1, 2, 3, 5]));
        assert_eq!(of("2–3"), Some(vec![2, 3]));
        for bad in ["", " , ", "0", "10", "1-10", "a", "1-2-3", "-", "1.5"] {
            assert_eq!(of(bad), None, "{bad}");
        }
    }
}
