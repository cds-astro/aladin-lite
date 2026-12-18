use crate::downloader::query;
use crate::renderable::hips::FitsParams;
use crate::renderable::CreatorDid;
use al_core::image::fits::FitsImage;
use al_core::image::ImageType;
use al_core::texture::format::PixelType;
use fitsrs::hdu::header::{Bitpix, ValueMap};

use super::{Request, RequestType};
use crate::downloader::QueryId;
pub struct AllskyRequest {
    pub hips_cdid: CreatorDid,
    pub url: Url,
    //pub depth_tile: u8,
    pub id: QueryId,
    pub channel: Option<u32>,

    pub request: Request<Vec<ImageType>>,
    // BSCALE, BZERO and BLANK of a FITS allsky, known once its header is parsed
    pub(crate) fits_params: Rc<Cell<Option<FitsParams>>>,
}

impl AllskyRequest {
    pub fn missing(&self) -> bool {
        self.request.data.borrow().is_none()
    }
}

impl From<AllskyRequest> for RequestType {
    fn from(request: AllskyRequest) -> Self {
        RequestType::Allsky(request)
    }
}

use super::Url;
use std::cell::Cell;
use std::rc::Rc;

use wasm_bindgen_futures::JsFuture;
use web_sys::{AbortSignal, RequestCredentials, RequestInit, Response};

use al_core::{image::raw::ImageBuffer, texture::pixel::Pixel};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;

async fn query_allsky(
    url: &str,
    credentials: RequestCredentials,
    signal: AbortSignal,
) -> Result<ImageBuffer<RGBA8U>, JsValue> {
    let image = super::query_html_image(url, credentials, &signal).await?;

    // The image has been received here
    let document = web_sys::window().unwrap_abort().document().unwrap_abort();
    let canvas = document
        .create_element("canvas")?
        .dyn_into::<web_sys::HtmlCanvasElement>()?;
    canvas.set_width(image.width());
    canvas.set_height(image.height());
    let context = canvas
        .get_context("2d")?
        .unwrap_abort()
        .dyn_into::<web_sys::CanvasRenderingContext2d>()?;
    context.draw_image_with_html_image_element(&image, 0.0, 0.0)?;

    let w = image.width();
    let h = image.height();
    let image_data = context.get_image_data(0.0, 0.0, w as f64, h as f64)?;

    let raw_bytes = image_data.data();

    Ok(ImageBuffer::from_raw_bytes(raw_bytes.0, w, h))
}

