use super::*;
use image::{ImageFormat, ImageReader, imageops::FilterType};
fn dimensions(arg: &str) -> Result<Option<(u32, u32)>> {
    if arg.is_empty() {
        return Ok(None);
    }
    let (w, h) = arg
        .split_once('x')
        .context("Use width x height, e.g. 1600x900")?;
    let (w, h) = (w.trim().parse()?, h.trim().parse()?);
    ensure!(
        (1..=16384).contains(&w)
            && (1..=16384).contains(&h)
            && u64::from(w) * u64::from(h) <= 32_000_000,
        "Use positive dimensions up to 32 megapixels"
    );
    Ok(Some((w, h)))
}
pub fn run(files: &[PathBuf], a: &str, arg: &str, s: &Stop) -> Result<String> {
    let p = &files[0];
    let size = dimensions(arg)?;
    let mut reader = ImageReader::open(p)?.with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    let mut img = reader.decode().context("Invalid or unsupported image")?;
    check(s)?;
    if let Some((w, h)) = size {
        img = img.resize(w, h, FilterType::Triangle)
    }
    let ext = a.to_ascii_lowercase();
    let fmt = ImageFormat::from_extension(&ext).context("Unknown output type")?;
    if fmt == ImageFormat::Jpeg {
        img = image::DynamicImage::ImageRgb8(img.into_rgb8())
    } else if fmt == ImageFormat::WebP {
        img = image::DynamicImage::ImageRgba8(img.into_rgba8())
    }
    let stem = p.file_stem().context("Missing file name")?;
    for index in 0..10000 {
        check(s)?;
        let mut name = stem.to_owned();
        if index > 0 {
            name.push(format!(" ({index})"));
        }
        name.push(format!(".{ext}"));
        let dest = p.with_file_name(name);
        if dest.try_exists()? {
            continue;
        }
        // Another worker may claim the same name after the check.
        match save(&dest, s, |f| {
            img.write_to(f, fmt)?;
            Ok(())
        }) {
            Err(e)
                if e.downcast_ref::<std::io::Error>()
                    .is_some_and(|err| err.kind() == std::io::ErrorKind::AlreadyExists) =>
            {
                continue;
            }
            result => return result,
        }
    }
    anyhow::bail!("No free output name beside {}", p.display())
}
#[test]
fn conversions() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("changer-image-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let p = dir.join("Screenshot 2026.12.24 173136.png");
    let files = std::slice::from_ref(&p);
    let s = &Stop::default();
    fs::write(&p, b"broken")?;
    assert!(run(files, "PNG", "", s).is_err());
    image::DynamicImage::new_rgba8(10, 8).save(&p)?;
    for a in ["PNG", "JPEG", "WebP", "BMP", "TIFF"] {
        run(files, a, "5x5", s)?;
        let ext = a.to_lowercase();
        let out = if a == "PNG" {
            dir.join("Screenshot 2026.12.24 173136 (1).png")
        } else {
            p.with_extension(&ext)
        };
        assert_eq!(image::image_dimensions(&out)?, (5, 4));
        run(files, a, "", s)?;
        let second = dir.join(format!(
            "Screenshot 2026.12.24 173136 ({}).{ext}",
            if a == "PNG" { 2 } else { 1 }
        ));
        assert_eq!(image::image_dimensions(&second)?, (10, 8));
        assert_eq!(image::image_dimensions(&out)?, (5, 4));
        assert_eq!(image::image_dimensions(&p)?, (10, 8));
        fs::remove_file(second)?;
        fs::remove_file(out)?;
    }
    fs::remove_file(p)?;
    fs::remove_dir(dir)?;
    Ok(())
}
