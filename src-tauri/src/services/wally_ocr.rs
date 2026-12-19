// Copyright (c) 2026-27 tectune.in. All rights reserved.
// SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial

//! Windows-only in-memory image OCR. Never installs languages or calls a service.

use super::{AppError, MAX_ROWS, MAX_TEXT, error, invalid, limit_error};
use windows::{
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode, SoftwareBitmap,
    },
    Media::Ocr::{OcrEngine, OcrLine},
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
};

const MAX_SIDE: u32 = 4096;
const MAX_PIXELS: u64 = 12_000_000;

pub(super) fn recognize(bytes: &[u8], png: bool) -> Result<Vec<String>, AppError> {
    // This synchronous interface may be called from an STA. Give WinRT async
    // completion a separate MTA instead of waiting inside that apartment.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .spawn_scoped(scope, || {
                let _apartment = Apartment::init().map_err(|_| unavailable())?;
                recognize_image(bytes, png)
            })
            .map_err(|_| unavailable())?
            .join()
            .map_err(|_| unavailable())?
    })
}

struct Apartment;

impl Apartment {
    fn init() -> windows::core::Result<Self> {
        // SAFETY: The caller holds the guard on this thread for the lifetime of
        // all WinRT objects it uses. Every successful init needs one uninit.
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: Drop occurs on the same thread as the successful init.
        unsafe { RoUninitialize() };
    }
}

fn unavailable() -> AppError {
    error(
        "OCR_UNAVAILABLE",
        "Windows OCR could not start. Check that this installation supports Windows OCR, or use a text export.",
    )
}

fn engine() -> Result<OcrEngine, AppError> {
    if let Ok(engine) = OcrEngine::TryCreateFromUserProfileLanguages() {
        return Ok(engine);
    }
    let languages = OcrEngine::AvailableRecognizerLanguages().map_err(|_| unavailable())?;
    if languages.Size().map_err(|_| unavailable())? == 0 {
        return Err(error(
            "OCR_UNAVAILABLE",
            "No Windows OCR recognition language is installed. Install a matching OCR language in Windows Settings, or use a text export.",
        ));
    }
    for language in languages {
        if let Ok(engine) = OcrEngine::TryCreateFromLanguage(&language) {
            return Ok(engine);
        }
    }
    Err(unavailable())
}

fn check_dimensions(width: u32, height: u32, native_limit: u32) -> Result<(), AppError> {
    if width == 0 || height == 0 {
        return Err(invalid("The image has invalid dimensions."));
    }
    let side_limit = MAX_SIDE.min(native_limit);
    if width > side_limit
        || height > side_limit
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(invalid(
            "The scan has too many pixels for local OCR. Resize the image and try again.",
        ));
    }
    Ok(())
}

fn decode(bytes: &[u8], png: bool, native_limit: u32) -> Result<SoftwareBitmap, AppError> {
    let bad_image = |_| invalid("The PNG or JPEG image could not be decoded.");
    let stream = InMemoryRandomAccessStream::new().map_err(bad_image)?;
    let writer = DataWriter::CreateDataWriter(&stream).map_err(bad_image)?;
    writer.WriteBytes(bytes).map_err(bad_image)?;
    let stored = writer
        .StoreAsync()
        .and_then(|op| op.join())
        .map_err(bad_image)?;
    if stored as usize != bytes.len() {
        return Err(invalid("The PNG or JPEG image could not be read in full."));
    }
    writer.DetachStream().map_err(bad_image)?;
    stream.Seek(0).map_err(bad_image)?;
    // Use only the explicitly requested built-in decoder; do not discover other codecs.
    let id = if png {
        BitmapDecoder::PngDecoderId()
    } else {
        BitmapDecoder::JpegDecoderId()
    }
    .map_err(bad_image)?;
    let decoder = BitmapDecoder::CreateWithIdAsync(id, &stream)
        .and_then(|op| op.join())
        .map_err(bad_image)?;
    // These are metadata reads. Enforce both caps before allocating decoded pixels.
    check_dimensions(
        decoder.PixelWidth().map_err(bad_image)?,
        decoder.PixelHeight().map_err(bad_image)?,
        native_limit,
    )?;
    check_dimensions(
        decoder.OrientedPixelWidth().map_err(bad_image)?,
        decoder.OrientedPixelHeight().map_err(bad_image)?,
        native_limit,
    )?;
    let transform = BitmapTransform::new().map_err(bad_image)?;
    decoder
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .and_then(|op| op.join())
        .map_err(bad_image)
}

fn recognize_image(bytes: &[u8], png: bool) -> Result<Vec<String>, AppError> {
    let engine = engine()?;
    let native_limit = OcrEngine::MaxImageDimension().map_err(|_| unavailable())?;
    let bitmap = decode(bytes, png, native_limit)?;
    let recognition_failed =
        |_| invalid("Windows OCR could not read the image. Try a clearer scan.");
    let result = engine
        .RecognizeAsync(&bitmap)
        .and_then(|op| op.join())
        .map_err(recognition_failed)?;
    let lines = result.Lines().map_err(recognition_failed)?;
    let count = lines.Size().map_err(recognition_failed)?;
    if count as usize > MAX_ROWS {
        return Err(limit_error());
    }
    let mut recognized = Vec::with_capacity(count as usize);
    let mut remaining = MAX_TEXT;
    for index in 0..count {
        let line = lines.GetAt(index).map_err(recognition_failed)?;
        let text = line_text(&line, remaining)?;
        remaining = remaining.checked_sub(text.len()).ok_or_else(limit_error)?;
        recognized.push(text);
    }
    Ok(recognized)
}

