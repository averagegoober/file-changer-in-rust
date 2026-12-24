use super::*;
use std::sync::Mutex;
type Plan = Vec<(PathBuf, PathBuf, String)>;
static PREVIEW: Mutex<Plan> = Mutex::new(vec![]);
static UNDO: Mutex<Plan> = Mutex::new(vec![]);
fn plan(files: &[PathBuf], arg: &str, s: &Stop) -> Result<Plan> {
    let pattern = if arg.is_empty() {
        "{name}-{n}.{ext}"
    } else {
        arg
    };
    let mut seen = std::collections::HashSet::new();
    let mut result = vec![];
    for (i, p) in files.iter().enumerate() {
        check(s)?;
        ensure!(
            p.symlink_metadata()?.is_file(),
            "Expected regular file {}",
            p.display()
        );
        let stem = p
            .file_stem()
            .and_then(|v| v.to_str())
            .context("Expected UTF-8 name")?;
        let ext = p.extension().and_then(|v| v.to_str()).unwrap_or("");
        let name = pattern
            .replace("{n}", &format!("{:03}", i + 1))
            .replace("{ext}", ext)
            .replace("{name}", stem);
        let name = if ext.is_empty() && pattern.ends_with(".{ext}") {
            name.strip_suffix('.').unwrap_or(&name)
        } else {
            &name
        };
        ensure!(archives::safe_component(name), "Invalid output name {name}");
        let dest = p.with_file_name(name);
        ensure!(
            !dest.try_exists()? && seen.insert(dest.to_string_lossy().to_lowercase()),
            "Collision at {}",
            dest.display()
        );
        result.push((p.clone(), dest, integrity::hash(p, true, s)?));
    }
    Ok(result)
}
fn describe(plan: &Plan) -> String {
    plan.iter()
        .map(|(a, b, _)| format!("{} → {}\n", a.display(), b.display()))
        .collect()
}
pub fn run(files: &[PathBuf], a: &str, arg: &str, s: &Stop) -> Result<String> {
    let undo = a == "Undo rename";
    let mut history = UNDO.lock().unwrap_or_else(|e| e.into_inner());
    let mut preview = PREVIEW.lock().unwrap_or_else(|e| e.into_inner());
    if a == "Preview" {
        preview.clear();
        *preview = plan(files, arg, s)?;
        return Ok(describe(&preview));
    }
    if a == "Preview undo" {
        ensure!(!history.is_empty(), "No rename to undo");
        *preview = history.clone();
        return Ok(describe(&preview));
    }
    let jobs = if undo {
        history.clone()
    } else {
        plan(files, arg, s)?
    };
    ensure!(
        !jobs.is_empty() && *preview == jobs,
        "Run preview for this exact operation first"
    );
    preview.clear();
    for (p, d, h) in &jobs {
        ensure!(
            !d.try_exists()?
                && p.symlink_metadata()?.is_file()
                && integrity::hash(p, true, s)? == *h,
            "File changed or destination occupied: {}",
            p.display()
        )
    }
    check(s)?;

    for (done, (p, d, _)) in jobs.iter().enumerate() {
        if let Err(e) = check(s).and_then(|_| Ok(publish(p, d)?)) {
            let mut failed = vec![];
            for (src, dst, _) in jobs[..done].iter().rev() {
                if publish(dst, src).is_err() {
                    failed.push(dst.display().to_string())
                }
            }
            anyhow::bail!("{e}. Rollback failures: {failed:?}")
        }
    }
    history.clear();
    if !undo {
        history.extend(
            jobs.iter()
                .map(|(a, b, h)| (b.clone(), a.clone(), h.clone())),
        )
    }
    Ok(describe(&jobs))
}
#[test]
fn rename_undo() -> Result<()> {
    let p = std::env::temp_dir().join(format!("changer-test-{}.txt", std::process::id()));
    fs::write(&p, b"x")?;
    let files = std::slice::from_ref(&p);
    let s = &Stop::default();
    assert!(plan(files, "{name}.{ext}", s).is_err());
    assert!(plan(files, "../bad", s).is_err());
    for action in ["Preview", "Apply rename", "Preview undo", "Undo rename"] {
        run(files, action, "", s)?;
    }
    assert_eq!(fs::read(&p)?, b"x");
    fs::remove_file(p)?;
    Ok(())
}
