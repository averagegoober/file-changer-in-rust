use super::*;
use std::io::{BufReader, BufWriter, Bytes};
struct Parser<'a, R: Read, W> {
    input: std::iter::Peekable<Bytes<BufReader<R>>>,
    out: W,
    pretty: bool,
    pos: usize,
    s: &'a Stop,
}
impl<R: Read, W: Write> Parser<'_, R, W> {
    fn peek(&mut self) -> Result<Option<u8>> {
        match self.input.peek() {
            Some(Ok(b)) => Ok(Some(*b)),
            None => Ok(None),
            Some(Err(e)) => anyhow::bail!("{e}"),
        }
    }
    fn byte(&mut self) -> Result<u8> {
        self.pos += 1;
        if self.pos.is_multiple_of(8192) {
            check(self.s)?
        }
        Ok(self.input.next().context("Unexpected end of JSON")??)
    }
    fn skip(&mut self) -> Result<Option<u8>> {
        while matches!(self.peek()?, Some(b' ' | b'\n' | b'\t' | b'\r')) {
            self.byte()?;
        }
        self.peek()
    }
    fn emit(&mut self, c: u8) -> Result<()> {
        ensure!(self.byte()? == c, "Expected '{}'", c as char);
        self.out.write_all(&[c])?;
        Ok(())
    }
    fn line(&mut self, d: usize) -> Result<()> {
        if self.pretty {
            write!(self.out, "\n{:width$}", "", width = d * 2)?
        }
        Ok(())
    }
    fn token(&mut self, string: bool) -> Result<()> {
        let mut t = vec![];
        if string {
            ensure!(self.byte()? == b'"', "Expected a quoted key");
            t.push(b'"');
            loop {
                let b = self.byte()?;
                t.push(b);
                if b == b'"' {
                    break;
                }
                if b == b'\\' {
                    t.push(self.byte()?)
                }
                ensure!(t.len() < 32 << 20, "String exceeds 32 MiB")
            }
            serde_json::from_slice::<String>(&t)?;
        } else {
            while let Some(b) = self.peek()? {
                if b" \t\n\r,]}".contains(&b) {
                    break;
                }
                t.push(self.byte()?);
                ensure!(t.len() < 1 << 20, "Number too long")
            }
            if !matches!(&t[..], b"true" | b"false" | b"null") {
                ensure!(
                    t.first().is_some_and(|b| b.is_ascii_digit() || *b == b'-'),
                    "Expected a JSON value"
                );
                serde_json::from_slice::<serde_json::Number>(&t)?;
            }
        }
        self.out.write_all(&t)?;
        Ok(())
    }
    fn value(&mut self, d: usize) -> Result<()> {
        ensure!(d <= 100, "JSON exceeds 100 nested levels");
        let b = self.skip()?.context("Missing value")?;
        if !matches!(b, b'[' | b'{') {
            return self.token(b == b'"');
        }
        let end = if b == b'[' { b']' } else { b'}' };
        self.emit(b)?;
        if self.skip()? != Some(end) {
            loop {
                self.line(d + 1)?;
                if b == b'{' {
                    self.skip()?;
                    self.token(true)?;
                    self.skip()?;
                    self.emit(b':')?;
                    if self.pretty {
                        self.out.write_all(b" ")?
                    }
                }
                self.value(d + 1)?;
                if self.skip()? == Some(end) {
                    break;
                }
                self.emit(b',')?;
            }
            self.line(d)?;
        }
        self.emit(end)
    }
}
fn format(r: impl Read, w: impl Write, pretty: bool, s: &Stop) -> Result<()> {
    let mut p = Parser {
        input: BufReader::new(r).bytes().peekable(),
        out: BufWriter::new(w),
        pretty,
        pos: 0,
        s,
    };
    p.value(0).with_context(|| format!("Near byte {}", p.pos))?;
    ensure!(p.skip()?.is_none(), "Trailing data at byte {}", p.pos);
    p.out.flush()?;
    Ok(())
}
pub fn run(files: &[PathBuf], a: &str, _: &str, s: &Stop) -> Result<String> {
    let p = &files[0];
    let r = File::open(p)?;
    if a == "Validate" {
        format(r, std::io::sink(), false, s)?;
        return Ok(format!("Valid JSON · {}", p.display()));
    }
    save(
        &sibling(
            p,
            if a == "Prettify" {
                ".pretty.json"
            } else {
                ".min.json"
            },
        ),
        s,
        |f| format(r, f, a == "Prettify", s),
    )
}
#[test]
fn syntax() {
    let s = &Stop::default();
    for bad in ["[1,]", "01", "{}[]", "[", "{\"x\":NaN}", "\"bad\\q\"", "1e"] {
        assert!(format(bad.as_bytes(), vec![], false, s).is_err(), "{bad}")
    }
    let input = br#"{"z":123456789012345678901234567890,"a":" a b ","z":1E+007}"#;
    let mut pretty = vec![];
    format(&input[..], &mut pretty, true, s).unwrap();
    let mut out = vec![];
    format(&pretty[..], &mut out, false, s).unwrap();
    assert_eq!(out, input);
}