impl From<query::Allsky> for AllskyRequest {
    // Create a tile request associated to a HiPS
    fn from(query: query::Allsky) -> Self {
        let query::Allsky {
            format,
            tile_size,
            url,
            hips_cdid,
            allsky_tile_size,
            id,
            credentials,
            mode,
            channel: slice,
        } = query;

        //let depth_tile = crate::math::utils::log_2_unchecked(texture_size / tile_size) as u8;
        let channel = format.get_pixel_format();
        let url_clone = url.clone();
        let fits_params = Rc::new(Cell::new(None));
        let fits_params_cloned = fits_params.clone();

        let request = Request::new_abortable(async move |signal| {
            match channel {
                PixelType::RGB8U => {
                    let allsky = query_allsky(&url_clone, credentials, signal).await?;

                    let allsky_tiles =
                        handle_allsky_file::<RGBA8U>(allsky, allsky_tile_size, tile_size)?
                            .map(|image| {
                                let ImageBuffer { data, size } = image;
                                let data = data
                                    .iter()
                                    .enumerate()
                                    .filter(|&(i, _)| i % 4 != 3)
                                    .map(|(_, v)| *v)
                                    .collect::<Vec<_>>();

                                let image = ImageBuffer::new(
                                    data.into_boxed_slice(),
                                    size.0,
                                    size.1,
                                    size.2,
                                );

                                ImageType::RawRgb8u { image }
                            })
                            .collect();

                    Ok(allsky_tiles)
                }
                PixelType::RGBA8U => {
                    let allsky = query_allsky(&url_clone, credentials, signal).await?;

                    let allsky_tiles = handle_allsky_file(allsky, allsky_tile_size, tile_size)?
                        .map(|image| ImageType::RawRgba8u { image })
                        .collect();

                    Ok(allsky_tiles)
                }
                _ => {
                    let mut opts = RequestInit::new();
                    opts.method("GET");
                    opts.mode(mode);
                    opts.credentials(credentials);
                    opts.signal(Some(&signal));
                    let window = web_sys::window().unwrap_abort();

                    let request = web_sys::Request::new_with_str_and_init(&url_clone, &opts)?;
                    let resp_value = JsFuture::from(window.fetch_with_request(&request)).await?;
                    // `resp_value` is a `Response` object.
                    debug_assert!(resp_value.is_instance_of::<Response>());
                    let resp: Response = resp_value.dyn_into()?;
                    // See https://github.com/MattiasBuelens/wasm-streams/blob/f6dacf58a8826dc67923ab4a3bae87635690ca64/examples/fetch_as_stream.rs#L25-L33
                    /*let raw_body = resp.body().ok_or(JsValue::from_str("Cannot extract readable stream"))?;
                    let body = ReadableStream::from_raw(raw_body.dyn_into()?);

                    // Convert the JS ReadableStream to a Rust stream
                    let mut reader = body.try_into_async_read().map_err(|_| JsValue::from_str("readable stream locked"))?;*/

                    let buf = JsFuture::from(resp.array_buffer()?).await?;
                    let raw_bytes = js_sys::Uint8Array::new(&buf).to_vec();

                    let fits = &FitsImage::from_raw_bytes(raw_bytes.as_slice())?[0];
                    let FitsImage {
                        raw_bytes,
                        bitpix,
                        width,
                        height,
                        bscale,
                        bzero,
                        blank,
                        header,
                        ..
                    } = fits;
                    let size = (*width, *height);
                    let restored;
                    let (raw_bytes, size) = match allsky_trim(header, size)
                        .map_err(|error| JsValue::from_str(&error))?
                    {
                        Some(trim) => {
                            restored = fits.untrimmed(trim.offset, trim.full_size)?;
                            (restored.as_slice(), trim.full_size)
                        }
                        None => (raw_bytes.as_ref(), size),
                    };
                    fits_params_cloned.set(Some(FitsParams {
                        bscale: *bscale,
                        bzero: *bzero,
                        blank: *blank,
                    }));
                    match bitpix {
                        Bitpix::U8 => {
                            Ok(
                                handle_allsky_fits(raw_bytes, size, tile_size, allsky_tile_size)?
                                    .map(|image| ImageType::RawR8ui { image })
                                    .collect(),
                            )
                        }
                        Bitpix::I16 => {
                            Ok(
                                handle_allsky_fits(raw_bytes, size, tile_size, allsky_tile_size)?
                                    .map(|image| ImageType::RawR16i { image })
                                    .collect(),
                            )
                        }
                        Bitpix::I32 => {
                            Ok(
                                handle_allsky_fits(raw_bytes, size, tile_size, allsky_tile_size)?
                                    .map(|image| ImageType::RawR32i { image })
                                    .collect(),
                            )
                        }
                        Bitpix::I64 => {
                            let raw_bytes = i64_be_to_i32_be(raw_bytes);
                            Ok(
                                handle_allsky_fits(&raw_bytes, size, tile_size, allsky_tile_size)?
                                    .map(|image| ImageType::RawR32i { image })
                                    .collect(),
                            )
                        }
                        Bitpix::F32 => {
                            Ok(
                                handle_allsky_fits(raw_bytes, size, tile_size, allsky_tile_size)?
                                    .map(|image| ImageType::RawRgba8u { image })
                                    .collect(),
                            )
                        }
                        Bitpix::F64 => {
                            let raw_bytes = f64_be_to_f32_be(raw_bytes);
                            Ok(
                                handle_allsky_fits(&raw_bytes, size, tile_size, allsky_tile_size)?
                                    .map(|image| ImageType::RawRgba8u { image })
                                    .collect(),
                            )
                        }
                    }
                }
            }
        });

        let request = request.expect("Abort controller could not be initialized");

        Self {
            id,
            hips_cdid,
            url,
            request,
            channel: slice,
            fits_params,
        }
    }
}

