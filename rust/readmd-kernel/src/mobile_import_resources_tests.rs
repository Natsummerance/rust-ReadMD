use super::*;
use image::ImageEncoder;
use std::{
    ffi::CStr,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    },
};

fn refs(source: &str) -> Value {
    references(source.as_bytes()).unwrap()
}
fn fixture(format: ImageFormat) -> Vec<u8> {
    let rgba = image::RgbaImage::from_pixel(2, 2, image::Rgba([22, 88, 151, 255]));
    let mut bytes = Vec::new();
    match format {
        ImageFormat::Png => image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(rgba.as_raw(), 2, 2, image::ExtendedColorType::Rgba8)
            .unwrap(),
        ImageFormat::Jpeg => image::codecs::jpeg::JpegEncoder::new(&mut bytes)
            .encode_image(&image::DynamicImage::ImageRgba8(rgba))
            .unwrap(),
        ImageFormat::Gif => image::codecs::gif::GifEncoder::new(&mut bytes)
            .encode_frame(image::Frame::new(rgba))
            .unwrap(),
        ImageFormat::WebP => image::codecs::webp::WebPEncoder::new_lossless(&mut bytes)
            .write_image(rgba.as_raw(), 2, 2, image::ExtendedColorType::Rgba8)
            .unwrap(),
        _ => unreachable!(),
    }
    bytes
}

#[test]
fn detector_round_trips_bom_utf16_and_legacy_bytes_without_changing_the_document() {
    let source = "# 文\r\n![圖](../images/%E7%B4%85%20%E5%9C%96.PNG?size=2#part)\r\n";
    for encoding in [
        "utf-8",
        "utf-8-sig",
        "utf-16-le",
        "utf-16-be",
        "gb18030",
        "big5",
    ] {
        let bytes = crate::text_encoding::encode(source, encoding).unwrap();
        let before = bytes.clone();
        let value = references(&bytes).unwrap();
        assert_eq!(
            value["relative_images"],
            json!([["..", "images", "紅 圖.PNG"]]),
            "{encoding}"
        );
        assert_eq!(bytes, before);
    }
    for malformed in [
        b"\xef\xbb\xbf\xff".as_slice(),
        b"\xff\xfea".as_slice(),
        b"\xfe\xff\xd8\0".as_slice(),
    ] {
        assert_eq!(references(malformed), Err(Error::Encoding));
    }
    assert_eq!(
        refs("![x](a.png)\r![y](b.png)\n![z](c.png)\r\n")["relative_images"],
        json!([["a.png"], ["b.png"], ["c.png"]])
    );
}

#[test]
fn real_markdown_reference_and_html_images_share_strict_relative_components() {
    let source = "![inline](../images/a%2Bb%23c%3Fd.PNG?raw=1#view)\n\n![ref][same]\n\n[same]: <../images/紅 圖.png>\n\n<img SRC='../images/HTML%20圖.png'>\n<img src=../images/unquoted.png>\n";
    assert_eq!(
        refs(source)["relative_images"],
        json!([
            ["..", "images", "a+b#c?d.PNG"],
            ["..", "images", "紅 圖.png"],
            ["..", "images", "HTML 圖.png"],
            ["..", "images", "unquoted.png"]
        ])
    );
    assert_eq!(
        refs("![x](a+b.png) ![y](a%2Bb.png) ![z](%252e%252e/literal.png)")["relative_images"],
        json!([["a+b.png"], ["%2e%2e", "literal.png"]])
    );
    assert_eq!(
        refs("<img src='images/a&amp;b.png'>")["relative_images"],
        json!([["images", "a&b.png"]])
    );
}

#[test]
fn code_comments_unused_definitions_and_inline_data_do_not_authorize_files() {
    let source = "`![code](secret.png)`\n\n```html\n<img src='secret-2.png'>\n```\n\n<!-- <img src='secret-3.png'> -->\n\n[unused]: not-used.png\n\n![inline](data:image/png;base64,AAAA) ![remote](https://example.invalid/a.png) ![protocol](//example.invalid/b.png) ![real](./Photo.PNG)\n";
    let value = refs(source);
    assert_eq!(value["relative_images"], json!([[".", "Photo.PNG"]]));
    assert_eq!(value["remote_images"], 2);
    assert_eq!(value.as_object().unwrap().len(), 3);
}

