# File Changer in Rust

A portable Windows desktop app for converting files, organizing batches and checking file integrity. Processing stays on your machine. No account, installer or Rust installation is needed to run it.

## Download for Windows

1. Open [Releases](https://github.com/vibecoder859-stack/file-changer-in-rust/releases/latest) and download **file-changer-in-rust.exe** under **Assets**. The source archives are for developers.
2. Optionally compare the SHA-256 printed by PowerShell with the digest on the release page.
3. Double-click the executable. Choose a tool and drop files into the window or click **Add files**. For example, choose **Images**, select **WebP** and click **Convert to WebP**.

```powershell
Get-FileHash .\file-changer-in-rust.exe -Algorithm SHA256
```

The Windows x64 binary is unsigned. It requires a working system OpenGL driver. Review the [format limits](#tools-and-limits) before processing important documents.

![File Changer in Rust in dark mode](docs/dark.png)

Dark mode is on at startup. Uncheck **Dark mode** above **Settings** to switch to the [light interface](docs/interface.png) for the session.

Use **Settings** to change the worker count from the default of two. Hover a filename to see its full path. The × button removes it from the list only. Use local files. Cloud folders and network mounts may independently trigger network access through the operating system.

## Build from source

The following commands build the same release profile used for the Windows executable. The project uses Rust 2024, Cargo.lock and an offline Cargo configuration.

1. Extract the source archive or clone this repository. Open PowerShell in the directory containing Cargo.toml.
2. Use stable Rust with Cargo, rustfmt and Clippy. The release was built with Cargo 1.100.1 and the x86_64-pc-windows-gnu toolchain. With GNU, put the matching MinGW-w64 linker and dlltool on PATH. With MSVC, use the Visual Studio build tools and Windows SDK.
3. Make sure the locked dependencies are already present in your Cargo cache. On a fresh offline computer, bring the populated Cargo registry from a compatible development machine along with the source. The source archive alone does not contain third-party crates.
4. Check, test and build the app.

```powershell
cargo fmt --check
cargo clippy --offline --locked --all-targets -- -D warnings
cargo test --offline --locked
cargo build --offline --locked --release
```

The executable is at `target\release\file-changer-in-rust.exe`. You can copy it out of the build directory. The release profile uses size optimization, full LTO, one codegen unit, stripped symbols and panic unwinding.

Only Windows GNU was tested. Linux targets X11. On Linux and macOS use file drops or enter local paths. Publishing outputs there requires hard-link support, and recycling is disabled outside Windows.


## File safety

- Image conversions replace only the last extension in the output name. For example, `photo.png` becomes `photo.jpeg` and `report.v2.png` becomes `report.v2.jpeg`. If the destination already exists, the app tries `photo (1).jpeg`, `photo (2).jpeg` and so on. Resizing to the original format uses the same numbering. The original is kept.
- Other tools use descriptive suffixes and reject existing destinations.
- Single-file outputs use an exclusively created temporary file and a no-replace publish step. Temporary output is cleaned up on errors, cancellation and normal panic unwinding. A power failure or forced process termination can leave a .part file.
- Jobs run on worker threads. Cancellation is cooperative. Streaming loops check between chunks or records. Entire codec, parser or operating system calls may finish first. Completed files and completed Recycle Bin operations stay completed. A close request during a job requests cancellation. Close again after it stops.
- File-level errors and ordinary panics are isolated. Merge, ZIP creation and rename are group operations and may reject the whole group to avoid silently omitting input. A memory exhaustion or process-level crash cannot be recovered by panic handling. Use one worker for large inputs.
- Keep files and output folders unchanged while a job is active. No protection against another process racing filesystem changes is guaranteed.

## Tools and limits

| Tool | Use |
| --- | --- |
| Checksums | Create .sha256 or .blake3 sidecars or verify a file against the adjacent sidecar or a pasted 64-digit digest. Add the original file for verification. Hashing uses 64 KiB buffered reads. The local scalar BLAKE3 implementation supports ordinary unkeyed 32-byte hashes. It has test-vector coverage but no independent audit. |
| Images | Convert still PNG, JPEG, BMP, TIFF and WebP. Optional 1600x900 fits inside that box, including upscaling. WebP output is lossless only. JPEG drops transparency and uses lossy encoding. A single frame or page is processed. No animation, multipage TIFF or ICC preservation. Input dimensions capped at 16,384 on each axis, decoder allocation budget 256 MiB where supported, resize box up to 32 megapixels. |
| PDF | Merge in input order, split to separate files, reorder with e.g. 3,1-2, extract a subset with 1,3-5 or rotate all pages clockwise by 90, 180 or 270. Page numbering starts at 1. Reorder must list each page once. |
| ZIP | Create one Deflate archive of selected files using unique basenames. Extraction creates a fresh .unpacked folder. Rejects absolute paths, traversal, backslashes, Windows device names, symbolic links and duplicate names. Limit 10,000 entries, 1 GiB expanded, 200× compressed size plus 64 KiB per entry. Extremely compressible legitimate files can also be rejected. No password support or recursive archive expansion. |
| JSON | Streaming validation and whitespace formatting preserve duplicate keys, order, escapes and number spelling. Maximum nesting 100 levels, string tokens under 32 MiB and number tokens under 1 MiB. |
| Tables | CSV ↔ JSON, TSV or XLSX. UTF-8 with double-quote escaping. CSV → JSON requires unique headers and equal row widths. JSON → CSV expects a flat array of objects with matching columns, up to 32 MiB. Fields remain text, including 0012. TSV uses CSV quoting with tab separators. |
| Metadata | Re-encodes still image pixels without source EXIF/GPS. JPEG can lose quality. PDF output omits document Info and standard XMP metadata references. Review before sharing. This does not redact visible content, hidden page text, identifiers embedded in images or arbitrary data inside PDF streams. |
| Duplicates | Add files in preferred order and choose Preview. Files group by size then BLAKE3. The first in each group is kept. Remove unwanted entries from the input list and preview again to change the selection. Recycle copies requires explicit confirmation and rechecks content. Windows Shell handles recycling. File Changer in Rust has no permanent-delete fallback. |
| Rename | Pattern tokens are {name} for stem, {ext} for extension and {n} for 001-based numbering in list order. Preview, select Apply rename, confirm and run. Preview undo and Undo rename restore the last batch in this session. Content hashes and destination checks guard against changes. Existing names, swaps and case-only collisions are rejected. A failed batch attempts to roll back earlier moves. Refresh inputs after renaming. |

### PDF compatibility

The local parser reads simple, unencrypted classic-xref PDFs with generation-zero objects, direct page trees with referenced children, and conventional stream lengths. It rebuilds static pages and copies referenced resources and content streams without decoding them. It drops interactive content, links, outlines, annotations, forms, signatures and document metadata. This can change appearance, especially for filled forms. Verify pages before relying on them. It rejects incremental revisions, hybrid tables and xref streams. Limits include 64 MiB per input, 128 MiB combined and 10,000 page-tree nodes. Complex or malformed documents may fail.

### Spreadsheet compatibility

CSV and TSV processing is row-oriented with a 16 MiB row limit. XLSX export writes an inline-string worksheet, preserving literal leading zeros. Import reads xl/worksheets/sheet1.xml and optional shared strings, each capped at 32 MiB expanded. It uses stored values and cached formula results, ignores styles and does not evaluate formulas. Dates and numeric display formats such as 0000 may lose formatting. Blank omitted rows and rich formatting are not reconstructed. CSV can contain spreadsheet formulas supplied by the original file. Import untrusted CSV as text in spreadsheet programs.

## Direct dependencies

Default features are disabled for every direct dependency. Cargo.lock records transitive crates.

| Crate | Purpose |
| --- | --- |
| eframe | Native window and egui via re-export. Glow, default fonts, X11 and clipboard for file paths and pasted digests. No web view, persistence or async runtime. |
| anyhow | Contextual errors across file formats, OS calls and worker boundaries. |
| sha2 | SHA-256 implementation. |
| image | Five required image codecs and scaling without Rayon. |
| serde_json | JSON string and arbitrary-precision number parsing plus ordered table records. |
| zip | ZIP container, CRC and pure-Rust Deflate through flate2 and zlib-rs. Reused for XLSX. |
| quick-xml | Worksheet and shared-string XML parsing and escaping. |
| windows-sys | Windows file dialog, no-replace publication and working-set release. |
| windows | Typed Windows Shell COM interfaces for Recycle Bin operations. |