fn line_text(line: &OcrLine, remaining: usize) -> Result<String, AppError> {
    let bad_line = |_| invalid("Windows OCR returned an unreadable line.");
    let original = line.Text().map_err(bad_line)?;
    if original.len() > remaining {
        return Err(limit_error());
    }
    let words = line.Words().map_err(bad_line)?;
    let count = words.Size().map_err(bad_line)?;
    if count > 512 {
        return Err(limit_error());
    }
    let mut separated = String::new();
    let mut previous: Option<(f32, f32)> = None;
    let mut has_column_gap = false;
    for index in 0..count {
        let word = words.GetAt(index).map_err(bad_line)?;
        let word_text = word.Text().map_err(bad_line)?;
        if word_text.len() > remaining {
            return Err(limit_error());
        }
        let rect = word.BoundingRect().map_err(bad_line)?;
        if let Some((right, height)) = previous {
            // Preserve obvious spaces between columns for the existing table parser.
            // Use the engine's original text on ordinary lines (including CJK text).
            if rect.X - right > 1.5 * height.max(rect.Height) {
                separated.push('\t');
                has_column_gap = true;
            } else {
                separated.push(' ');
            }
        }
        separated.push_str(&word_text.to_string_lossy());
        if separated.len() > remaining {
            return Err(limit_error());
        }
        previous = Some((rect.X + rect.Width, rect.Height));
    }
    if has_column_gap {
        Ok(separated)
    } else {
        Ok(original.to_string_lossy())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::{Graphics::Imaging::BitmapEncoder, Storage::Streams::DataReader};

    // A high-contrast synthetic invoice-number label, scaled up from 5×7 glyphs.
    fn invoice_image(png: bool) -> Vec<u8> {
        let _apartment = Apartment::init().unwrap();
        let glyphs: [([u8; 7], u32); 16] = [
            ([14, 4, 4, 4, 4, 4, 14], 6),      // I
            ([17, 25, 25, 21, 19, 19, 17], 6), // N
            ([17, 17, 17, 17, 17, 10, 4], 6),  // V
            ([14, 17, 17, 17, 17, 17, 14], 6), // O
            ([14, 4, 4, 4, 4, 4, 14], 6),      // I
            ([14, 17, 16, 16, 16, 17, 14], 6), // C
            ([31, 16, 16, 30, 16, 16, 31], 6), // E
            ([0; 7], 3),
            ([17, 25, 25, 21, 19, 19, 17], 6), // N
            ([14, 17, 17, 17, 17, 17, 14], 6), // O
            ([0, 0, 4, 4, 0, 4, 4], 4),        // :
            ([0; 7], 3),
            ([4, 12, 4, 4, 4, 4, 14], 6),  // 1
            ([14, 17, 1, 2, 4, 8, 31], 6), // 2
            ([30, 1, 1, 14, 1, 1, 30], 6), // 3
            ([2, 6, 10, 18, 31, 2, 2], 6), // 4
        ];
        let (width, height, scale) = (600, 120, 6);
        let mut pixels = vec![255; (width * height * 4) as usize];
        let mut origin = 30;
        for (rows, advance) in glyphs {
            for (y, row) in rows.into_iter().enumerate() {
                for x in 0..5 {
                    if row & (16 >> x) == 0 {
                        continue;
                    }
                    for dy in 0..scale {
                        for dx in 0..scale {
                            let offset =
                                (((34 + y as u32 * scale + dy) * width + origin + x * scale + dx)
                                    * 4) as usize;
                            pixels[offset..offset + 3].fill(0);
                        }
                    }
                }
            }
            origin += advance * scale;
        }
        let stream = InMemoryRandomAccessStream::new().unwrap();
        let id = if png {
            BitmapEncoder::PngEncoderId()
        } else {
            BitmapEncoder::JpegEncoderId()
        }
        .unwrap();
        let encoder = BitmapEncoder::CreateAsync(id, &stream)
            .unwrap()
            .join()
            .unwrap();
        encoder
            .SetPixelData(
                BitmapPixelFormat::Bgra8,
                BitmapAlphaMode::Ignore,
                width,
                height,
                96.,
                96.,
                &pixels,
            )
            .unwrap();
        encoder.FlushAsync().unwrap().join().unwrap();
        let size = stream.Size().unwrap() as u32;
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).unwrap()).unwrap();
        assert_eq!(reader.LoadAsync(size).unwrap().join().unwrap(), size);
        let mut bytes = vec![0; size as usize];
        reader.ReadBytes(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn windows_image_fixture_decodes_and_checks_limits() {
        let _apartment = Apartment::init().unwrap();
        assert!(check_dimensions(4096, 4096, MAX_SIDE).is_err());
        assert!(check_dimensions(0, 200, MAX_SIDE).is_err());
        for png in [true, false] {
            let bytes = invoice_image(png);
            assert!(decode(&bytes, png, 512).is_err());
            let bitmap = decode(&bytes, png, MAX_SIDE).unwrap();
            assert_eq!(bitmap.PixelWidth().unwrap(), 600);
            assert_eq!(bitmap.PixelHeight().unwrap(), 120);
        }
    }

    #[test]
    fn windows_ocr_invoice_fixture_when_english_is_installed() {
        let _apartment = Apartment::init().unwrap();
        if !engine().is_ok_and(|engine| {
            engine
                .RecognizerLanguage()
                .and_then(|language| language.LanguageTag())
                .is_ok_and(|tag| tag.to_string_lossy().starts_with("en"))
        }) {
            eprintln!("OCR recognition fixture skipped: Windows OCR with English is unavailable.");
            return;
        }
        for (png, name) in [(true, "invoice.png"), (false, "invoice.jpeg")] {
            let invoice = super::super::extract(name, &invoice_image(png)).unwrap();
            assert_eq!(invoice.invoice_number.as_deref(), Some("1234"));
        }
    }
}