#[test]
fn invalid_urls_owned_syntax_and_html_errors_are_not_empty_successes() {
    for source in ["![x](bad%ZZ.png)", "![x](bad%.png)"] {
        assert_eq!(references(source.as_bytes()), Err(Error::References));
    }
    assert_eq!(references(b"![x](bad%FF.png)"), Err(Error::Encoding));
    for source in [
        "![x](/outside.png)",
        "![x](file:///outside.png)",
        "![x](content://provider/image)",
        "![x](a%5Cb.png)",
        "![x](a%00b.png)",
        "![x](a%3Ab.png)",
    ] {
        assert_eq!(references(source.as_bytes()), Err(Error::Scope), "{source}");
    }
    for source in [
        "<span data-readmd-text=\"invalid\">![x](a.png)</span>",
        "<img src='a.png' SRC='b.png'>",
        "<img srcset='a.png 1x, b.png 2x'>",
    ] {
        assert_eq!(
            references(source.as_bytes()),
            Err(Error::References),
            "{source}"
        );
    }
    // This is ordinary escaped Markdown text, not an HTML/image event. Do not
    // invent a parse failure or a resource grant by scanning arbitrary prose.
    assert_eq!(
        refs("<img src=\"unterminated>")["relative_images"],
        json!([])
    );
}

#[test]
fn source_reference_and_path_budgets_fail_explicitly() {
    let source = (0..65)
        .map(|at| format!("![x](image-{at}.png)\n"))
        .collect::<String>();
    assert_eq!(references(source.as_bytes()), Err(Error::Budget));
    assert_eq!(
        references(format!("![x]({}a.png)", "dir/".repeat(17)).as_bytes()),
        Err(Error::Budget)
    );
    assert_eq!(references(&vec![b'a'; MAX_SOURCE + 1]), Err(Error::Budget));
    assert_eq!(
        references(format!("<img src='{}'>", "x".repeat(32_769)).as_bytes()),
        Err(Error::Budget)
    );
}

#[test]
fn cancellation_is_preserved_before_and_during_reference_parsing() {
    crate::speech::with_cancel(Arc::new(|| true), || {
        assert_eq!(references(b"![x](a.png)"), Err(Error::Cancelled))
    });
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    crate::speech::with_cancel(
        Arc::new(move || observed.fetch_add(1, Ordering::SeqCst) >= 8),
        || {
            assert_eq!(
                references("![x](a.png)\n".repeat(40).as_bytes()),
                Err(Error::Cancelled)
            );
        },
    );
    assert!(calls.load(Ordering::SeqCst) > 8);
}

#[test]
fn png_jpeg_and_gif_are_really_decoded_with_name_content_agreement() {
    for (name, format) in [
        ("紅 圖.PNG", ImageFormat::Png),
        ("photo.JPEG", ImageFormat::Jpeg),
        ("moving.gif", ImageFormat::Gif),
    ] {
        let bytes = fixture(format);
        let before = bytes.clone();
        assert_eq!(
            check_image(name.as_bytes(), &bytes).unwrap(),
            json!({"ok":true})
        );
        assert_eq!(bytes, before);
        assert!(
            check_image(name.as_bytes(), &bytes[..bytes.len() / 2]).is_err(),
            "truncated {name}"
        );
    }
    let png = fixture(ImageFormat::Png);
    assert_eq!(check_image(b"fake.jpg", &png), Err(Error::InvalidImage));
    assert_eq!(
        check_image(b"vector.svg", b"<svg/>"),
        Ok(json!({"ok":true}))
    );
    assert_eq!(
        check_image(b"fake.png", b"not an image"),
        Err(Error::InvalidImage)
    );
    assert_eq!(
        check_image(b"large.png", &vec![0; MAX_IMAGE + 1]),
        Err(Error::Budget)
    );
    assert_eq!(check_image(b"../image.png", &png), Err(Error::Scope));
    assert_eq!(check_image(b"\xff.png", &png), Err(Error::Encoding));
}

