//! Conservative classic-xref PDF page copier. Streams stay opaque.
use super::*;
use std::collections::{BTreeMap, HashSet};
use std::io::Seek;
type Dict = BTreeMap<Vec<u8>, Value>;
#[derive(Clone, Debug)]
enum Value {
    Atom(Vec<u8>),
    Ref(usize),
    Array(Vec<Value>),
    Dict(Dict),
}
impl Value {
    fn dict(&self) -> Result<&Dict> {
        if let Self::Dict(d) = self {
            Ok(d)
        } else {
            anyhow::bail!("Expected PDF dictionary")
        }
    }
    fn number(&self) -> Result<usize> {
        if let Self::Atom(a) = self {
            return Ok(std::str::from_utf8(a)?.parse()?);
        }
        anyhow::bail!("Expected integer")
    }
    fn id(&self) -> Result<usize> {
        if let Self::Ref(id) = self {
            Ok(*id)
        } else {
            anyhow::bail!("Expected object reference")
        }
    }
    fn is(&self, a: &[u8]) -> bool {
        matches!(self,Self::Atom(v) if v==a)
    }
}
fn key<'a>(d: &'a Dict, k: &[u8]) -> Result<&'a Value> {
    d.get(k)
        .with_context(|| format!("Missing PDF key {}", String::from_utf8_lossy(k)))
}
struct Lex<'a> {
    b: &'a [u8],
    i: usize,
}
impl<'a> Lex<'a> {
    fn skip(&mut self) {
        while let Some(&b) = self.b.get(self.i) {
            if b == b'%' {
                while self.i < self.b.len() && !matches!(self.b[self.i], 10 | 13) {
                    self.i += 1
                }
            } else if b.is_ascii_whitespace() || b == 0 {
                self.i += 1
            } else {
                break;
            }
        }
    }
    fn token(&mut self) -> Result<&'a [u8]> {
        self.skip();
        let start = self.i;
        let b = *self.b.get(start).context("Truncated PDF")?;
        self.i += 1;
        match b {
            b'(' | b'<' if b == b'(' || self.b.get(self.i) != Some(&b'<') => {
                let mut n = 1;
                while n > 0 {
                    let c = *self.b.get(self.i).context("Unclosed PDF string")?;
                    self.i += 1;
                    if b == b'<' {
                        if c == b'>' {
                            break;
                        }
                    } else {
                        match c {
                            b'\\' => self.i += 1,
                            b'(' => n += 1,
                            b')' => n -= 1,
                            _ => {}
                        }
                    }
                }
            }
            b'<' | b'>' => {
                ensure!(self.b.get(self.i) == Some(&b), "Invalid delimiter");
                self.i += 1
            }
            b'[' | b']' => {}
            _ => {
                while let Some(c) = self.b.get(self.i) {
                    if c.is_ascii_whitespace() || b"()<>[]{}/%\0".contains(c) {
                        break;
                    }
                    self.i += 1
                }
            }
        }
        Ok(&self.b[start..self.i])
    }
    fn num(&mut self) -> Result<usize> {
        Ok(std::str::from_utf8(self.token()?)?.parse()?)
    }
    fn expect(&mut self, x: &[u8]) -> Result<()> {
        ensure!(
            self.token()? == x,
            "Expected {}",
            String::from_utf8_lossy(x)
        );
        Ok(())
    }
    fn val(&mut self, depth: usize) -> Result<Value> {
        ensure!(depth <= 40, "PDF nesting limit");
        let t = self.token()?;
        match t {
            b"<<" => {
                let mut d = Dict::new();
                loop {
                    let k = self.token()?;
                    if k == b">>" {
                        break;
                    }
                    ensure!(
                        k.starts_with(b"/") && !k.contains(&b'#'),
                        "Unsupported PDF key"
                    );
                    let v = self.val(depth + 1)?;
                    ensure!(
                        d.insert(k.to_vec(), v).is_none(),
                        "Duplicate dictionary key"
                    )
                }
                Ok(Value::Dict(d))
            }
            b"[" => {
                let mut a = vec![];
                loop {
                    self.skip();
                    if self.b.get(self.i) == Some(&b']') {
                        self.i += 1;
                        break;
                    }
                    ensure!(a.len() < 100000, "PDF array too large");
                    a.push(self.val(depth + 1)?)
                }
                Ok(Value::Array(a))
            }
            b"]" | b">>" => anyhow::bail!("Unexpected PDF delimiter"),
            _ => {
                if t.iter().all(u8::is_ascii_digit) {
                    let after = self.i;
                    if let Ok(gen_num) = self.num()
                        && self.token().ok() == Some(b"R")
                    {
                        ensure!(gen_num == 0, "Nonzero generation unsupported");
                        return Ok(Value::Ref(std::str::from_utf8(t)?.parse()?));
                    }
                    self.i = after
                }
                Ok(Value::Atom(t.to_vec()))
            }
        }
    }
}
struct Object {
    value: Value,
    stream: Option<std::ops::Range<usize>>,
}
struct Doc {
    data: Vec<u8>,
    objects: BTreeMap<usize, Object>,
    pages: Vec<Dict>,
}
impl Doc {
    fn open(p: &Path, s: &Stop) -> Result<Self> {
        let mut data = vec![];
        let mut f = File::open(p)?;
        ensure!(f.metadata()?.len() <= 64 << 20, "PDF exceeds 64 MiB");
        let mut buf = [0u8; 65536];
        loop {
            check(s)?;
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            data.extend_from_slice(&buf[..n]);
            ensure!(data.len() <= 64 << 20, "PDF too large")
        }
        Self::parse(data, s)
    }
    fn parse(data: Vec<u8>, s: &Stop) -> Result<Self> {
        ensure!(data.starts_with(b"%PDF-"), "Invalid PDF signature");
        let mut lex = Lex {
            b: &data,
            i: data
                .windows(9)
                .rposition(|x| x == b"startxref")
                .context("Missing startxref")?
                + 9,
        };
        lex.i = lex.num()?;
        lex.expect(b"xref")
            .context("Only classic xref tables are supported")?;
        let mut offsets = BTreeMap::new();
        loop {
            check(s)?;
            let t = lex.token()?;
            if t == b"trailer" {
                break;
            }
            let base: usize = std::str::from_utf8(t)?.parse()?;
            let n = lex.num()?;
            ensure!(
                base <= 1_000_000 && n <= 50000,
                "Excessive PDF object count"
            );
            for id in base..base + n {
                let off = lex.num()?;
                let generation = lex.num()?;
                if lex.token()? == b"n" {
                    ensure!(
                        generation == 0 && off < data.len() && offsets.insert(id, off).is_none(),
                        "Invalid or updated PDF object"
                    )
                }
            }
        }
        let trailer = lex.val(0)?;
        let dict = trailer.dict()?;
        for k in ["Encrypt", "Prev", "XRefStm"] {
            ensure!(
                !dict.contains_key(format!("/{k}").as_bytes()),
                "Encrypted, hybrid or incremental PDF unsupported"
            )
        }
        let root = key(dict, b"/Root")?.id()?;
        let mut objects = BTreeMap::new();
        for (&id, &off) in &offsets {
            check(s)?;
            lex.i = off;
            ensure!(lex.num()? == id, "Incorrect xref");
            lex.expect(b"0")?;
            lex.expect(b"obj")?;
            let value = lex.val(0)?;
            let stream = match lex.token()? {
                b"stream" => {
                    let length = key(value.dict()?, b"/Length")?;
                    let n = if let Value::Ref(r) = length {
                        let mut l = Lex {
                            b: &data,
                            i: *offsets.get(r).context("Missing length object")?,
                        };
                        l.num()?;
                        l.expect(b"0")?;
                        l.expect(b"obj")?;
                        l.num()?
                    } else {
                        length.number()?
                    };
                    if data.get(lex.i) == Some(&13) {
                        lex.i += 1
                    }
                    ensure!(data.get(lex.i) == Some(&10), "Expected stream newline");
                    lex.i += 1;
                    let start = lex.i;
                    ensure!(n <= data.len() - start, "Bad stream length");
                    lex.i += n;
                    lex.expect(b"endstream")?;
                    lex.expect(b"endobj")?;
                    Some(start..start + n)
                }
                b"endobj" => None,
                _ => anyhow::bail!("Malformed PDF object"),
            };
            objects.insert(id, Object { value, stream });
        }
        let tree = key(
            objects
                .get(&root)
                .context("Missing catalog")?
                .value
                .dict()?,
            b"/Pages",
        )?
        .id()?;
        let mut doc = Self {
            data,
            objects,
            pages: vec![],
        };
        doc.walk(tree, &Dict::new(), &mut HashSet::new(), 0, s)?;
        ensure!(!doc.pages.is_empty(), "No pages");
        Ok(doc)
    }
    fn walk(
        &mut self,
        id: usize,
        parent: &Dict,
        seen: &mut HashSet<usize>,
        depth: usize,
        s: &Stop,
    ) -> Result<()> {
        check(s)?;
        ensure!(
            depth < 40 && seen.insert(id) && seen.len() <= 10000,
            "Invalid or oversized page tree"
        );
        let d = self
            .objects
            .get(&id)
            .context("Page missing")?
            .value
            .dict()?;
        let mut inherited = parent.clone();
        for k in ["/MediaBox", "/Resources", "/CropBox", "/Rotate"] {
            if let Some(v) = d.get(k.as_bytes()) {
                inherited.insert(k.as_bytes().to_vec(), v.clone());
            }
        }
        if key(d, b"/Type")?.is(b"/Page") {
            for k in [
                "/Contents",
                "/TrimBox",
                "/BleedBox",
                "/ArtBox",
                "/UserUnit",
                "/Group",
            ] {
                if let Some(v) = d.get(k.as_bytes()) {
                    inherited.insert(k.as_bytes().to_vec(), v.clone());
                }
            }
            key(&inherited, b"/MediaBox")?;
            self.pages.push(inherited);
        } else {
            let Value::Array(kids) = key(d, b"/Kids")? else {
                anyhow::bail!("Expected page array")
            };
            let ids = kids.iter().map(Value::id).collect::<Result<Vec<_>>>()?;
            for child in ids {
                self.walk(child, &inherited, seen, depth + 1, s)?
            }
        }
        Ok(())
    }
}
struct Index {
    map: BTreeMap<(usize, usize), usize>,
    queue: Vec<(usize, usize)>,
    base: usize,
}
impl Index {
    fn emit(&mut self, w: &mut impl Write, doc: usize, v: &Value) -> Result<()> {
        match v {
            Value::Atom(a) => w.write_all(a)?,
            Value::Ref(id) => {
                let k = (doc, *id);
                let n = self.map.entry(k).or_insert_with(|| {
                    let n = self.base + self.queue.len();
                    self.queue.push(k);
                    n
                });
                write!(w, "{n} 0 R")?
            }
            Value::Array(a) => {
                write!(w, "[")?;
                for item in a {
                    self.emit(w, doc, item)?;
                    write!(w, " ")?
                }
                write!(w, "]")?
            }
            Value::Dict(d) => {
                write!(w, "<< ")?;
                self.entries(w, doc, d)?;
                write!(w, ">>")?
            }
        }
        Ok(())
    }
    fn entries(&mut self, w: &mut impl Write, doc: usize, d: &Dict) -> Result<()> {
        for (k, v) in d {
            if matches!(&k[..], b"/Metadata" | b"/PieceInfo" | b"/Info") {
                continue;
            }
            w.write_all(k)?;
            write!(w, " ")?;
            self.emit(w, doc, v)?;
            write!(w, " ")?
        }
        Ok(())
    }
}
fn write_doc(
    w: &mut (impl Write + Seek),
    docs: &[Doc],
    pages: &[(usize, usize)],
    angle: usize,
    s: &Stop,
) -> Result<()> {
    let mut ids = Index {
        map: BTreeMap::new(),
        queue: vec![],
        base: 3 + pages.len(),
    };
    let mut offsets = vec![];
    w.write_all(b"%PDF-1.7\n%\x80\x81\x82\x83\n")?;
    offsets.push(w.stream_position()?);
    w.write_all(b"1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n")?;
    offsets.push(w.stream_position()?);
    write!(w, "2 0 obj\n<< /Type /Pages /Count {} /Kids [", pages.len())?;
    for i in 3..ids.base {
        write!(w, " {i} 0 R")?
    }
    w.write_all(b" ] >>\nendobj\n")?;
    for (i, &(d, n)) in pages.iter().enumerate() {
        check(s)?;
        let mut page = docs[d].pages[n].clone();
        if angle != 0 {
            let rot = match page.get(&b"/Rotate"[..]) {
                None => 0,
                Some(Value::Atom(t)) => {
                    std::str::from_utf8(t)?.parse::<i64>()?.rem_euclid(360) as usize
                }
                _ => anyhow::bail!("Indirect rotation unsupported"),
            };
            page.insert(
                b"/Rotate".to_vec(),
                Value::Atom(((rot + angle) % 360).to_string().into_bytes()),
            );
        }
        offsets.push(w.stream_position()?);
        write!(w, "{} 0 obj\n<< /Type /Page /Parent 2 0 R ", 3 + i)?;
        ids.entries(w, d, &page)?;
        w.write_all(b">>\nendobj\n")?;
    }
    let mut i = 0;
    while let Some(&(d, old)) = ids.queue.get(i) {
        check(s)?;
        let obj = docs[d]
            .objects
            .get(&old)
            .context("Broken object reference")?;
        if let Value::Dict(dict) = &obj.value
            && let Some(t) = dict.get(&b"/Type"[..])
        {
            ensure!(
                ![&b"/Page"[..], b"/Pages", b"/Catalog", b"/Metadata"]
                    .iter()
                    .any(|a| t.is(a)),
                "Unsupported cross-page reference"
            )
        }
        offsets.push(w.stream_position()?);
        writeln!(w, "{} 0 obj", ids.base + i)?;
        ids.emit(w, d, &obj.value)?;
        if let Some(range) = &obj.stream {
            w.write_all(b"\nstream\n")?;
            for part in docs[d].data[range.clone()].chunks(65536) {
                check(s)?;
                w.write_all(part)?
            }
            w.write_all(b"\nendstream")?
        }
        w.write_all(b"\nendobj\n")?;
        i += 1;
    }
    let xref = w.stream_position()?;
    let n = offsets.len() + 1;
    write!(w, "xref\n0 {n}\n0000000000 65535 f \n")?;
    for pos in offsets {
        writeln!(w, "{pos:010} 00000 n ")?
    }
    writeln!(
        w,
        "trailer\n<< /Size {n} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
    )?;
    Ok(())
}
fn selection(arg: &str, count: usize) -> Result<Vec<(usize, usize)>> {
    let mut pages = vec![];
    for part in arg.split(',') {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let first = a.trim().parse::<usize>()?;
        let last = b.trim().parse::<usize>()?;
        ensure!(
            first > 0 && first <= last && last <= count,
            "Page outside 1–{count}"
        );
        for n in first..=last {
            ensure!(pages.len() < 10000, "Too many pages");
            pages.push((0, n - 1));
        }
    }
    Ok(pages)
}
pub fn run(files: &[PathBuf], a: &str, arg: &str, s: &Stop) -> Result<String> {
    let mut docs = vec![];
    let mut bytes = 0;
    for p in files {
        check(s)?;
        let doc = Doc::open(p, s).with_context(|| format!("Reading {}", p.display()))?;
        bytes += doc.data.len();
        ensure!(bytes <= 128 << 20, "Combined PDF input exceeds 128 MiB");
        docs.push(doc)
    }
    let p = &files[0];
    let count = docs[0].pages.len();
    let mut pages: Vec<_> = docs
        .iter()
        .enumerate()
        .flat_map(|(i, d)| (0..d.pages.len()).map(move |n| (i, n)))
        .collect();
    let mut angle = 0;
    match a {
        "Split" => {
            for n in 0..count {
                save(&sibling(p, &format!(".page-{}.pdf", n + 1)), s, |f| {
                    write_doc(f, &docs, &[(0, n)], 0, s)
                })?;
            }
            return Ok(format!("Split {} into {count} pages", p.display()));
        }
        "Reorder" | "Extract pages" => {
            pages = selection(arg, count)?;
            if a == "Reorder" {
                ensure!(
                    pages.len() == count && pages.iter().collect::<HashSet<_>>().len() == count,
                    "List every page once"
                )
            }
        }
        "Rotate" => {
            angle = arg.parse().context("Enter 90, 180 or 270")?;
            ensure!(matches!(angle, 90 | 180 | 270), "Use 90, 180 or 270")
        }
        _ => {}
    }
    save(
        &sibling(p, &format!(".{}.pdf", a.to_lowercase().replace(' ', "-"))),
        s,
        |f| write_doc(f, &docs, &pages, angle, s),
    )
}
#[test]
fn pdf_roundtrip() -> Result<()> {
    let s = &Stop::default();
    assert!(Doc::parse(b"broken".to_vec(), s).is_err());
    assert!(selection("0", 2).is_err());
    let mut page = Dict::new();
    page.insert(
        b"/MediaBox".to_vec(),
        Value::Atom(b"[0 0 200 300]".to_vec()),
    );
    page.insert(b"/Contents".to_vec(), Value::Ref(9));
    page.insert(b"/Metadata".to_vec(), Value::Atom(b"(private)".to_vec()));
    let mut objects = BTreeMap::new();
    objects.insert(
        9,
        Object {
            value: Value::Atom(b"<< /Length 3 >>".to_vec()),
            stream: Some(0..3),
        },
    );
    let doc = Doc {
        data: b"q Q".to_vec(),
        objects,
        pages: vec![page.clone(), page],
    };
    let mut out = std::io::Cursor::new(vec![]);
    write_doc(&mut out, &[doc], &selection("2,1", 2)?, 90, s)?;
    assert!(!out.get_ref().windows(7).any(|a| a == b"private"));
    let parsed = Doc::parse(out.into_inner(), s)?;
    assert_eq!(parsed.pages.len(), 2);
    assert_eq!(key(&parsed.pages[0], b"/Rotate")?.number()?, 90);
    Ok(())
}
