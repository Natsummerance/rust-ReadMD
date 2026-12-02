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

#[test]
fn webp_is_refused_before_any_decoder_can_allocate_from_untrusted_inner_dimensions() {
    let valid = fixture(ImageFormat::WebP);
    assert_eq!(
        check_image(b"valid.webp", &valid),
        Err(Error::UnsupportedImage)
    );
    // VP8X canvas 1x1 plus a contradictory 16383x16383 VP8 keyframe header.
    // This fixture is ONLY passed through the unconditional unsupported gate;
    // no WebP decoder or malicious allocation path is called by this test.
    let mut contradictory=b"RIFF\x28\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00VP8 \x0a\x00\x00\x00\x10\x00\x00\x9d\x01\x2a\xff\x3f\xff\x3f".to_vec();
    contradictory.resize(48, 0);
    assert_eq!(
        check_image(b"contradictory.WEBP", &contradictory),
        Err(Error::UnsupportedImage)
    );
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