#[test]
fn transparent_html_and_image_alternatives_follow_reference_events() {
    assert_eq!(
        refs("<span>![photo](photo.png)</span>")["relative_images"],
        json!([["photo.png"]])
    );
    assert_eq!(
        refs("<span>![photo](photo.png)")["relative_images"],
        json!([["photo.png"]])
    );
    assert_eq!(
        refs("<code>![example](not-an-image.png)</code>\n\n![real](real.png)")["relative_images"],
        json!([["not-an-image.png"], ["real.png"]])
    );
    assert_eq!(
        refs("![<img src='alt-only.png'>](real.png)")["relative_images"],
        json!([["real.png"]])
    );
}

#[test]
fn real_html_and_markdown_images_follow_their_production_html_context() {
    for tag in ["pre", "code"] {
        let source = format!("<{tag}><img src='../images/photo.png'></{tag}>");
        assert_eq!(
            refs(&source)["relative_images"],
            json!([["..", "images", "photo.png"]]),
            "{tag}"
        );
        let source = format!("<{tag}>![example](not-a-resource.png)</{tag}>");
        assert_eq!(
            refs(&source)["relative_images"],
            if tag == "code" {
                json!([["not-a-resource.png"]])
            } else {
                json!([])
            },
            "{tag}"
        );
        let source = format!("<{tag}>&lt;img src='escaped-example.png'&gt;</{tag}>");
        assert_eq!(refs(&source)["relative_images"], json!([]), "{tag}");
    }
}

#[test]
fn production_marked_code_and_pre_matrix_preserves_real_images_and_literal_code() {
    for source in [
        "<code>![x](photo.png)</code>",
        "before <code>![x](photo.png)</code> after",
        "<code>\n\n![x](photo.png)\n\n</code>",
        "before <pre>![x](photo.png)</pre> after",
    ] {
        assert_eq!(
            refs(source)["relative_images"],
            json!([["photo.png"]]),
            "{source}"
        );
    }
    for source in [
        "<pre>![x](missing.png)</pre>",
        "<code>\n![x](missing.png)\n</code>",
        "`![x](missing.png)`",
        "```md\n![x](missing.png)\n```",
        "    ![x](missing.png)\n",
    ] {
        assert_eq!(refs(source)["relative_images"], json!([]), "{source}");
    }
}

