use crate::downloader::query;
use crate::renderable::CreatorDid;
use al_core::image::fits::FitsImage;
use al_core::image::ImageType;
use al_core::texture::format::PixelType;
use fitsrs::hdu::header::Bitpix;

use super::{Request, RequestType};
use crate::downloader::QueryId;
pub struct AllskyRequest {
    pub hips_cdid: CreatorDid,
    pub url: Url,
    //pub depth_tile: u8,
    pub id: QueryId,
    pub channel: Option<u32>,

    pub request: Request<Vec<ImageType>>,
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

use wasm_bindgen_futures::JsFuture;
use web_sys::{RequestCredentials, RequestInit, Response};

use al_core::{image::raw::ImageBuffer, texture::pixel::Pixel};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;

async fn query_allsky(
    url: &str,
    credentials: RequestCredentials,
) -> Result<ImageBuffer<RGBA8U>, JsValue> {
    let image = super::query_html_image(url, credentials).await?;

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

        let request = Request::new(async move {
            match channel {
                PixelType::RGB8U => {
                    let allsky = query_allsky(&url_clone, credentials).await?;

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
                    let allsky = query_allsky(&url_clone, credentials).await?;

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

                    let FitsImage {
                        raw_bytes,
                        bitpix,
                        width,
                        height,
                        blank,
                        header,
                        ..
                    } = &FitsImage::from_raw_bytes(raw_bytes.as_slice())?[0];
                    let size = (*width, *height);
                    let keyword =
                        |key: &str| header.get(key).map(|_| header.get_parsed::<u32>(key).ok());
                    let trim = allsky_trim(
                        [
                            keyword("XTRIM"),
                            keyword("YTRIM"),
                            keyword("ZNAXIS1"),
                            keyword("ZNAXIS2"),
                        ],
                        size,
                    )
                    .map_err(|e| JsValue::from_str(&e))?;
                    // The fill of a trimmed Allsky is the raw BLANK value (scaling and the blank
                    // test act on raw values). Without BLANK, integers are filled with 0, shown as
                    // BZERO; hipsgen writes BLANK for integer HiPS.
                    let int_blank = blank.unwrap_or(0.0);
                    match bitpix {
                        Bitpix::U8 => Ok(handle_allsky_fits(
                            raw_bytes,
                            size,
                            trim,
                            &[int_blank as u8],
                            tile_size,
                            allsky_tile_size,
                        )?
                        .map(|image| ImageType::RawR8ui { image })
                        .collect()),
                        Bitpix::I16 => Ok(handle_allsky_fits(
                            raw_bytes,
                            size,
                            trim,
                            &(int_blank as i16).to_be_bytes(),
                            tile_size,
                            allsky_tile_size,
                        )?
                        .map(|image| ImageType::RawR16i { image })
                        .collect()),
                        Bitpix::I32 => Ok(handle_allsky_fits(
                            raw_bytes,
                            size,
                            trim,
                            &(int_blank as i32).to_be_bytes(),
                            tile_size,
                            allsky_tile_size,
                        )?
                        .map(|image| ImageType::RawR32i { image })
                        .collect()),
                        Bitpix::I64 => {
                            let data = unsafe {
                                std::slice::from_raw_parts(
                                    raw_bytes.as_ptr() as *const i64,
                                    raw_bytes.len() / 8,
                                )
                            };
                            let data = data.iter().map(|v| *v as i32).collect::<Vec<_>>();
                            let raw_bytes = unsafe {
                                std::slice::from_raw_parts(
                                    data.as_ptr() as *const u8,
                                    data.len() * 4,
                                )
                            };
                            Ok(handle_allsky_fits(
                                raw_bytes,
                                size,
                                trim,
                                &(int_blank as i32).to_be_bytes(),
                                tile_size,
                                allsky_tile_size,
                            )?
                            .map(|image| ImageType::RawR32i { image })
                            .collect())
                        }
                        Bitpix::F32 => Ok(handle_allsky_fits(
                            raw_bytes,
                            size,
                            trim,
                            &f32::NAN.to_be_bytes(),
                            tile_size,
                            allsky_tile_size,
                        )?
                        .map(|image| ImageType::RawRgba8u { image })
                        .collect()),
                        Bitpix::F64 => {
                            let data = unsafe {
                                std::slice::from_raw_parts(
                                    raw_bytes.as_ptr() as *const f64,
                                    raw_bytes.len() / 8,
                                )
                            };
                            let data = data.iter().map(|v| *v as f32).collect::<Vec<_>>();
                            let raw_bytes = unsafe {
                                std::slice::from_raw_parts(
                                    data.as_ptr() as *const u8,
                                    data.len() * 4,
                                )
                            };
                            Ok(handle_allsky_fits(
                                raw_bytes,
                                size,
                                trim,
                                &f32::NAN.to_be_bytes(),
                                tile_size,
                                allsky_tile_size,
                            )?
                            .map(|image| ImageType::RawRgba8u { image })
                            .collect())
                        }
                    }
                }
            }
        });

        Self {
            id,
            hips_cdid,
            url,
            request,
            channel: slice,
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

fn handle_allsky_fits<F: TextureFormat>(
    image: &[<F::P as Pixel>::Item],
    size: (u32, u32),
    trim: Option<AllskyTrim>,
    blank_pixel: &[<F::P as Pixel>::Item],
    tile_size: i32,
    allsky_tile_size: i32,
) -> Result<impl Iterator<Item = ImageBuffer<F>>, JsValue> {
    let untrimmed;
    let (image, (width_allsky_px, height_allsky_px)) = match trim {
        Some(trim) => {
            untrimmed =
                untrim_allsky(image, size, trim, blank_pixel).map_err(|e| JsValue::from_str(&e))?;
            (untrimmed.as_slice(), (trim.width, trim.height))
        }
        None => (image, size),
    };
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

/// Where a trimmed FITS Allsky sits in its full mosaic. This is the convention written by
/// hipsgen `-trim` (Aladin `Fits.trimFactory`): the blank border rows and columns are dropped and
/// the kept sub-image carries `XTRIM`, `YTRIM` (its first column and row, counted in file order:
/// the first row of the data is row 0) and `ZNAXIS1`, `ZNAXIS2` (the size of the full image).
#[derive(Clone, Copy, Debug, PartialEq)]
struct AllskyTrim {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
}

/// Largest Allsky cell accepted from the full size a trimmed header claims. hipsgen writes cells
/// of at most 64 px; 128 px bounds the full image at 3456 x 3712 pixels before it is allocated.
const MAX_TRIMMED_ALLSKY_CELL: u32 = 128;

/// Reads `XTRIM`, `YTRIM`, `ZNAXIS1` and `ZNAXIS2`, each `None` if absent and `Some(None)` if
/// present but not a non-negative integer. Without `XTRIM` and `YTRIM` the Allsky is not trimmed;
/// otherwise all four must be valid, and the full size must be an Allsky mosaic of bounded size.
fn allsky_trim(
    keywords: [Option<Option<u32>>; 4],
    (width, height): (u32, u32),
) -> Result<Option<AllskyTrim>, String> {
    if keywords[0].is_none() && keywords[1].is_none() {
        return Ok(None);
    }
    let names = ["XTRIM", "YTRIM", "ZNAXIS1", "ZNAXIS2"];
    let mut values = [0u32; 4];
    for ((value, keyword), name) in values.iter_mut().zip(keywords).zip(names) {
        let problem = match keyword {
            Some(Some(v)) => {
                *value = v;
                continue;
            }
            Some(None) => "is not a non-negative integer",
            None => "is missing (XTRIM, YTRIM, ZNAXIS1 and ZNAXIS2 go together)",
        };
        return Err(format!("Trimmed Allsky: {name} {problem}"));
    }
    let [x, y, full_width, full_height] = values;
    if full_width > 27 * MAX_TRIMMED_ALLSKY_CELL || full_height > 29 * MAX_TRIMMED_ALLSKY_CELL {
        return Err(format!(
            "Trimmed Allsky: a full size of {full_width}x{full_height} pixels is too large"
        ));
    }
    allsky_cell_size(full_width, full_height)?;
    let fits =
        |offset: u32, len: u32, full: u32| offset.checked_add(len).is_some_and(|end| end <= full);
    if !fits(x, width, full_width) || !fits(y, height, full_height) {
        return Err(format!(
            "Trimmed Allsky of {width}x{height} pixels does not fit in {full_width}x{full_height} at ({x}, {y})"
        ));
    }
    Ok(Some(AllskyTrim {
        x,
        y,
        width: full_width,
        height: full_height,
    }))
}

/// Places the rows of a trimmed Allsky (file order) into the full image, filled with `blank_pixel`.
fn untrim_allsky<T: Copy>(
    data: &[T],
    (width, height): (u32, u32),
    trim: AllskyTrim,
    blank_pixel: &[T],
) -> Result<Vec<T>, String> {
    let n = blank_pixel.len();
    let mismatch = || "Trimmed Allsky data does not match its header".to_string();
    let pixels = |w: u32, h: u32| (w as usize).checked_mul(h as usize);
    let row = (width as usize).checked_mul(n).ok_or_else(mismatch)?;
    let len = pixels(width, height)
        .and_then(|p| p.checked_mul(n))
        .ok_or_else(mismatch)?;
    let full_pixels = pixels(trim.width, trim.height)
        .filter(|p| p.checked_mul(n).is_some())
        .ok_or_else(mismatch)?;
    if row == 0 || data.len() < len {
        return Err(mismatch());
    }
    let mut full = blank_pixel.repeat(full_pixels);
    for (y, src) in data.chunks_exact(row).take(height as usize).enumerate() {
        let dst = (trim.y as usize)
            .checked_add(y)
            .and_then(|r| r.checked_mul(trim.width as usize))
            .and_then(|p| p.checked_add(trim.x as usize))
            .and_then(|p| p.checked_mul(n));
        dst.and_then(|d| full.get_mut(d..d.checked_add(row)?))
            .ok_or_else(mismatch)?
            .copy_from_slice(src);
    }
    Ok(full)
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

    // The same mosaic as FITS data: big-endian f32, the cell index as value (every fifth cell
    // blank), stored bottom row first. `keep` gives the kept file rows and columns; the rest is blank.
    fn allsky_fits(cell: u32, keep: Option<((u32, u32), (u32, u32))>) -> Vec<u8> {
        let (width, height) = (27 * cell, 29 * cell);
        let mut data = Vec::with_capacity((width * height * 4) as usize);
        for (file_row, y) in (0..height).rev().enumerate() {
            for x in 0..width {
                let idx = (y / cell) * 27 + x / cell;
                let kept = keep.is_none_or(|((r0, r1), (c0, c1))| {
                    (r0..r1).contains(&(file_row as u32)) && (c0..c1).contains(&x)
                });
                let value = if kept && idx < 768 && !idx.is_multiple_of(5) {
                    idx as f32
                } else {
                    f32::NAN
                };
                data.extend_from_slice(&value.to_be_bytes());
            }
        }
        data
    }

    fn fits_tiles(data: &[u8], size: (u32, u32), trim: Option<AllskyTrim>) -> Vec<Box<[u8]>> {
        handle_allsky_fits::<RGBA8U>(data, size, trim, &f32::NAN.to_be_bytes(), 64, 512)
            .ok()
            .unwrap()
            .map(|tile| tile.data)
            .collect()
    }

    #[test]
    fn smaller_fits_allsky_cells_give_the_same_base_tiles() {
        let reference = fits_tiles(&allsky_fits(64, None), (1728, 1856), None);
        assert_eq!(reference.len(), 12);
        for cell in [32, 16, 128] {
            let size = (27 * cell, 29 * cell);
            assert_eq!(fits_tiles(&allsky_fits(cell, None), size, None), reference);
        }
    }

    #[test]
    fn a_trimmed_fits_allsky_gives_the_same_base_tiles() {
        // Keep file rows 64..1280 and columns 128..1600, as hipsgen -trim writes it.
        let keep = ((64, 1280), (128, 1600));
        let full = allsky_fits(64, Some(keep));
        let reference = fits_tiles(&full, (1728, 1856), None);
        assert_ne!(
            reference,
            fits_tiles(&allsky_fits(64, None), (1728, 1856), None)
        );
        let trimmed = full
            .as_chunks::<{ 1728 * 4 }>()
            .0
            .iter()
            .skip(64)
            .take(1216)
            .flat_map(|row| row[128 * 4..1600 * 4].iter().copied())
            .collect::<Vec<_>>();
        let trim = allsky_trim(keys(128, 64, 1728, 1856), (1472, 1216)).unwrap();
        assert_eq!(fits_tiles(&trimmed, (1472, 1216), trim), reference);
    }

    fn keys(x: u32, y: u32, w: u32, h: u32) -> [Option<Option<u32>>; 4] {
        [Some(Some(x)), Some(Some(y)), Some(Some(w)), Some(Some(h))]
    }

    #[test]
    fn trim_keywords_are_read() {
        let untrimmed = [None, None, Some(Some(1728)), Some(Some(1856))];
        assert_eq!(allsky_trim(untrimmed, (1728, 1856)), Ok(None));
        let trim = AllskyTrim {
            x: 0,
            y: 64,
            width: 1728,
            height: 1856,
        };
        assert_eq!(
            allsky_trim(keys(0, 64, 1728, 1856), (1728, 1216)),
            Ok(Some(trim))
        );
        assert!(allsky_trim(keys(0, 700, 1728, 1856), (1728, 1216)).is_err());
    }

    #[test]
    fn a_partial_trim_keyword_set_is_an_error() {
        let only_xtrim = [Some(Some(0)), None, None, None];
        assert!(allsky_trim(only_xtrim, (1728, 1856)).is_err());
        let no_znaxis = [Some(Some(0)), Some(Some(0)), None, None];
        assert!(allsky_trim(no_znaxis, (1728, 1856)).is_err());
        // Read as 0, the missing YTRIM would place this block at row 0 without an error.
        let no_ytrim = [Some(Some(0)), None, Some(Some(1728)), Some(Some(1856))];
        assert!(allsky_trim(no_ytrim, (1728, 1216)).is_err());
    }

    #[test]
    fn invalid_trim_offsets_are_an_error() {
        // XTRIM = -1, YTRIM = 2.5: present, but not non-negative integers.
        let invalid = [Some(None), Some(None), Some(Some(1728)), Some(Some(1856))];
        assert!(allsky_trim(invalid, (1728, 1856)).is_err());
    }

    #[test]
    fn a_trimmed_full_size_must_be_an_allsky_mosaic() {
        assert!(allsky_trim(keys(0, 0, 1000, 1000), (1, 1)).is_err());
    }

    #[test]
    fn a_huge_trimmed_full_size_is_an_error_before_allocation() {
        // A 1 x 1 data unit claiming a mosaic of 1024 px cells (3.3 GB as float32).
        assert!(allsky_trim(keys(0, 0, 27648, 29696), (1, 1)).is_err());
        assert!(allsky_trim(keys(0, 0, u32::MAX, u32::MAX), (1, 1)).is_err());
    }

    #[test]
    fn untrimming_checks_sizes_instead_of_wrapping() {
        let trim = AllskyTrim {
            x: 0,
            y: 0,
            width: u32::MAX,
            height: u32::MAX,
        };
        assert!(untrim_allsky(&[0u8; 4], (1, 1), trim, &[0u8; 4]).is_err());
    }
}
