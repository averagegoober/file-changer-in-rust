use super::*;
use std::collections::{BTreeMap, HashSet};
type Matches = Vec<(String, Vec<PathBuf>)>;
static REVIEW: std::sync::Mutex<Matches> = std::sync::Mutex::new(vec![]);
fn groups(files: &[PathBuf], s: &Stop) -> Result<(Matches, String)> {
    let mut seen = HashSet::new();
    let mut sizes = BTreeMap::new();
    let mut log = String::new();
    for p in files {
        check(s)?;
        match (p.symlink_metadata(), p.canonicalize()) {
            (Ok(m), Ok(real)) if m.is_file() => {
                let key = if cfg!(windows) {
                    real.to_string_lossy().to_lowercase()
                } else {
                    real.to_string_lossy().into_owned()
                };
                if seen.insert(key) {
                    sizes
                        .entry(m.len())
                        .or_insert_with(Vec::new)
                        .push(p.clone());
                }
            }
            _ => log.push_str(&format!(
                "Skipped unavailable file or link: {}\n",
                p.display()
            )),
        }
    }
    let mut result = vec![];
    for (size, paths) in sizes {
        if paths.len() < 2 {
            continue;
        }
        let mut by_hash = BTreeMap::new();
        for p in paths {
            check(s)?;
            match integrity::hash(&p, true, s) {
                Ok(h) => by_hash.entry(h).or_insert_with(Vec::new).push(p),
                Err(e) => log.push_str(&format!("Skipped {}: {e}\n", p.display())),
            }
        }
        for (h, g) in by_hash {
            if g.len() < 2 {
                continue;
            }
            log.push_str(&format!("{size} bytes · Keep {}\n", g[0].display()));
            for p in &g[1..] {
                log.push_str(&format!("    Recycle {}\n", p.display()))
            }
            result.push((h, g));
        }
    }
    check(s)?;
    if result.is_empty() {
        log.push_str("No duplicates found")
    }
    Ok((result, log))
}
#[cfg(windows)]
fn recycle(p: &Path) -> Result<()> {
    use windows::{
        Win32::{System::Com::*, UI::Shell::*},
        core::HSTRING,
    };
    struct Apartment;
    impl Drop for Apartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() }
        }
    }
    // Worker owns the COM apartment. Shell interfaces drop before CoUninitialize.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let _guard = Apartment;
        let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)?;
        let path = std::path::absolute(p)?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None)?;
        op.SetOperationFlags(
            FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOFX_EARLYFAILURE | FOF_NOERRORUI,
        )?;
        op.DeleteItem(&item, None)?;
        op.PerformOperations()?;
        ensure!(
            !op.GetAnyOperationsAborted()?.as_bool() && !p.try_exists()?,
            "Recycle Bin operation aborted"
        );
    }
    Ok(())
}
#[cfg(not(windows))]
fn recycle(_: &Path) -> Result<()> {
    anyhow::bail!("Recycle Bin available on Windows only")
}
pub fn run(files: &[PathBuf], a: &str, _: &str, s: &Stop) -> Result<String> {
    let (matched, log) = groups(files, s)?;
    let mut review = REVIEW.lock().unwrap_or_else(|e| e.into_inner());
    if a == "Preview" {
        *review = matched;
        return Ok(log);
    }
    ensure!(
        !matched.is_empty() && matched == *review,
        "Preview these files again before recycling"
    );
    review.clear();
    let mut report = String::new();
    for (h, g) in matched {
        for p in &g[1..] {
            let attempt = || -> Result<()> {
                for file in [&g[0], p] {
                    check(s)?;
                    ensure!(
                        file.symlink_metadata()?.is_file() && integrity::hash(file, true, s)? == h,
                        "File changed"
                    )
                }
                check(s)?;
                recycle(p)
            };
            match attempt() {
                Ok(()) => report.push_str(&format!("Recycled {}\n", p.display())),
                Err(e) => report.push_str(&format!("Skipped {}: {e}\n", p.display())),
            }
            if check(s).is_err() {
                return Ok(report);
            }
        }
    }
    Ok(report)
}
#[test]
fn discovery() -> Result<()> {
    let p = std::env::temp_dir().join(format!("changer-dup-{}", std::process::id()));
    let q = sibling(&p, "2");
    let r = sibling(&p, "3");
    fs::write(&p, "abc")?;
    fs::write(&q, "xyz")?;
    fs::write(&r, "abc")?;
    let (m, _) = groups(
        &[
            p.clone(),
            p.clone(),
            q.clone(),
            r.clone(),
            sibling(&r, "missing"),
        ],
        &Stop::default(),
    )?;
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].1, [p.clone(), r.clone()]);
    for f in [p, q, r] {
        fs::remove_file(f)?
    }
    Ok(())
}
