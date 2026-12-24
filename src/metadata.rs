use super::*;
pub fn run(files: &[PathBuf], _: &str, _: &str, s: &Stop) -> Result<String> {
    let p = &files[0];
    let mut header = [0; 16];
    let n = File::open(p)?.read(&mut header)?;
    if header.starts_with(b"%PDF-") {
        return pdf::run(files, "Clean", "", s);
    }
    let format = image::guess_format(&header[..n]).context("Expected a supported image or PDF")?;
    let ext = match format {
        image::ImageFormat::Png => "png",
        image::ImageFormat::Jpeg => "jpeg",
        image::ImageFormat::Tiff => "tiff",
        image::ImageFormat::Bmp => "bmp",
        image::ImageFormat::WebP => "webp",
        _ => anyhow::bail!("Unsupported image"),
    };
    let mut reader = image::ImageReader::open(p)?;
    reader.set_format(format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(256 << 20);
    reader.limits(limits);
    use image::ImageDecoder;
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
    check(s)?;
    let mut pixels = image::DynamicImage::from_decoder(decoder)?;
    check(s)?;
    pixels.apply_orientation(orientation);
    if format == image::ImageFormat::Jpeg {
        pixels = image::DynamicImage::ImageRgb8(pixels.into_rgb8())
    }
    save(&sibling(p, &format!(".clean.{ext}")), s, |f| {
        pixels.write_to(f, format)?;
        Ok(())
    })
}
#[test]
fn remove_exif() -> Result<()> {
    let p = std::env::temp_dir().join(format!("changer-clean-{}.jpg", std::process::id()));
    let mut jpeg = std::io::Cursor::new(vec![]);
    image::DynamicImage::new_rgb8(4, 4).write_to(&mut jpeg, image::ImageFormat::Jpeg)?;
    let mut data = jpeg.into_inner();
    let tag = b"\xff\xe1\x00\x1cExif\0\0II\x2a\0\x08\0\0\0\0\0\0\0\0\0secret";
    data.splice(2..2, tag.iter().copied());
    fs::write(&p, &data)?;
    run(std::slice::from_ref(&p), "", "", &Stop::default())?;
    let out = sibling(&p, ".clean.jpeg");
    let clean = fs::read(&out)?;
    assert!(!clean.windows(4).any(|b| b == b"Exif"));
    assert_eq!(fs::read(&p)?, data);
    fs::remove_file(p)?;
    fs::remove_file(out)?;
    Ok(())
}
