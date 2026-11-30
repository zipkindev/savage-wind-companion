use eframe::egui;
use std::{io::Read, path::Path};

// Screenshots are optional, untrusted save content. Bound both input and decoded size.
fn thumbnail(root: &Path, relative: &str) -> Option<image::RgbaImage> {
    let root = root.canonicalize().ok()?;
    let path = root.join(relative).canonicalize().ok()?;
    if !path.starts_with(&root) || !path.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(2 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() > 2 * 1024 * 1024 {
        return None;
    }
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    Some(reader.decode().ok()?.thumbnail(192, 108).to_rgba8())
}

pub fn texture(ctx: &egui::Context, root: &Path, relative: &str) -> Option<egui::TextureHandle> {
    let pixels = thumbnail(root, relative)?;
    let size = [pixels.width() as usize, pixels.height() as usize];
    Some(ctx.load_texture(
        relative,
        egui::ColorImage::from_rgba_unmultiplied(size, pixels.as_raw()),
        egui::TextureOptions::LINEAR,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_decode_jpeg_and_reject_missing_corrupt_or_escaped_files() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("bundle");
        std::fs::create_dir(&root).unwrap();
        let jpeg = root.join("caption.jpg");
        image::RgbImage::from_pixel(640, 360, image::Rgb([30, 80, 120]))
            .save(&jpeg)
            .unwrap();
        let preview = thumbnail(&root, "caption.jpg").unwrap();
        assert_eq!(preview.dimensions(), (192, 108));
        assert!(thumbnail(&root, "missing.jpg").is_none());
        std::fs::write(root.join("bad.jpg"), b"invalid screenshot").unwrap();
        assert!(thumbnail(&root, "bad.jpg").is_none());
        std::fs::copy(jpeg, temp.path().join("outside.jpg")).unwrap();
        assert!(thumbnail(&root, "../outside.jpg").is_none());
        assert!(thumbnail(&root, temp.path().join("outside.jpg").to_str().unwrap()).is_none());
        std::fs::write(root.join("oversize.jpg"), vec![0; 2 * 1024 * 1024 + 1]).unwrap();
        assert!(thumbnail(&root, "oversize.jpg").is_none());
        image::RgbImage::new(4097, 1)
            .save(root.join("wide.jpg"))
            .unwrap();
        assert!(thumbnail(&root, "wide.jpg").is_none());
    }
}