fn webp_test_chunk(kind: [u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut bytes = kind.to_vec();
    bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    bytes.extend_from_slice(payload);
    if payload.len() & 1 != 0 {
        bytes.push(0);
    }
    bytes
}

fn webp_test_riff(chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = b"RIFF\0\0\0\0WEBP".to_vec();
    for chunk in chunks {
        bytes.extend_from_slice(chunk);
    }
    let size = bytes.len() as u32 - 8;
    bytes[4..8].copy_from_slice(&size.to_le_bytes());
    bytes
}

fn webp_test_extended(width: u32, height: u32, flags: u8) -> Vec<u8> {
    let mut payload = vec![flags, 0, 0, 0];
    payload.extend_from_slice(&(width - 1).to_le_bytes()[..3]);
    payload.extend_from_slice(&(height - 1).to_le_bytes()[..3]);
    webp_test_chunk(*b"VP8X", &payload)
}

fn webp_test_frame(width: u32, height: u32, x: u32, y: u32, image: Vec<u8>) -> Vec<u8> {
    let mut payload = Vec::new();
    for value in [x / 2, y / 2, width - 1, height - 1, 20] {
        payload.extend_from_slice(&value.to_le_bytes()[..3]);
    }
    payload.push(2); // replace, no alpha blending
    payload.extend_from_slice(&image);
    webp_test_chunk(*b"ANMF", &payload)
}

#[derive(Default)]
struct WebpTestBits {
    bytes: Vec<u8>,
    at: usize,
}
impl WebpTestBits {
    fn write(&mut self, value: u32, count: usize) {
        for bit in 0..count {
            if self.at / 8 == self.bytes.len() {
                self.bytes.push(0);
            }
            self.bytes[self.at / 8] |= (((value >> bit) & 1) as u8) << (self.at % 8);
            self.at += 1;
        }
    }

    fn single(&mut self, symbol: u8) {
        self.write(1, 1); // simple tree
        self.write(0, 1); // one symbol, zero pixel bits
        self.write(1, 1); // eight-bit symbol
        self.write(u32::from(symbol), 8);
    }
}

fn webp_test_lossless(width: u32, height: u32, rgba: [u8; 4]) -> Vec<u8> {
    let mut bits = WebpTestBits::default();
    bits.write(0, 3); // no transforms, no color cache, no meta-Huffman
    for symbol in [rgba[1], rgba[0], rgba[2], rgba[3], 1] {
        bits.single(symbol);
    }
    webp_test_lossless_prefix(width, height, &bits.bytes)
}

fn webp_test_lossless_prefix(width: u32, height: u32, bits: &[u8]) -> Vec<u8> {
    let header = (width - 1) | ((height - 1) << 14) | (1 << 28);
    let mut payload = vec![0x2f];
    payload.extend_from_slice(&header.to_le_bytes());
    payload.extend_from_slice(bits);
    payload
}

#[test]
fn bounded_lossless_webp_static_is_fully_decoded_without_changing_source() {
    let constant = webp_test_riff(&[webp_test_chunk(
        *b"VP8L",
        &webp_test_lossless(3, 2, [11, 22, 33, 111]),
    )]);
    let encoded = fixture(ImageFormat::WebP); // existing encoder's predictor transform
    for bytes in [&constant, &encoded] {
        let before = bytes.clone();
        assert_eq!(
            check_image("圖.WEBP".as_bytes(), bytes),
            Ok(json!({"ok":true}))
        );
        assert_eq!(bytes, &before);
    }
    let decoded = image::load_from_memory_with_format(&constant, ImageFormat::WebP)
        .unwrap()
        .into_rgba8();
    assert_eq!(decoded.dimensions(), (3, 2));
    assert!(decoded.pixels().all(|pixel| pixel.0 == [11, 22, 33, 111]));
    let png = fixture(ImageFormat::Png);
    assert_eq!(check_image(b"fake.webp", &png), Err(Error::InvalidImage));
}

#[test]
fn lossless_webp_animation_checks_all_frames_then_really_decodes_composited_pixels() {
    let source = webp_test_riff(&[
        webp_test_extended(4, 2, 0x12),
        webp_test_chunk(*b"ANIM", &[0, 0, 0, 0, 0, 0]),
        webp_test_frame(
            2,
            2,
            0,
            0,
            webp_test_chunk(*b"VP8L", &webp_test_lossless(2, 2, [200, 0, 0, 255])),
        ),
        webp_test_frame(
            2,
            2,
            2,
            0,
            webp_test_chunk(*b"VP8L", &webp_test_lossless(2, 2, [0, 0, 200, 255])),
        ),
    ]);
    let before = source.clone();
    assert_eq!(check_image(b"moving.webp", &source), Ok(json!({"ok":true})));
    assert_eq!(source, before);
    let decoded = image::codecs::webp::WebPDecoder::new(Cursor::new(&source))
        .unwrap()
        .into_frames()
        .collect_frames()
        .unwrap();
    assert_eq!(decoded.len(), 2);
    assert_eq!(decoded[0].buffer().get_pixel(0, 0).0, [200, 0, 0, 255]);
    assert_eq!(decoded[0].buffer().get_pixel(3, 0).0, [0, 0, 0, 0]);
    assert_eq!(decoded[1].buffer().get_pixel(0, 0).0, [200, 0, 0, 255]);
    assert_eq!(decoded[1].buffer().get_pixel(3, 0).0, [0, 0, 200, 255]);
}

#[test]
fn webp_lossy_and_alpha_paths_never_reach_the_unbounded_decoder() {
    // Header only: decoding this VP8 keyframe would allocate from its inner
    // 16383x16383 dimensions. Every fixture must fail PREflight; none is passed
    // directly to any WebP decoder, even in a test.
    let vp8 = webp_test_chunk(*b"VP8 ", b"\x10\0\0\x9d\x01\x2a\xff\x3f\xff\x3f");
    for source in [
        webp_test_riff(&[vp8.clone()]),
        webp_test_riff(&[webp_test_extended(1, 1, 0), vp8.clone()]),
        webp_test_riff(&[
            webp_test_extended(1, 1, 0x12),
            webp_test_chunk(*b"ANIM", &[0; 6]),
            webp_test_frame(1, 1, 0, 0, vp8.clone()),
        ]),
        webp_test_riff(&[
            webp_test_extended(1, 1, 0x10),
            webp_test_chunk(*b"ALPH", &[0xff; 4]),
            vp8,
        ]),
    ] {
        assert_eq!(webp_plan(&source), Err(Error::UnsupportedImage));
        assert_eq!(
            check_image(b"risk.webp", &source),
            Err(Error::UnsupportedImage)
        );
    }
}

#[test]
fn webp_inner_dimensions_are_verified_for_static_and_every_animation_frame_before_decode() {
    let huge = webp_test_chunk(*b"VP8L", &webp_test_lossless_prefix(16384, 16384, &[0]));
    let small = webp_test_chunk(*b"VP8L", &webp_test_lossless(1, 1, [1, 2, 3, 255]));
    for source in [
        webp_test_riff(&[webp_test_extended(1, 1, 0x10), huge.clone()]),
        webp_test_riff(&[
            webp_test_extended(1, 1, 0x12),
            webp_test_chunk(*b"ANIM", &[0; 6]),
            webp_test_frame(1, 1, 0, 0, small),
            webp_test_frame(1, 1, 0, 0, huge),
        ]),
    ] {
        assert_eq!(webp_plan(&source), Err(Error::InvalidImage));
        assert_eq!(check_image(b"risk.webp", &source), Err(Error::InvalidImage));
    }
}

#[test]
fn webp_entropy_groups_and_complex_transform_images_are_explicitly_unsupported() {
    // Prefix stops before potentially unbounded meta-Huffman allocation.
    let meta = webp_test_lossless_prefix(1, 1, &[0b100]);
    let mut transform = WebpTestBits::default();
    transform.write(1, 1); // predictor transform
    transform.write(0, 2);
    transform.write(0, 3); // 4x4 blocks
    transform.write(0, 1); // no color cache
    transform.write(0, 1); // non-simple Huffman code: not an admitted constant image
    for payload in [meta, webp_test_lossless_prefix(1, 1, &transform.bytes)] {
        let source = webp_test_riff(&[webp_test_chunk(*b"VP8L", &payload)]);
        assert_eq!(webp_plan(&source), Err(Error::UnsupportedImage));
        assert_eq!(
            check_image(b"complex.webp", &source),
            Err(Error::UnsupportedImage)
        );
    }
}

#[test]
fn webp_canvas_peak_and_animation_work_are_admitted_before_pixel_allocation() {
    for (width, height) in [(8193, 1), (4096, 4096)] {
        let source = webp_test_riff(&[webp_test_chunk(
            *b"VP8L",
            &webp_test_lossless(width, height, [0; 4]),
        )]);
        assert_eq!(webp_plan(&source), Err(Error::Budget));
        assert_eq!(check_image(b"budget.webp", &source), Err(Error::Budget));
    }
    for (side, count) in [(1, 33), (1024, 16)] {
        let frame = webp_test_frame(
            side,
            side,
            0,
            0,
            webp_test_chunk(*b"VP8L", &webp_test_lossless(side, side, [0; 4])),
        );
        let mut chunks = vec![
            webp_test_extended(side, side, 0x12),
            webp_test_chunk(*b"ANIM", &[0; 6]),
        ];
        chunks.extend(std::iter::repeat_n(frame, count));
        let source = webp_test_riff(&chunks);
        assert_eq!(webp_plan(&source), Err(Error::Budget));
        assert_eq!(check_image(b"budget.webp", &source), Err(Error::Budget));
    }
    let small = WebpPlan {
        width: 2048,
        height: 2048,
        animated: false,
        frames: 1,
        transform_bytes: 0,
    };
    assert_eq!(small.budget(MAX_IMAGE), Ok(()));
    let mut larger = small;
    larger.width = 2300;
    larger.height = 2300;
    assert_eq!(larger.budget(MAX_IMAGE), Err(Error::Budget));
}

#[test]
fn malformed_webp_containers_cannot_hide_chunks_or_use_decoder_tolerance() {
    let payload = webp_test_lossless(1, 1, [10, 20, 30, 255]);
    let image = webp_test_chunk(*b"VP8L", &payload);
    let valid = webp_test_riff(&[image.clone()]);
    let mut bad_size = valid.clone();
    bad_size[4..8].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut trailing = valid.clone();
    trailing.push(0);
    let mut reserved = webp_test_extended(1, 1, 0x10);
    reserved[9] = 1;
    let mut outside = webp_test_frame(1, 1, 2, 0, image.clone());
    outside[23] = 0x80;
    for source in [
        bad_size,
        trailing,
        webp_test_riff(&[image.clone(), image.clone()]),
        webp_test_riff(&[reserved, image.clone()]),
        webp_test_riff(&[
            webp_test_extended(1, 1, 0x12),
            webp_test_chunk(*b"ANIM", &[0; 6]),
            outside,
        ]),
        webp_test_riff(&[webp_test_extended(1, 1, 0x18), image.clone()]), // missing advertised EXIF
        webp_test_riff(&[
            webp_test_extended(1, 1, 0x10),
            webp_test_chunk(*b"EXIF", &[0]),
            image,
        ]),
    ] {
        assert_eq!(webp_plan(&source), Err(Error::InvalidImage));
        assert_eq!(check_image(b"bad.webp", &source), Err(Error::InvalidImage));
    }
    let mut bad_padding = webp_test_chunk(*b"VP8L", &webp_test_lossless_prefix(1, 1, &[0, 0]));
    *bad_padding.last_mut().unwrap() = 1;
    assert_eq!(
        webp_plan(&webp_test_riff(&[bad_padding])),
        Err(Error::InvalidImage)
    );
}

#[test]
fn admitted_webp_still_requires_complete_real_decoding_and_retains_cancellation() {
    let mut payload = webp_test_lossless(1, 1, [10, 20, 30, 255]);
    payload.truncate(7); // admitted prefix, incomplete pixel-code trees
    let source = webp_test_riff(&[webp_test_chunk(*b"VP8L", &payload)]);
    assert!(webp_plan(&source).is_ok());
    assert_eq!(
        check_image(b"truncated.webp", &source),
        Err(Error::InvalidImage)
    );

    let valid = fixture(ImageFormat::WebP);
    crate::speech::with_cancel(Arc::new(|| true), || {
        assert_eq!(check_image(b"cancel.webp", &valid), Err(Error::Cancelled));
    });
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    crate::speech::with_cancel(
        Arc::new(move || observed.fetch_add(1, Ordering::SeqCst) >= 12),
        || {
            assert_eq!(check_image(b"cancel.webp", &valid), Err(Error::Cancelled));
        },
    );
    assert!(calls.load(Ordering::SeqCst) > 12);
}

#[test]
fn oversized_dimensions_and_animated_frame_budget_are_checked() {
    let rgba = vec![255; 8193 * 4];
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(&rgba, 8193, 1, image::ExtendedColorType::Rgba8)
        .unwrap();
    assert_eq!(check_image(b"wide.png", &png), Err(Error::Budget));
    let mut gif = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut gif);
        for _ in 0..33 {
            encoder
                .encode_frame(image::Frame::new(image::RgbaImage::from_pixel(
                    1,
                    1,
                    image::Rgba([0, 0, 0, 255]),
                )))
                .unwrap();
        }
    }
    assert_eq!(check_image(b"many.gif", &gif), Err(Error::Budget));
}

