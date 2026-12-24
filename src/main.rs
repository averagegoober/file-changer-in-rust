#![cfg_attr(windows, windows_subsystem = "windows")]
use anyhow::{Context, Result, ensure};
use eframe::egui::{self, Color32, RichText};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
};
type Stop = AtomicBool;
fn check(s: &Stop) -> Result<()> {
    ensure!(!s.load(Ordering::Relaxed), "Cancelled");
    Ok(())
}
fn sibling(p: &Path, suffix: &str) -> PathBuf {
    let mut n = p.file_name().unwrap_or_default().to_owned();
    n.push(suffix);
    p.with_file_name(n)
}
struct Partial(PathBuf, bool);
impl Drop for Partial {
    fn drop(&mut self) {
        if self.1 {
            let _ = fs::remove_file(&self.0);
        }
    }
}
fn save(p: &Path, s: &Stop, f: impl FnOnce(&mut File) -> Result<()>) -> Result<String> {
    check(s)?;
    let tmp = sibling(p, &format!(".{}.part", std::process::id()));
    let file = File::create_new(&tmp).context("Cannot create temporary output")?;
    let mut guard = Partial(tmp, true);
    let mut file = file;
    f(&mut file)?;
    file.flush()?;
    drop(file);
    check(s)?;
    publish(&guard.0, p).with_context(|| {
        format!(
            "Cannot create {} (destination may already exist)",
            p.display()
        )
    })?;
    guard.1 = false;
    Ok(format!("Saved {}", p.display()))
}
#[cfg(windows)]
fn pick() -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let mut b = vec![0u16; 65536];
    let mut d = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as _,
        lpstrFile: b.as_mut_ptr(),
        nMaxFile: b.len() as _,
        Flags: OFN_ALLOWMULTISELECT | OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
        ..Default::default()
    };
    // Buffer stays allocated through the synchronous Windows call.
    if unsafe { GetOpenFileNameW(&mut d) } == 0 {
        return vec![];
    }
    let mut paths = b
        .split(|v| *v == 0)
        .take_while(|v| !v.is_empty())
        .map(|v| PathBuf::from(std::ffi::OsString::from_wide(v)));
    let Some(dir) = paths.next() else {
        return vec![];
    };
    let mut files: Vec<_> = paths.map(|p| dir.join(p)).collect();
    if files.is_empty() {
        files.push(dir)
    }
    files
}
struct Tool {
    title: &'static str,
    actions: &'static [&'static str],
    hint: &'static str,
    group: bool,
    run: fn(&[PathBuf], &str, &str, &Stop) -> Result<String>,
}
const TOOLS: &[Tool] = &[
    Tool {
        title: "Integrity",
        actions: &[
            "Create SHA-256",
            "Verify SHA-256",
            "Create BLAKE3",
            "Verify BLAKE3",
        ],
        hint: "Verify against a pasted digest or leave blank to read the adjacent .sha256 or .blake3 file.",
        group: false,
        run: integrity::run,
    },
    Tool {
        title: "Images",
        actions: &["PNG", "JPEG", "WebP", "BMP", "TIFF"],
        hint: "Optional bounding box, e.g. 1600x900. Keeps aspect ratio. WebP is lossless. JPEG drops alpha.",
        group: false,
        run: images::run,
    },
    Tool {
        title: "JSON",
        actions: &["Validate", "Prettify", "Minify"],
        hint: "Preserves key order, duplicate keys and exact number text. No options needed.",
        group: false,
        run: json::run,
    },
    Tool {
        title: "ZIP",
        actions: &["Create ZIP", "Extract"],
        hint: "Create one archive from the list or unpack each archive into a new folder. Limit 1 GiB expanded.",
        group: false,
        run: archives::run,
    },
    Tool {
        title: "Tables",
        actions: &[
            "CSV → JSON",
            "JSON → CSV",
            "CSV → TSV",
            "TSV → CSV",
            "CSV → XLSX",
            "XLSX → CSV",
        ],
        hint: "Use UTF-8. JSON uses a header row. Excel exports text cells and imports sheet1 values.",
        group: false,
        run: tables::run,
    },
    Tool {
        title: "Rename",
        actions: &["Preview", "Apply rename", "Preview undo", "Undo rename"],
        hint: "Pattern defaults to {name}-{n}.{ext} with 001 numbering. Preview before applying. Undo covers the last batch.",
        group: true,
        run: rename::run,
    },
    Tool {
        title: "PDF",
        actions: &["Merge", "Split", "Reorder", "Rotate", "Extract pages"],
        hint: "Classic PDFs only. Rebuilds static pages, dropping forms and links. Use 3,1-2 for pages or 90, 180, 270 for rotation.",
        group: false,
        run: pdf::run,
    },
    Tool {
        title: "Metadata",
        actions: &["Remove metadata"],
        hint: "Re-encodes still images and rebuilds static PDF pages. JPEG quality can change. PDF forms and links are removed.",
        group: false,
        run: metadata::run,
    },
    Tool {
        title: "Duplicates",
        actions: &["Preview", "Recycle copies"],
        hint: "Keeps the first file in each matching group. Review the full list before recycling copies.",
        group: true,
        run: duplicates::run,
    },
];
mod archives;
mod duplicates;
mod images;
mod integrity;
mod json;
mod metadata;
mod pdf;
mod rename;
mod tables;
struct App {
    dark: bool,
    tool: usize,
    action: usize,
    arg: String,
    path: String,
    files: Vec<PathBuf>,
    workers: usize,
    stop: Arc<Stop>,
    rx: Option<mpsc::Receiver<String>>,
    log: Vec<String>,
    confirm: bool,
    trim: Option<std::time::Instant>,
}
impl Default for App {
    fn default() -> Self {
        Self {
            dark: true,
            tool: 1,
            action: 0,
            arg: String::new(),
            path: String::new(),
            files: vec![],
            workers: 2,
            stop: Default::default(),
            rx: None,
            log: vec![],
            confirm: false,
            trim: Some(std::time::Instant::now()),
        }
    }
}
impl App {
    fn add(&mut self, paths: Vec<PathBuf>) {
        for p in paths {
            if p.to_string_lossy().replace('\\', "/").starts_with("//")
                || p.as_os_str().as_encoded_bytes().contains(&0)
            {
                self.log.push("Error · Choose a local file path".into());
                continue;
            }
            if !self.files.contains(&p) {
                self.files.push(p)
            }
        }
        self.confirm = false
    }
    fn start(&mut self, ctx: &egui::Context) {
        let tool = &TOOLS[self.tool];
        let action = tool.actions[self.action];
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        self.log.clear();
        self.stop = Default::default();
        self.confirm = false;
        let files = Arc::new(self.files.clone());
        let grouped = tool.group || matches!(action, "Create ZIP" | "Merge");
        let count = if grouped {
            1
        } else {
            self.workers.min(files.len())
        };
        for i in 0..count {
            let (tx, ctx, files, arg, s) = (
                tx.clone(),
                ctx.clone(),
                files.clone(),
                self.arg.clone(),
                self.stop.clone(),
            );
            thread::spawn(move || {
                for j in (i..files.len()).step_by(count) {
                    if check(&s).is_err() {
                        break;
                    }
                    let batch = if grouped { &files[..] } else { &files[j..=j] };
                    let result =
                        std::panic::catch_unwind(|| (tool.run)(batch, action, arg.trim(), &s));
                    let msg = match result {
                        Ok(Ok(v)) => v,
                        Ok(Err(e)) => format!("Error · {} — {e:#}", files[j].display()),
                        Err(_) => format!("Error · Could not process {}", files[j].display()),
                    };
                    let _ = tx.send(msg);
                    ctx.request_repaint();
                    if grouped {
                        break;
                    }
                }
                drop(tx);
                ctx.request_repaint();
            });
        }
    }
}
mod glass;
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if let Some(rx) = &self.rx {
            if ctx.input(|i| i.viewport().close_requested()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.stop.store(true, Ordering::Relaxed);
            }
            loop {
                match rx.try_recv() {
                    Ok(v) => self.log.push(v),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        self.rx = None;
                        self.trim = Some(std::time::Instant::now());
                        if self.stop.load(Ordering::Relaxed) {
                            self.log.push("Stopped".into())
                        }
                        break;
                    }
                    _ => break,
                }
            }
        }
        let idle = self.rx.is_none();
        if idle && let Some(t) = self.trim {
            let wait = std::time::Duration::from_secs(2).saturating_sub(t.elapsed());
            if wait.is_zero() {
                self.trim = None;
                #[cfg(windows)]
                // Release cold pages after startup or a completed job, once per transition.
                unsafe {
                    windows_sys::Win32::System::ProcessStatus::K32EmptyWorkingSet(
                        windows_sys::Win32::System::Threading::GetCurrentProcess(),
                    );
                }
            } else {
                ctx.request_repaint_after(wait)
            }
        }
        if idle {
            self.add_drops(&ctx)
        }
        self.glass(ui, idle);
    }
}
impl App {
    fn add_drops(&mut self, ctx: &egui::Context) {
        let paths = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_owned())
                .collect::<Vec<_>>()
        });
        if !paths.is_empty() {
            self.add(paths)
        }
    }
}
fn main() -> eframe::Result {
    eframe::run_native(
        "File Changer in Rust",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_icon(glass::window_icon())
                .with_inner_size([1010., 754.])
                .with_min_inner_size([875., 716.]),
            ..Default::default()
        },
        Box::new(|cc| {
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            Ok(Box::new(App::default()))
        }),
    )
}
#[test]
fn cancelled_write() {
    let s = Stop::new(true);
    assert!(save(Path::new("no-output"), &s, |_| Ok(())).is_err());
}

