use crate::downloader::query;
use crate::renderable::hips::FitsParams;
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

        // The url, sizes and format the tiles are cut with: the requests of instances
        // having the same key share one download and one cut
        let key = format!("{url} {tile_size} {allsky_tile_size} {channel:?}");
        let make_fut = async move |signal| {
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

                    let FitsImage {
                        raw_bytes,
                        bitpix,
                        width,
                        height,
                        bscale,
                        bzero,
                        blank,
                        ..
                    } = &FitsImage::from_raw_bytes(raw_bytes.as_slice())?[0];
                    let size = (*width, *height);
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
        };

        let request = match channel {
            PixelType::RGB8U | PixelType::RGBA8U => Request::new_shared(&key, make_fut),
            // The FITS parameters are given apart from the data: not shared
            _ => Request::new_abortable(make_fut),
        };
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
