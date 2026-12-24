use super::*;
use quick_xml::{
    Reader,
    escape::{escape, unescape},
    events::Event,
};
use serde_json::Value;
use std::io::{BufReader, BufWriter};
use zip::{ZipArchive, ZipWriter, write::SimpleFileOptions};
type Row = Vec<String>;
fn csv(r: impl Read, sep: u8, s: &Stop, mut row: impl FnMut(Row) -> Result<()>) -> Result<()> {
    let mut fields = vec![];
    let mut cell = vec![];
    let mut quoted = false;
    let mut closed = false;
    let mut cr = false;
    let mut size = 0;
    for byte in BufReader::new(r).bytes() {
        let b = byte?;
        size += 1;
        if size % 4096 == 0 {
            check(s)?
        }
        ensure!(size <= 16 << 20 && fields.len() < 16384, "Oversized row");
        if cr && b == 10 {
            cr = false;
            continue;
        }
        cr = false;
        if quoted {
            if b == 34 {
                quoted = false;
                closed = true
            } else {
                cell.push(b)
            }
        } else if b == sep || b == 10 || b == 13 {
            fields.push(String::from_utf8(std::mem::take(&mut cell))?);
            closed = false;
            if b != sep {
                check(s)?;
                row(std::mem::take(&mut fields))?;
                size = 0;
                cr = b == 13
            }
        } else if b == 34 {
            ensure!(closed || cell.is_empty(), "Stray quote in field");
            if closed {
                cell.push(34)
            }
            quoted = true;
            closed = false
        } else {
            ensure!(!closed, "Text after closing quote");
            cell.push(b)
        }
    }
    ensure!(!quoted, "Unclosed quote");
    if closed || !cell.is_empty() || !fields.is_empty() {
        fields.push(String::from_utf8(cell)?);
        row(fields)?
    }
    Ok(())
}
fn line(w: &mut impl Write, row: Row, sep: char) -> Result<()> {
    for (i, x) in row.iter().enumerate() {
        if i > 0 {
            write!(w, "{sep}")?
        }
        if x.contains([sep, '\n', '\r', '"']) {
            write!(w, "\"{}\"", x.replace('"', "\"\""))?
        } else {
            w.write_all(x.as_bytes())?
        }
    }
    w.write_all(b"\r\n")?;
    Ok(())
}
fn to_json(r: impl Read, w: &mut impl Write, s: &Stop) -> Result<()> {
    let mut header = Row::new();
    let mut first = true;
    write!(w, "[")?;
    csv(r, b',', s, |fields| {
        if header.is_empty() {
            ensure!(
                fields
                    .iter()
                    .collect::<std::collections::HashSet<_>>()
                    .len()
                    == fields.len(),
                "Duplicate header"
            );
            header = fields;
            return Ok(());
        }
        ensure!(
            fields.len() == header.len(),
            "Row width differs from header"
        );
        if !first {
            write!(w, ",")?
        }
        first = false;
        write!(w, "{{")?;
        for (i, (k, v)) in header.iter().zip(fields).enumerate() {
            if i > 0 {
                write!(w, ",")?
            }
            serde_json::to_writer(&mut *w, k)?;
            write!(w, ":")?;
            serde_json::to_writer(&mut *w, &v)?
        }
        write!(w, "}}")?;
        Ok(())
    })?;
    write!(w, "]")?;
    Ok(())
}
fn from_json(r: impl Read, w: &mut impl Write, s: &Stop) -> Result<()> {
    let mut data = vec![];
    r.take((32 << 20) + 1).read_to_end(&mut data)?;
    ensure!(data.len() <= 32 << 20, "JSON table exceeds 32 MiB");
    let rows: Vec<Value> = serde_json::from_slice(&data)?;
    let header: Row = rows
        .first()
        .and_then(Value::as_object)
        .context("Expected an array of records")?
        .keys()
        .cloned()
        .collect();
    line(w, header.clone(), ',')?;
    for v in rows {
        check(s)?;
        let record = v.as_object().context("Expected object")?;
        ensure!(record.len() == header.len(), "Different columns");
        let mut row = vec![];
        for k in &header {
            let x = record.get(k).context("Missing column")?;
            row.push(match x {
                Value::Null => String::new(),
                Value::String(x) => x.clone(),
                Value::Bool(_) | Value::Number(_) => x.to_string(),
                _ => anyhow::bail!("Nested record"),
            })
        }
        line(w, row, ',')?
    }
    Ok(())
}
fn column(mut i: usize) -> String {
    let mut out = String::new();
    while i > 0 {
        i -= 1;
        out.insert(0, (b'A' + (i % 26) as u8) as char);
        i /= 26
    }
    out
}
fn workbook(r: impl Read, w: impl Write + std::io::Seek, s: &Stop) -> Result<()> {
    let mut z = ZipWriter::new(w);
    let opt = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in [
        (
            "[Content_Types].xml",
            r#"<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
        ),
        (
            "_rels/.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        ),
        (
            "xl/workbook.xml",
            r#"<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Data" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        ),
        (
            "xl/_rels/workbook.xml.rels",
            r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#,
        ),
    ] {
        z.start_file(name, opt)?;
        z.write_all(data.as_bytes())?
    }
    z.start_file("xl/worksheets/sheet1.xml", opt)?;
    write!(
        z,
        r#"<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#
    )?;
    let mut n = 0;
    csv(r, b',', s, |row| {
        n += 1;
        ensure!(n <= 1048576, "Too many Excel rows");
        write!(z, "<row r=\"{n}\">")?;
        for (i, v) in row.iter().enumerate() {
            ensure!(
                v.encode_utf16().count() <= 32767
                    && !v.chars().any(|c| c < ' ' && !"\n\r\t".contains(c)),
                "Invalid Excel cell"
            );
            write!(
                z,
                r#"<c r="{}{n}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                column(i + 1),
                escape(v.as_str()).replace('\r', "&#13;")
            )?
        }
        write!(z, "</row>")?;
        Ok(())
    })?;
    write!(z, "</sheetData></worksheet>")?;
    z.finish()?;
    Ok(())
}
fn sheet<R: Read + std::io::Seek>(r: R, w: &mut impl Write, s: &Stop) -> Result<()> {
    let mut z = ZipArchive::new(r)?;
    ensure!(z.len() < 10000, "Too many workbook parts");
    let mut strings = Row::new();
    for shared in [true, false] {
        let name = if shared {
            "xl/sharedStrings.xml"
        } else {
            "xl/worksheets/sheet1.xml"
        };
        if shared && !z.file_names_raw().any(|n| n == name.as_bytes()) {
            continue;
        }
        let part = z.by_name(name)?;
        let mut xml = String::new();
        part.take((32 << 20) + 1).read_to_string(&mut xml)?;
        ensure!(xml.len() <= 32 << 20, "Worksheet exceeds 32 MiB");
        let mut reader = Reader::from_str(&xml);
        reader.config_mut().expand_empty_elements = true;
        let mut row = vec![];
        let mut text = String::new();
        let mut lookup = false;
        let mut depth = 0;
        let mut rows = 0;
        let mut bytes = 0usize;
        loop {
            check(s)?;
            match reader.read_event()? {
                Event::Start(e) => {
                    depth += 1;
                    ensure!(depth < 100, "XML too deep");
                    match e.local_name().as_ref() {
                        "si" => text.clear(),
                        "c" => {
                            text.clear();
                            lookup = false;
                            for attr in e.attributes() {
                                let a = attr?;
                                if a.key.as_ref() == "t" {
                                    lookup = a.value.as_ref() == "s"
                                }
                                if a.key.as_ref() == "r" {
                                    let mut col = 0;
                                    for &c in a
                                        .value
                                        .as_bytes()
                                        .iter()
                                        .take_while(|c| c.is_ascii_uppercase())
                                    {
                                        col = col * 26 + (c - b'A' + 1) as usize;
                                        ensure!(col <= 16384, "Bad column")
                                    }
                                    ensure!(col > row.len(), "Invalid cell reference");
                                    row.resize(col - 1, String::new());
                                }
                            }
                        }
                        "t" | "v" => {
                            let raw = reader.read_text(e.name())?;
                            text.push_str(&unescape(&raw)?);
                            depth -= 1
                        }
                        _ => {}
                    }
                }
                Event::End(e) => {
                    depth -= 1;
                    match e.local_name().as_ref() {
                        "si" => strings.push(std::mem::take(&mut text)),
                        "c" => {
                            if lookup {
                                text = strings
                                    .get(text.parse::<usize>()?)
                                    .context("Invalid shared string")?
                                    .clone()
                            }
                            bytes += text.len() + row.len().min(1);
                            ensure!(
                                bytes <= 128 << 20 && row.len() < 16384,
                                "Expanded sheet too large"
                            );
                            row.push(std::mem::take(&mut text))
                        }
                        "row" => {
                            rows += 1;
                            bytes += row.len();
                            ensure!(bytes <= 128 << 20, "Expanded sheet too large");
                            line(w, std::mem::take(&mut row), ',')?
                        }
                        _ => {}
                    }
                }
                Event::DocType(_) => anyhow::bail!("XML DTD rejected"),
                Event::Eof => break,
                _ => {}
            }
        }
        ensure!(depth == 0 && (shared || rows > 0), "Invalid or empty sheet");
    }
    Ok(())
}
pub fn run(files: &[PathBuf], a: &str, _: &str, s: &Stop) -> Result<String> {
    let p = &files[0];
    let mut r = BufReader::new(File::open(p)?);
    use std::io::BufRead;
    if r.fill_buf()?.starts_with(&[239, 187, 191]) {
        r.consume(3)
    }
    let ext = a.split_whitespace().last().unwrap().to_lowercase();
    save(&sibling(p, &format!(".{ext}")), s, |f| {
        if a == "CSV → XLSX" {
            return workbook(r, f, s);
        }
        let mut w = BufWriter::new(f);
        match a {
            "CSV → JSON" => to_json(r, &mut w, s)?,
            "JSON → CSV" => from_json(r, &mut w, s)?,
            "XLSX → CSV" => sheet(r, &mut w, s)?,
            _ => {
                let (from, to) = if a == "CSV → TSV" {
                    (b',', '\t')
                } else {
                    (b'\t', ',')
                };
                csv(r, from, s, |row| line(&mut w, row, to))?
            }
        }
        w.flush()?;
        Ok(())
    })
}
#[test]
fn table_roundtrip() -> Result<()> {
    let data = "code,title\r\n0012,\"a & <b>, \"\"z\"\"\nnext\"\r\n".as_bytes();
    let s = &Stop::default();
    let mut book = std::io::Cursor::new(vec![]);
    workbook(data, &mut book, s)?;
    let mut out = vec![];
    sheet(book, &mut out, s)?;
    assert_eq!(data, out);
    let mut json = vec![];
    to_json(data, &mut json, s)?;
    out.clear();
    from_json(&json[..], &mut out, s)?;
    assert_eq!(data, out);
    assert!(csv(&b"\"bad"[..], b',', s, |_| Ok(())).is_err());
    Ok(())
}