#[cfg(windows)]
fn publish(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain([0]).collect()
    }
    let (a, b) = (wide(from), wide(to));
    // Both paths remain NUL terminated and live. MoveFileW refuses existing targets.
    if unsafe { windows_sys::Win32::Storage::FileSystem::MoveFileW(a.as_ptr(), b.as_ptr()) } == 0 {
        Err(std::io::Error::last_os_error())
    } else {
        Ok(())
    }
}
#[cfg(not(windows))]
fn publish(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::hard_link(from, to)?;
    fs::remove_file(from)
}

#[test]
fn sha_sidecar_and_bad_batch() -> Result<()> {
    let p = std::env::temp_dir().join(format!("changer-sha-{}", std::process::id()));
    fs::write(&p, b"abc")?;
    let s = &Stop::default();
    let paths = std::slice::from_ref(&p);
    assert_eq!(
        integrity::hash(&p, false, s)?,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    integrity::run(paths, "Create SHA-256", "", s)?;
    integrity::run(paths, "Verify SHA-256", "", s)?;
    fs::write(&p, b"changed")?;
    assert!(integrity::run(paths, "Verify SHA-256", "", s).is_err());
    fs::remove_file(sibling(&p, ".sha256"))?;
    let mut app = App {
        tool: 0,
        files: vec![sibling(&p, ".missing"), p.clone()],
        workers: 1,
        ..Default::default()
    };
    app.start(&egui::Context::default());
    let rx = app.rx.take().unwrap();
    let msgs = rx.into_iter().collect::<Vec<_>>();
    assert_eq!(msgs.len(), 2);
    assert!(msgs[0].contains("Error"));
    assert!(msgs[1].contains("Create SHA-256"));
    fs::remove_file(sibling(&p, ".sha256"))?;
    let out = sibling(&p, ".out");
    let result = save(&out, s, |f| {
        f.write_all(b"unfinished")?;
        s.store(true, Ordering::Relaxed);
        Ok(())
    });
    assert!(
        result.is_err()
            && !out.exists()
            && !sibling(&out, &format!(".{}.part", std::process::id())).exists()
    );
    fs::remove_file(p)?;
    Ok(())
}
#[test]
fn reject_archive_attacks() -> Result<()> {
    use zip::{CompressionMethod, ZipWriter, write::SimpleFileOptions};
    let p = std::env::temp_dir().join(format!("changer-attack-{}.zip", std::process::id()));
    for name in ["../escape", "large.txt"] {
        let mut z = ZipWriter::new(File::create(&p)?);
        z.start_file(
            name,
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated),
        )?;
        if name == "large.txt" {
            z.write_all(&vec![0; 2 << 20])?
        } else {
            z.write_all(b"danger")?
        }
        drop(z.finish()?);
        assert!(archives::run(std::slice::from_ref(&p), "Extract", "", &Stop::default()).is_err());
        assert!(!sibling(&p, ".unpacked").exists());
    }
    fs::remove_file(p)?;
    Ok(())
}
