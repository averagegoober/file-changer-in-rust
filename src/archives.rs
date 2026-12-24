use super::*;
use std::collections::HashSet;
use zip::{CompressionMethod, ZipArchive, ZipWriter, write::SimpleFileOptions};
const LIMIT: u64 = 1024 * 1024 * 1024;
pub fn safe_component(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    !name.is_empty()
        && !name.ends_with([' ', '.'])
        && !name.contains(['\\', '/', ':', '*', '?', '<', '>', '|', '"'])
        && !name.chars().any(char::is_control)
        && !matches!(&*stem, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        && !["COM", "LPT"].iter().any(|p| {
            stem.strip_prefix(p)
                .is_some_and(|x| x.chars().count() == 1 && "0123456789¹²³".contains(x))
        })
}
fn safe(name: &str) -> bool {
    let n = name.strip_suffix('/').unwrap_or(name);
    n.len() <= 1024 && n.split('/').count() <= 64 && n.split('/').all(safe_component)
}
fn copy(mut r: impl Read, mut w: impl Write, max: u64, s: &Stop) -> Result<u64> {
    let mut b = [0; 65536];
    let mut total = 0;
    loop {
        check(s)?;
        let n = r.read(&mut b)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        ensure!(total <= max, "Expanded data exceeds declared limit");
        w.write_all(&b[..n])?
    }
    Ok(total)
}
fn create(files: &[PathBuf], s: &Stop) -> Result<String> {
    ensure!(files.len() <= 10000, "Too many entries");
    save(&sibling(&files[0], ".zip"), s, |f| {
        let mut z = ZipWriter::new(f);
        let mut seen = HashSet::new();
        let mut budget = LIMIT;
        for p in files {
            let n = p
                .file_name()
                .and_then(|x| x.to_str())
                .context("Expected UTF-8 filename")?;
            ensure!(
                safe_component(n) && seen.insert(n.to_lowercase()),
                "Unsafe or duplicate name {n}"
            );
            let mut input = File::open(p).with_context(|| p.display().to_string())?;
            ensure!(input.metadata()?.is_file(), "Expected regular files");
            z.start_file(
                n,
                SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
            )?;
            budget -= copy(&mut input, &mut z, budget, s)?;
        }
        z.finish()?;
        Ok(())
    })
}
struct Cleanup {
    files: Vec<PathBuf>,
    dirs: Vec<PathBuf>,
}
impl Drop for Cleanup {
    fn drop(&mut self) {
        for p in &self.files {
            let _ = fs::remove_file(p);
        }
        for p in self.dirs.iter().rev() {
            let _ = fs::remove_dir(p);
        }
    }
}
fn extract(p: &Path, s: &Stop) -> Result<String> {
    let file = File::open(p)?;
    ensure!(
        file.metadata()?.len() <= LIMIT + (32 << 20),
        "Archive too large"
    );
    let mut z = ZipArchive::new(std::io::BufReader::new(file))?;
    ensure!(z.len() <= 10000, "More than 10,000 entries");
    let out = sibling(p, ".unpacked");
    let mut budget = LIMIT;
    let mut seen = HashSet::new();
    for i in 0..z.len() {
        check(s)?;
        let e = z.by_index(i)?;
        let n = e.name()?;
        ensure!(
            !e.is_symlink()
                && e.enclosed_name().is_some()
                && safe(&n)
                && seen.insert(n.trim_end_matches('/').to_lowercase()),
            "Unsafe or duplicate ZIP entry {n}"
        );
        ensure!(
            e.size() <= budget
                && e.size()
                    <= e.compressed_size()
                        .saturating_mul(200)
                        .saturating_add(65536),
            "Potential ZIP bomb: {n}"
        );
        budget -= e.size();
    }
    fs::create_dir(&out).context("Cannot create a new extraction folder")?;
    let mut guard = Cleanup {
        files: vec![],
        dirs: vec![out.clone()],
    };
    let mut dirs = HashSet::new();
    for i in 0..z.len() {
        check(s)?;
        let mut e = z.by_index(i)?;
        let name = e.name()?.into_owned();
        ensure!(safe(&name), "Unsafe path");
        let mut path = out.clone();
        let mut parts = name.trim_end_matches('/').split('/').peekable();
        while let Some(part) = parts.next() {
            path.push(part);
            if parts.peek().is_some() || e.is_dir() {
                if dirs.insert(path.clone()) {
                    fs::create_dir(&path)?;
                    guard.dirs.push(path.clone())
                }
                ensure!(
                    !path.symlink_metadata()?.file_type().is_symlink(),
                    "Unexpected link"
                );
            } else {
                let f = File::create_new(&path)?;
                guard.files.push(path.clone());
                let size = e.size();
                ensure!(copy(&mut e, f, size, s)? == size, "Truncated ZIP entry")
            }
        }
    }
    guard.files.clear();
    guard.dirs.clear();
    Ok(format!("Extracted to {}", out.display()))
}
pub fn run(files: &[PathBuf], a: &str, _: &str, s: &Stop) -> Result<String> {
    if a == "Create ZIP" {
        create(files, s)
    } else {
        extract(&files[0], s)
    }
}
#[test]
fn paths() {
    for p in [
        "../foo",
        "a/../b",
        "/root",
        "C:/file",
        "dir\\file",
        "NUL.txt",
        "a:b",
        "a//b",
        "com1",
        ".. /x",
    ] {
        assert!(!safe(p), "{p}")
    }
    assert!(safe("folder/file.txt"));
    assert!(copy(&b"1234"[..], vec![], 3, &Stop::default()).is_err());
}
#[test]
fn roundtrip() -> Result<()> {
    let s = &Stop::default();
    let p = std::env::temp_dir().join(format!("changerzip{}", std::process::id()));
    fs::write(&p, b"hello")?;
    assert!(extract(&p, s).is_err());
    create(std::slice::from_ref(&p), s)?;
    let z = sibling(&p, ".zip");
    extract(&z, s)?;
    let dir = sibling(&z, ".unpacked");
    let out = dir.join(p.file_name().unwrap());
    assert_eq!(fs::read(&out)?, b"hello");
    fs::remove_file(out)?;
    fs::remove_dir(dir)?;
    fs::remove_file(z)?;
    fs::remove_file(p)?;
    Ok(())
}