#[test]
fn cancelled_image_decoding_cannot_be_reported_as_valid_or_invalid() {
    let bytes = fixture(ImageFormat::Png);
    crate::speech::with_cancel(Arc::new(|| true), || {
        assert_eq!(check_image(b"image.png", &bytes), Err(Error::Cancelled))
    });
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    crate::speech::with_cancel(
        Arc::new(move || observed.fetch_add(1, Ordering::SeqCst) >= 3),
        || assert_eq!(check_image(b"image.png", &bytes), Err(Error::Cancelled)),
    );
}

#[test]
fn self_contained_vector_svg_reuses_existing_policy_and_rejects_external_content() {
    let source=br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 80 40"><defs><linearGradient id="g"/></defs><style>.a{fill:url(#g)}</style><rect class="a" width="80" height="40"/></svg>"##;
    assert_eq!(check_image(b"diagram.SVG", source), Ok(json!({"ok":true})));
    for source in [
        r#"<svg><image href="https://example.invalid/a.png"/></svg>"#,
        r#"<svg><use href="file:///not-authorized"/></svg>"#,
        r#"<svg><style>@import 'https://example.invalid/a.css';</style></svg>"#,
        r#"<svg onload="run()"/>"#,
        r#"<svg><script>run()</script></svg>"#,
        r#"<!DOCTYPE svg><svg/>"#,
    ] {
        assert_eq!(
            check_image(b"unsafe.svg", source.as_bytes()),
            Err(Error::InvalidImage),
            "{source}"
        );
    }
    for source in [
        r#"<svg><image href="data:image/png;base64,AAAA"/></svg>"#,
        r##"<svg><feImage href="#local"/></svg>"##,
        r#"<svg><use href="data:image/png;base64,AAAA"/></svg>"#,
    ] {
        assert_eq!(
            check_image(b"embedded.svg", source.as_bytes()),
            Err(Error::UnsupportedImage),
            "{source}"
        );
    }
    assert_eq!(
        check_image(b"large.svg", &vec![b' '; 4 * 1024 * 1024 + 1]),
        Err(Error::Budget)
    );
}

