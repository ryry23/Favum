use super::*;
fn temp(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("favum-{}-{name}", std::process::id()))
}
/// Gradient JPEG, optionally tagged with EXIF orientation 6 (rotate 90°).
fn jpeg(width: u32, height: u32, rotated: bool) -> Vec<u8> {
    let row_r: Vec<u8> = (0..width).map(|x| (x * 255 / width) as u8).collect();
    let mut buf = vec![0u8; width as usize * height as usize * 3];
    let stride = width as usize * 3;
    for y in 0..height {
        let g = (y * 255 / height) as u8;
        let row = &mut buf[y as usize * stride..(y as usize + 1) * stride];
        for (px, &r) in row.as_chunks_mut::<3>().0.iter_mut().zip(&row_r) {
            px[0] = r;
            px[1] = g;
            px[2] = 128;
        }
    }
    let img = image::RgbImage::from_raw(width, height, buf).unwrap();
    let mut out = Vec::new();
    img.write_to(&mut Cursor::new(&mut out), ImageFormat::Jpeg)
        .unwrap();
    if rotated {
        add_exif_orientation_6(&mut out);
    }
    out
}
fn add_exif_orientation_6(out: &mut Vec<u8>) {
    let mut exif = b"Exif\0\0II*\0\x08\0\0\0\x01\0".to_vec();
    exif.extend_from_slice(&[0x12, 0x01, 3, 0, 1, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0]);
    let mut app1 = vec![0xFF, 0xE1];
    app1.extend_from_slice(&(exif.len() as u16 + 2).to_be_bytes());
    app1.extend_from_slice(&exif);
    out.splice(2..2, app1);
}
#[test]
fn formats_ignore_case() {
    assert!(supported(Path::new("写真.JPEG")));
    assert!(!supported(Path::new("photo.svg")));
}
#[test]
fn dimensions_thumbnail_and_corruption() {
    let path = temp("decoder.png");
    image::RgbaImage::new(800, 400).save(&path).unwrap();
    assert_eq!(decode(&path, 160, 160).unwrap().size, [160, 80]);
    assert_eq!(decode(&path, 2048, 2048).unwrap().size, [800, 400]);
    assert_eq!(decode(&path, 4096, 1024).unwrap().size, [800, 400]);
    assert!(!metadata(&path).is_portrait());
    std::fs::write(&path, b"broken").unwrap();
    assert!(decode(&path, 160, 160).is_err());
    std::fs::remove_file(path).unwrap();
}
#[test]
fn scaled_jpeg_covers_edge_and_keeps_orientation() {
    let bytes = jpeg(2000, 1000, false);
    let ScaledJpeg::Ready(scaled) = scaled_jpeg(&bytes, 256) else {
        panic!("expected a scaled jpeg");
    };
    assert_eq!((scaled.width(), scaled.height()), (500, 250));
    assert!(matches!(scaled_jpeg(&bytes, 1024), ScaledJpeg::Full));

    let mut rotated = bytes;
    add_exif_orientation_6(&mut rotated);
    let ScaledJpeg::Ready(scaled) = scaled_jpeg(&rotated, 256) else {
        panic!("expected a scaled jpeg");
    };
    assert_eq!((scaled.width(), scaled.height()), (250, 500));

    let path = temp("decoder.jpg");
    std::fs::write(&path, &rotated).unwrap();
    assert_eq!(decode(&path, 256, 256).unwrap().size, [128, 256]);
    assert!(metadata(&path).is_portrait());
    assert_eq!(decode(&path, 1024, 1024).unwrap().size, [512, 1024]);
    std::fs::write(&path, b"\xFF\xD8broken").unwrap();
    assert!(decode(&path, 256, 256).is_err());
    std::fs::remove_file(path).unwrap();
}
#[test]
fn scaled_jpeg_matches_full_decode() {
    let bytes = jpeg(1600, 1200, false);
    let path = temp("compare.jpg");
    std::fs::write(&path, &bytes).unwrap();
    let fast = decode(&path, 256, 256).unwrap();
    let slow = full(
        ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg),
        256,
    )
    .unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(fast.size, slow.size);
    let diff = fast
        .rgba
        .iter()
        .zip(&slow.rgba)
        .map(|(a, b)| u64::from(a.abs_diff(*b)))
        .sum::<u64>()
        / fast.rgba.len() as u64;
    assert!(diff <= 4, "mean channel difference {diff}");
}
/// Flat gray whose raw raster exceeds 256MiB. Every block is DC 0, so the
/// file stays a few megabytes and the scaled buffer is the only allocation.
fn flat_gray_jpeg(width: u16, height: u16) -> Vec<u8> {
    let mut file = Vec::new();
    image::GrayImage::from_pixel(8, 8, image::Luma([128]))
        .write_to(&mut Cursor::new(&mut file), ImageFormat::Jpeg)
        .unwrap();
    let sof = file
        .windows(2)
        .position(|marker| marker == [0xFF, 0xC0])
        .unwrap();
    file[sof + 5..sof + 7].copy_from_slice(&height.to_be_bytes());
    file[sof + 7..sof + 9].copy_from_slice(&width.to_be_bytes());
    let sos = file
        .windows(2)
        .position(|marker| marker == [0xFF, 0xDA])
        .unwrap();
    let sos_len = u16::from_be_bytes([file[sos + 2], file[sos + 3]]) as usize;
    file.truncate(sos + 2 + sos_len);
    let blocks = width.div_ceil(8) as usize * height.div_ceil(8) as usize;
    // Standard luminance tables: DC category 0 is `00`, EOB is `1010`.
    // Four 6-bit blocks pack exactly into three bytes.
    let pattern = [0x28u8, 0xA2, 0x8A];
    let full_groups = blocks / 4;
    let rem = blocks % 4;
    let data_len = full_groups * 3 + (rem * 6).div_ceil(8);
    let start = file.len();
    file.reserve(data_len + 2);
    file.resize(start + full_groups * 3, 0);
    for chunk in file[start..].as_chunks_mut::<3>().0 {
        chunk.copy_from_slice(&pattern);
    }
    let mut acc = 0u32;
    let mut bits = 0;
    for _ in 0..rem {
        acc = (acc << 6) | 0b001010;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            file.push(((acc >> bits) & 0xFF) as u8);
        }
    }
    if bits > 0 {
        file.push(((acc << (8 - bits)) | ((1u32 << (8 - bits)) - 1)) as u8);
    }
    file.extend_from_slice(&[0xFF, 0xD9]);
    file
}
#[test]
fn oversized_jpeg_uses_the_scaled_buffer() {
    let raw = 16384u64 * 16385;
    assert!(raw > 256 * 1024 * 1024);
    let path = temp("huge.jpg");
    std::fs::write(&path, flat_gray_jpeg(16384, 16385)).unwrap();
    let thumb = decode(&path, 256, 256).unwrap();
    let view = decode(&path, 4096, 4096).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(thumb.size.into_iter().max(), Some(256));
    assert_eq!(view.size.into_iter().max(), Some(4096));
    assert!(thumb.rgba.len() as u64 * 8 < raw);
    assert!(view.rgba.len() as u64 <= 256 * 1024 * 1024);
    let expected_row = [128u8, 128, 128, 255].repeat(view.size[0]);
    assert_eq!(view.rgba.len() % expected_row.len(), 0);
    assert!(
        view.rgba
            .chunks_exact(expected_row.len())
            .all(|row| row == expected_row.as_slice())
    );
}
#[test]
fn frame_picks_the_long_side_that_fits() {
    let wide = temp("wide.jpg");
    std::fs::write(&wide, jpeg(2000, 1000, false)).unwrap();
    assert_eq!(decode(&wide, 2048, 256).unwrap().size, [512, 256]);
    let tall = temp("tall.jpg");
    std::fs::write(&tall, jpeg(1000, 2000, false)).unwrap();
    assert_eq!(decode(&tall, 2048, 256).unwrap().size, [128, 256]);
    std::fs::remove_file(wide).unwrap();
    std::fs::remove_file(tall).unwrap();
}
#[test]
fn raw_orientation_is_skipped_when_preview_already_has_orientation() {
    assert_eq!(
        raw_fallback_orientation(Orientation::Rotate90, Some(6)),
        Orientation::NoTransforms
    );
    assert_eq!(
        raw_fallback_orientation(Orientation::NoTransforms, Some(6)),
        Orientation::Rotate90
    );
    assert!(swaps_axes(Orientation::Rotate90));
    assert!(!swaps_axes(Orientation::Rotate180));
}

#[test]
fn metadata_guesses_format_when_extension_mismatches() {
    let path = temp("actually_jpeg.png");
    std::fs::write(&path, jpeg(200, 100, false)).unwrap();
    let meta = metadata(&path);
    std::fs::remove_file(path).unwrap();
    assert_eq!(meta.width, 200);
    assert_eq!(meta.height, 100);
}