use al_core::image::raw::ImageBufferView;
use al_core::texture::format::TextureFormat;
fn handle_allsky_file<F: TextureFormat>(
    image: ImageBuffer<F>,
    allsky_tile_size: i32,
    tile_size: i32,
) -> Result<impl Iterator<Item = ImageBuffer<F>>, JsValue> {
    let d3_tile_allsky_size = std::cmp::min(tile_size, 64);
    // HiPS 1.0 lets the producer reduce the Allsky cells to any power of two:
    // read the cell size from the image and bring it to the size used here.
    let cell_size =
        allsky_cell_size(image.width(), image.height()).map_err(|e| JsValue::from_str(&e))?;
    let image = resample_allsky_cells(image, cell_size, d3_tile_allsky_size as u32);

    let mut src_idx = 0;
    let tiles = (0..12).map(move |_| {
        let mut base_tile = ImageBuffer::<F>::allocate(
            &F::P::BLACK,
            allsky_tile_size as u32,
            allsky_tile_size as u32,
        );
        for idx_tile in 0..64 {
            let (x, y) = crate::utils::unmortonize(idx_tile as u64);
            let dx = x * (d3_tile_allsky_size as u32);
            let dy = y * (d3_tile_allsky_size as u32);

            let sx = (src_idx % 27) * d3_tile_allsky_size;
            let sy = (src_idx / 27) * d3_tile_allsky_size;
            let s = ImageBufferView {
                x: sx,
                y: sy,
                w: d3_tile_allsky_size,
                h: d3_tile_allsky_size,
            };
            let d = ImageBufferView {
                x: dx as i32,
                y: dy as i32,
                w: d3_tile_allsky_size,
                h: d3_tile_allsky_size,
            };

            base_tile.tex_sub(&image, &s, &d);

            src_idx += 1;
        }

        base_tile
    });

    Ok(tiles)
}

/// Converts the big-endian BITPIX 64 values of a FITS data unit to
/// big-endian i32 values (truncating, as for the tiles), the byte order
/// the BITPIX 32 path passes on.
fn i64_be_to_i32_be(raw_bytes: &[u8]) -> Vec<u8> {
    raw_bytes
        .as_chunks::<8>()
        .0
        .iter()
        .flat_map(|bytes| (i64::from_be_bytes(*bytes) as i32).to_be_bytes())
        .collect()
}

/// Converts the big-endian BITPIX -64 values of a FITS data unit to
/// big-endian f32 values, the byte order the BITPIX -32 path passes on.
fn f64_be_to_f32_be(raw_bytes: &[u8]) -> Vec<u8> {
    raw_bytes
        .as_chunks::<8>()
        .0
        .iter()
        .flat_map(|bytes| (f64::from_be_bytes(*bytes) as f32).to_be_bytes())
        .collect()
}

fn handle_allsky_fits<F: TextureFormat>(
    image: &[<F::P as Pixel>::Item],
    (width_allsky_px, height_allsky_px): (u32, u32),
    tile_size: i32,
    allsky_tile_size: i32,
) -> Result<impl Iterator<Item = ImageBuffer<F>>, JsValue> {
    // The fits image layout stores rows in reverse
    let reversed_rows_data = image
        .chunks(width_allsky_px as usize * F::NUM_CHANNELS)
        .rev()
        .flatten()
        .copied()
        .collect::<Vec<_>>()
        .into_boxed_slice();
    let image = ImageBuffer::<F>::new(reversed_rows_data, width_allsky_px, height_allsky_px, 1);

    let allsky_tiles_iter =
        handle_allsky_file::<F>(image, allsky_tile_size, tile_size)?.map(move |image| {
            // The GPU does a specific transformation on the UV for FITS tiles
            // We must revert this to be compatible with this GPU transformation
            let new_image_data = image
                .get_data()
                .chunks((allsky_tile_size * allsky_tile_size) as usize * F::NUM_CHANNELS)
                .flat_map(|c| {
                    c.chunks(allsky_tile_size as usize * F::NUM_CHANNELS)
                        .rev()
                        .flatten()
                })
                .cloned()
                .collect();

            ImageBuffer::<F>::new(
                new_image_data,
                allsky_tile_size as u32,
                allsky_tile_size as u32,
                1,
            )
        });

    Ok(allsky_tiles_iter)
}