#[test]
fn svg_cancellation_remains_a_cancellation_error() {
    crate::speech::with_cancel(Arc::new(|| true), || {
        assert_eq!(
            check_image(b"diagram.svg", b"<svg/>"),
            Err(Error::Cancelled)
        )
    });
    let source = format!(
        "<svg>{}</svg>",
        "<rect width=\"1\" height=\"1\"/>".repeat(50)
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let observed = calls.clone();
    crate::speech::with_cancel(
        Arc::new(move || observed.fetch_add(1, Ordering::SeqCst) >= 8),
        || {
            assert_eq!(
                check_image(b"diagram.svg", source.as_bytes()),
                Err(Error::Cancelled)
            )
        },
    );
}

unsafe fn reply(pointer: *mut std::ffi::c_char) -> Value {
    assert!(!pointer.is_null());
    let value = serde_json::from_slice(unsafe { CStr::from_ptr(pointer) }.to_bytes()).unwrap();
    unsafe { super::super::readmd_kernel_free(pointer) };
    value
}
#[test]
fn byte_abi_returns_unicode_json_without_paths_or_a_running_kernel() {
    let bytes = b"![x](../images/%F0%9F%8D%8E.png)";
    let value = unsafe {
        reply(super::super::readmd_kernel_import_references(
            bytes.as_ptr(),
            bytes.len(),
            None,
            std::ptr::null_mut(),
        ))
    };
    assert_eq!(
        value,
        json!({"ok":true,"relative_images":[["..","images","🍎.png"]],"remote_images":0})
    );
    let value = unsafe {
        reply(super::super::readmd_kernel_import_references(
            std::ptr::null(),
            1,
            None,
            std::ptr::null_mut(),
        ))
    };
    assert_eq!(
        value,
        json!({"ok":false,"error_code":"directory_import_analysis_failed"})
    );
    unsafe extern "C" fn cancel(_: *mut std::ffi::c_void) -> i32 {
        1
    }
    let value = unsafe {
        reply(super::super::readmd_kernel_import_references(
            bytes.as_ptr(),
            bytes.len(),
            Some(cancel),
            std::ptr::null_mut(),
        ))
    };
    assert_eq!(
        value,
        json!({"ok":false,"error_code":"directory_import_cancelled"})
    );
    let png = fixture(ImageFormat::Png);
    let name = "紅圖.png";
    let value = unsafe {
        reply(super::super::readmd_kernel_check_import_image(
            name.as_ptr(),
            name.len(),
            png.as_ptr(),
            png.len(),
            None,
            std::ptr::null_mut(),
        ))
    };
    assert_eq!(value, json!({"ok":true}));
}
