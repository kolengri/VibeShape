use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, imageops::FilterType};

use crate::{Error, HeightMap, MAX_IMAGE_DIMENSION};

/// Decode a local PNG, JPEG or WebP to bounded grayscale before storing image intent.
pub fn decode_height_map(bytes: &[u8]) -> Result<HeightMap, Error> {
    const MAX_PIXELS: u64 = 16_777_216;
    let format_error = || Error::Layer("Choose a PNG, JPEG, or WebP image up to 8 MiB");
    let decode_error = |_| Error::Layer("The relief image could not be decoded");
    if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
        return Err(format_error());
    }
    let format = image::guess_format(bytes).map_err(|_| format_error())?;
    if !matches!(
        format,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP
    ) {
        return Err(format_error());
    }
    let mut limits = Limits::default();
    limits.max_image_width = Some(16_384);
    limits.max_image_height = Some(16_384);
    limits.max_alloc = Some(96 * 1024 * 1024);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(decode_error)?;
    let (width, height) = decoder.dimensions();
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(Error::Layer(
            "The relief image exceeds 16,777,216 source pixels",
        ));
    }
    let image = DynamicImage::from_decoder(decoder).map_err(decode_error)?;
    let factor = (MAX_IMAGE_DIMENSION as f64 / f64::from(width.max(height))).min(1.0);
    let output_size = |n: u32| (f64::from(n) * factor).round().max(1.0) as u16;
    let output = [output_size(width), output_size(height)];
    let image = if factor < 1.0 {
        image.resize_exact(
            u32::from(output[0]),
            u32::from(output[1]),
            FilterType::Triangle,
        )
    } else {
        image
    };
    let pixels = image
        .to_rgba8()
        .pixels()
        .map(|pixel| {
            let [red, green, blue, alpha] = pixel.0.map(f64::from);
            ((0.2126 * red + 0.7152 * green + 0.0722 * blue) * alpha / 255.0).round() as u8
        })
        .collect();
    Ok(HeightMap::Image {
        width: output[0],
        height: output[1],
        pixels,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};

    #[test]
    fn grayscale_height_respects_alpha_and_bounds() {
        let mut bytes = Cursor::new(Vec::new());
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(512, 16, Rgba([255, 255, 255, 128])))
            .write_to(&mut bytes, ImageFormat::Png)
            .unwrap();
        let map = decode_height_map(&bytes.into_inner()).unwrap();
        let HeightMap::Image {
            width,
            height,
            pixels,
        } = map
        else {
            panic!("expected image")
        };
        assert_eq!((width, height), (256, 8));
        assert!(pixels.iter().all(|pixel| *pixel == 128));
        assert!(decode_height_map(b"I am not an image").is_err());
    }
}