/// Side in pixels of one order-3 cell of an Allsky image: the mosaic is 27 cells
/// wide and 29 cells high (HiPS 1.0, section 4.3.2), with power-of-two cells.
fn allsky_cell_size(width: u32, height: u32) -> Result<u32, String> {
    let cell = width / 27;
    if cell == 0 || !width.is_multiple_of(27) || !cell.is_power_of_two() || height < 29 * cell {
        return Err(format!(
            "Allsky image of {width}x{height} pixels is not a mosaic of 27 x 29 power-of-two cells"
        ));
    }
    Ok(cell)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AllskyTrim {
    offset: (u32, u32),
    full_size: (u32, u32),
}

// Bound the browser allocation before expanding a header's claimed dimensions. Twice the
// usual 64-pixel cell caps a 27 x 29 mosaic of 8-byte samples at 102,629,376 bytes.
const MAX_TRIMMED_ALLSKY_CELL: u32 = 128;

/// Offset and original size of an Allsky image trimmed with the keywords of the draft
/// HiPS 2.0 for FITS tiles (4.3.2): `TRIMn` is the unstored leading margin of axis n
/// (0 if absent) and `ONAXISn` the original length of that axis (`NAXISn` if absent).
/// `None` if the image is not trimmed.
fn allsky_trim(header: &ValueMap, size: (u32, u32)) -> Result<Option<AllskyTrim>, String> {
    let axis = |trim: &str, original: &str, stored: u32| -> Result<(u32, u32), String> {
        let value = |name: &str, default: u32| match header.get(name) {
            None => Ok(default),
            Some(_) => header
                .get_parsed::<u32>(name)
                .map_err(|_| format!("Allsky {name} is not a non-negative integer")),
        };
        let (offset, full) = (value(trim, 0)?, value(original, stored)?);
        if !offset.checked_add(stored).is_some_and(|end| end <= full) {
            return Err(format!("Trimmed Allsky does not fit in its {original}"));
        }
        Ok((offset, full))
    };
    let (x, width) = axis("TRIM1", "ONAXIS1", size.0)?;
    let (y, height) = axis("TRIM2", "ONAXIS2", size.1)?;
    if (width, height) == size {
        return Ok(None);
    }
    if width > 27 * MAX_TRIMMED_ALLSKY_CELL || height > 29 * MAX_TRIMMED_ALLSKY_CELL {
        return Err(format!(
            "Trimmed Allsky full size {width}x{height} is too large"
        ));
    }
    allsky_cell_size(width, height)?;
    Ok(Some(AllskyTrim {
        offset: (x, y),
        full_size: (width, height),
    }))
}

/// Nearest-neighbour resampling of an Allsky mosaic from `from` to `to` pixel cells.
fn resample_allsky_cells<F: TextureFormat>(
    image: ImageBuffer<F>,
    from: u32,
    to: u32,
) -> ImageBuffer<F> {
    if from == to {
        return image;
    }
    let (width, height) = (27 * to, 29 * to);
    let src_width = image.width() as usize;
    let n = F::NUM_CHANNELS;
    let mut data = Vec::with_capacity((width * height) as usize * n);
    for y in 0..height {
        let sy = (y * from / to) as usize;
        for x in 0..width {
            let s = (sy * src_width + (x * from / to) as usize) * n;
            data.extend_from_slice(&image.data[s..s + n]);
        }
    }
    ImageBuffer::new(data.into_boxed_slice(), width, height, 1)
}

use al_core::texture::format::RGBA8U;

use crate::Abort;

#[cfg(test)]
mod tests {
    use super::*;
    use al_core::texture::format::R16I;
    use std::ops::Range;

    fn image_bytes(size: (u32, u32), bitpix: i8, cards: &[(&str, &str)], pixels: &[u8]) -> Vec<u8> {
        let mut header = vec![
            format!("{:<8}= {:>20}", "SIMPLE", "T"),
            format!("{:<8}= {:>20}", "BITPIX", bitpix),
            format!("{:<8}= {:>20}", "NAXIS", 2),
            format!("{:<8}= {:>20}", "NAXIS1", size.0),
            format!("{:<8}= {:>20}", "NAXIS2", size.1),
        ];
        header.extend(
            cards
                .iter()
                .map(|(key, value)| format!("{key:<8}= {value:>20}")),
        );
        header.push("END".into());
        let mut fits: Vec<u8> = header
            .into_iter()
            .flat_map(|card| format!("{card:<80}").into_bytes())
            .collect();
        fits.resize(fits.len().div_ceil(2880) * 2880, b' ');
        fits.extend_from_slice(pixels);
        fits.resize(fits.len().div_ceil(2880) * 2880, 0);
        fits
    }

    // The base tiles the FITS branch of the request makes of an Allsky file.
    fn base_tiles<F: TextureFormat<P: Pixel<Item = u8>>>(bytes: &[u8]) -> Vec<Box<[u8]>> {
        let fits = &FitsImage::from_raw_bytes(bytes).ok().unwrap()[0];
        let size = (fits.width, fits.height);
        let (raw_bytes, size) = match allsky_trim(&fits.header, size).unwrap() {
            Some(trim) => (
                fits.untrimmed(trim.offset, trim.full_size).unwrap(),
                trim.full_size,
            ),
            None => (fits.raw_bytes.to_vec(), size),
        };
        handle_allsky_fits::<F>(&raw_bytes, size, 8, 64)
            .ok()
            .unwrap()
            .map(|tile| tile.data)
            .collect()
    }

    #[test]
    fn trimmed_allsky_gives_the_base_tiles_of_the_full_one() {
        // A 27 x 29 mosaic that holds data in the file columns 4..20 and rows 7..23 only
        let (cols, rows): (Range<usize>, Range<usize>) = (4..20, 7..23);
        let mosaic = |sample: &dyn Fn(Option<usize>) -> Vec<u8>, cols: &Range<usize>| {
            let pixel =
                |y, x| sample((cols.contains(&x) && rows.contains(&y)).then_some(27 * y + x));
            let full: Vec<u8> = (0..29)
                .flat_map(|y| (0..27).flat_map(move |x| pixel(y, x)))
                .collect();
            let stored: Vec<u8> = rows
                .clone()
                .flat_map(|y| cols.clone().flat_map(move |x| pixel(y, x)))
                .collect();
            (full, stored)
        };
        let size = (16, 16);
        let draft = [
            ("TRIM1", "4"),
            ("ONAXIS1", "27"),
            ("TRIM2", "7"),
            ("ONAXIS2", "29"),
        ];
        // TRIM2 counts from the first row of the file: not from the other end
        let upside_down = [draft[0], draft[1], ("TRIM2", "6"), draft[3]];

        let float = |p: Option<usize>| p.map_or(f32::NAN, |p| p as f32).to_be_bytes().to_vec();
        let (full, stored) = mosaic(&float, &cols);
        let reference = base_tiles::<RGBA8U>(&image_bytes((27, 29), -32, &[], &full));
        assert_eq!(reference.len(), 12);
        let trimmed = |cards| base_tiles::<RGBA8U>(&image_bytes(size, -32, cards, &stored));
        assert_eq!(trimmed(&draft), reference);
        assert_ne!(trimmed(&upside_down), reference);

        // Integers are filled with the raw BLANK value, whatever BSCALE and BZERO are
        let int = |p: Option<usize>| p.map_or(-123, |p| p as i16).to_be_bytes().to_vec();
        let scale = [("BLANK", "-123"), ("BSCALE", "2"), ("BZERO", "30")];
        let (full, stored) = mosaic(&int, &cols);
        let reference = base_tiles::<R16I>(&image_bytes((27, 29), 16, &scale, &full));
        let cards = [&draft[..], &scale].concat();
        assert_eq!(
            base_tiles::<R16I>(&image_bytes(size, 16, &cards, &stored)),
            reference
        );

        // An axis without keywords is not trimmed
        let (full, stored) = mosaic(&int, &(0..27));
        let reference = base_tiles::<R16I>(&image_bytes((27, 29), 16, &scale, &full));
        let cards = [&draft[2..], &scale].concat();
        assert_eq!(
            base_tiles::<R16I>(&image_bytes((27, 16), 16, &cards, &stored)),
            reference
        );
    }

    #[test]
    fn allsky_trim_reads_the_draft_keywords() {
        let size = (27, 1);
        let check = |cards| {
            let bytes = image_bytes(size, 8, cards, &[1; 27]);
            let fits = &FitsImage::from_raw_bytes(&bytes).ok().unwrap()[0];
            allsky_trim(&fits.header, size)
        };
        let trim = |y, height| {
            Ok(Some(AllskyTrim {
                offset: (0, y),
                full_size: (27, height),
            }))
        };
        assert_eq!(check(&[("TRIM2", "5"), ("ONAXIS2", "29")]), trim(5, 29));
        assert_eq!(check(&[("TRIM2", "28"), ("ONAXIS2", "29")]), trim(28, 29));
        assert_eq!(check(&[("ONAXIS2", "3712")]), trim(0, 3712));
        // Not trimmed, also with the prototype keywords of hipsgen 12.0 to 12.5: they are not read
        for cards in [
            &[][..],
            &[("TRIM1", "0"), ("TRIM2", "0")],
            &[("ONAXIS1", "27"), ("ONAXIS2", "1")],
            &[("YTRIM", "5"), ("ZNAXIS2", "29")],
        ] {
            assert_eq!(check(cards), Ok(None), "{:?}", cards);
        }
        for cards in [
            &[("TRIM2", "1")][..],
            &[("TRIM2", "-1"), ("ONAXIS2", "29")],
            &[("TRIM2", "1.5"), ("ONAXIS2", "29")],
            &[("TRIM2", "4294967295"), ("ONAXIS2", "29")],
            &[("TRIM2", "29"), ("ONAXIS2", "29")],
            &[("ONAXIS2", "0")],
            &[("ONAXIS2", "28")],
            &[("ONAXIS2", "3713")],
            &[("ONAXIS1", "28"), ("ONAXIS2", "29")],
        ] {
            assert!(check(cards).is_err(), "{:?}", cards);
        }
    }

    #[test]
    fn trimmed_tile_gets_its_blank_margins_back() {
        let tile = |size, cards: &[(&str, &str)]| {
            let bytes = image_bytes((2, 1), 8, cards, &[1, 2]);
            let fits = FitsImage::from_raw_bytes(&bytes).ok().unwrap().remove(0);
            let fits = fits.untrimmed_tile(size);
            let placed = (fits.trim1, fits.trim2, fits.width, fits.height);
            (placed, fits.raw_bytes.into_owned())
        };
        let size = (4, 2, 1);
        let draft = [
            ("TRIM1", "1"),
            ("ONAXIS1", "4"),
            ("TRIM2", "1"),
            ("ONAXIS2", "2"),
        ];
        let blank = [&draft[..], &[("BLANK", "9")]].concat();
        let full = ((0, 0, 4, 2), vec![9, 9, 9, 9, 9, 1, 2, 9]);
        assert_eq!(tile(size, &blank), full);
        // ONAXISn alone: a tile trimmed at its end
        let end = [("ONAXIS1", "4"), ("ONAXIS2", "2"), ("BLANK", "9")];
        let full = ((0, 0, 4, 2), vec![1, 2, 9, 9, 9, 9, 9, 9]);
        assert_eq!(tile(size, &end), full);
        // Uploaded as before: integers without BLANK, which cannot be filled,
        let as_before = ((1, 1, 2, 1), vec![1, 2]);
        assert_eq!(tile(size, &draft), as_before);
        // a tile that does not fit in the tile size,
        assert_eq!(tile((2, 2, 1), &blank), as_before);
        // a cubic tile, which is left to the HiPS3D code,
        assert_eq!(tile((4, 2, 2), &blank), as_before);
        // and a smaller tile without the draft keywords
        let prototype = [("YTRIM", "1"), ("ZNAXIS2", "2"), ("BLANK", "9")];
        assert_eq!(tile(size, &prototype), ((0, 0, 2, 1), vec![1, 2]));
    }

    #[test]
    fn trimmed_integers_require_a_blank_in_range() {
        let untrimmed = |bitpix, cards, pixels: &[u8]| {
            let bytes = image_bytes((1, 1), bitpix, cards, pixels);
            let fits = &FitsImage::from_raw_bytes(&bytes).ok().unwrap()[0];
            fits.untrimmed((1, 0), (2, 1))
        };
        assert_eq!(untrimmed(8, &[("BLANK", "255")], &[7]), Ok(vec![255, 7]));
        for cards in [&[][..], &[("BLANK", "256")], &[("BLANK", "-1")]] {
            assert!(untrimmed(8, cards, &[7]).is_err(), "{:?}", cards);
        }
        // 64-bit integers are drawn as i32
        let pixel = 7_i64.to_be_bytes();
        assert!(untrimmed(64, &[("BLANK", "-2147483648")], &pixel).is_ok());
        assert!(untrimmed(64, &[("BLANK", "-2147483649")], &pixel).is_err());
    }

    // An Allsky image whose order-3 cells are uniform, each in its own colour.
    fn allsky(cell: u32) -> ImageBuffer<RGBA8U> {
        let (width, height) = (27 * cell, 29 * cell);
        let mut data = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let idx = (y / cell) * 27 + x / cell;
                data.extend_from_slice(&[(idx % 256) as u8, (idx / 256) as u8, 7, 255]);
            }
        }
        ImageBuffer::new(data.into_boxed_slice(), width, height, 1)
    }

    #[test]
    fn allsky_cell_size_is_read_from_the_image() {
        assert_eq!(allsky_cell_size(1728, 1856), Ok(64));
        assert_eq!(allsky_cell_size(864, 928), Ok(32));
        assert_eq!(allsky_cell_size(27, 29), Ok(1));
        assert!(allsky_cell_size(1000, 1000).is_err());
        assert!(allsky_cell_size(27 * 48, 29 * 48).is_err());
        assert!(allsky_cell_size(864, 900).is_err());
        assert!(allsky_cell_size(0, 0).is_err());
    }

    #[test]
    fn smaller_allsky_cells_give_the_same_base_tiles() {
        let tiles = |cell| {
            handle_allsky_file(allsky(cell), 512, 64)
                .ok()
                .unwrap()
                .map(|tile| tile.data)
                .collect::<Vec<_>>()
        };
        let reference = tiles(64);
        assert_eq!(reference.len(), 12);
        assert_eq!(tiles(32), reference);
        assert_eq!(tiles(8), reference);
        assert_eq!(tiles(128), reference);
    }

    #[test]
    fn allsky_i64_values_are_converted_to_big_endian_i32() {
        let values: [i64; 3] = [100, -7, 200];
        let raw_bytes: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();

        let converted: Vec<i32> = i64_be_to_i32_be(&raw_bytes)
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| i32::from_be_bytes(*bytes))
            .collect();

        assert_eq!(converted, [100, -7, 200]);
    }

    #[test]
    fn allsky_f64_values_are_converted_to_big_endian_f32() {
        let values: [f64; 3] = [100.0, -2.5, 150.25];
        let raw_bytes: Vec<u8> = values.iter().flat_map(|v| v.to_be_bytes()).collect();

        let converted: Vec<f32> = f64_be_to_f32_be(&raw_bytes)
            .as_chunks::<4>()
            .0
            .iter()
            .map(|bytes| f32::from_be_bytes(*bytes))
            .collect();

        assert_eq!(converted, [100.0, -2.5, 150.25]);
    }
}
