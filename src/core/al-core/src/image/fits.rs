use crate::texture::format::TextureFormat;
use crate::texture::format::R8U;
use cgmath::Vector3;
use fitsrs::hdu::data::bintable::data::BinaryTableData;
use fitsrs::hdu::data::bintable::tile_compressed::pixels::Pixels;
use fitsrs::hdu::header::extension::bintable::TileCompressedImage;
use fitsrs::hdu::header::Bitpix;
use fitsrs::WCS;
use fitsrs::{Fits, HDU};
use std::borrow::Cow;
use std::fmt::Debug;
use std::io::Cursor;
use std::ops::Range;
use wasm_bindgen::JsValue;

use fitsrs::hdu::header::ValueMap;

#[derive(Debug)]
pub struct FitsImage<'a> {
    // Margin values for HiPS3D cubic tiles
    pub trim1: u32,
    pub trim2: u32,
    pub trim3: u32,
    // Image/cube size
    pub width: u32,
    pub height: u32,
    pub depth: u32,
    // Bitpix
    pub bitpix: Bitpix,
    // 1.0 by default
    pub bscale: f32,
    // 0.0 by default
    pub bzero: f32,
    // blank
    pub blank: Option<f32>,
    // optional wcs
    pub wcs: Option<WCS>,
    // bytes offset where the data bytes are located inside the fits
    pub data_byte_offset: Range<usize>,
    // raw bytes of the data image (in Big-Endian)
    pub raw_bytes: Cow<'a, [u8]>,

    // keep the header keywords and their values
    pub header: ValueMap,
}

impl<'a> FitsImage<'a> {
    /// Get all the hdu images from a fits file
    pub fn from_raw_bytes(bytes: &'a [u8]) -> Result<Vec<Self>, JsValue> {
        let mut fits = Fits::from_reader(Cursor::new(bytes));
        let mut images = vec![];

        while let Some(Ok(hdu)) = fits.next() {
            match hdu {
                HDU::XImage(hdu) | HDU::Primary(hdu) => {
                    // Prefer getting the dimension directly from NAXIS1/NAXIS2 instead of from the WCS
                    // because it may not exist in all HDU images
                    let naxis = hdu.get_header().get_xtension().get_naxis();
                    if naxis.len() >= 2 {
                        let width = naxis[0];
                        let height = naxis[1];
                        let depth = if naxis.len() >= 3 { naxis[2] } else { 1 };

                        let header = hdu.get_header();

                        let bscale = header.get_parsed::<f32>("BSCALE").unwrap_or(1.0);
                        let bzero = header.get_parsed::<f32>("BZERO").unwrap_or(0.0);
                        let blank = header.get_parsed::<f32>("BLANK").ok();

                        let trim1 = header.get_parsed::<u32>("TRIM1").unwrap_or(0);
                        let trim2 = header.get_parsed::<u32>("TRIM2").unwrap_or(0);
                        let trim3 = header.get_parsed::<u32>("TRIM3").unwrap_or(0);

                        let bitpix = hdu.get_header().get_xtension().get_bitpix();

                        let off = hdu.get_data_unit_byte_offset() as usize;
                        let len = hdu.get_data_unit_byte_size() as usize;

                        let data_byte_offset = off..(off + len);
                        let raw_bytes = Cow::Borrowed(&bytes[data_byte_offset.clone()]);

                        let wcs = hdu.wcs().ok();

                        let values: &ValueMap = header;
                        images.push(Self {
                            trim1,
                            trim2,
                            trim3,
                            width: width as u32,
                            height: height as u32,
                            depth: depth as u32,
                            bitpix,
                            bscale,
                            wcs,
                            bzero,
                            blank,
                            data_byte_offset,
                            raw_bytes,
                            header: values.clone(),
                        });
                    }
                }
                HDU::XBinaryTable(hdu) => {
                    let header = hdu.get_header();
                    let bin_table = header.get_xtension();

                    if let Some(TileCompressedImage {
                        z_bitpix: bitpix,
                        z_naxisn: naxis,
                        ..
                    }) = &bin_table.get_z_image()
                    {
                        if naxis.len() >= 2 {
                            let width = naxis[0] as u32;
                            let height = naxis[1] as u32;

                            let depth = if naxis.len() >= 3 { naxis[2] as u32 } else { 1 };

                            let bscale = header.get_parsed::<f32>("BSCALE").unwrap_or(1.0);
                            let bzero = header.get_parsed::<f32>("BZERO").unwrap_or(0.0);
                            let blank = header.get_parsed::<f32>("BLANK").ok();

                            let trim1 = header.get_parsed::<u32>("TRIM1").unwrap_or(0);
                            let trim2 = header.get_parsed::<u32>("TRIM2").unwrap_or(0);
                            let trim3 = header.get_parsed::<u32>("TRIM3").unwrap_or(0);

                            let wcs = hdu.wcs().ok();

                            let off = hdu.get_data_unit_byte_offset() as usize;
                            let len = hdu.get_data_unit_byte_size() as usize;

                            let data_byte_offset = off..(off + len);

                            let bitpix = *bitpix;
                            let raw_bytes = match fits.get_data(&hdu) {
                                BinaryTableData::TileCompressed(Pixels::U8(pixels)) => {
                                    let mut bytes = vec![0_u8; (width * height) as usize];
                                    for (idx, pixel) in pixels {
                                        bytes[idx] = pixel;
                                    }
                                    Some(bytes)
                                }
                                BinaryTableData::TileCompressed(Pixels::I16(pixels)) => {
                                    let mut bytes = vec![0_u8; (2 * width * height) as usize];
                                    for (idx, pixel) in pixels {
                                        let le_bytes = pixel.to_be_bytes();
                                        bytes[2 * idx] = le_bytes[0];
                                        bytes[2 * idx + 1] = le_bytes[1];
                                    }
                                    Some(bytes)
                                }
                                BinaryTableData::TileCompressed(Pixels::I32(pixels)) => {
                                    let mut bytes = vec![0_u8; (4 * width * height) as usize];
                                    for (idx, pixel) in pixels {
                                        let le_bytes = pixel.to_be_bytes();
                                        bytes[4 * idx] = le_bytes[0];
                                        bytes[4 * idx + 1] = le_bytes[1];
                                        bytes[4 * idx + 2] = le_bytes[2];
                                        bytes[4 * idx + 3] = le_bytes[3];
                                    }
                                    Some(bytes)
                                }
                                BinaryTableData::TileCompressed(Pixels::F32(pixels)) => {
                                    let mut bytes = vec![0_u8; (4 * width * height) as usize];
                                    for (idx, pixel) in pixels {
                                        let le_bytes = pixel.to_be_bytes();
                                        bytes[4 * idx] = le_bytes[0];
                                        bytes[4 * idx + 1] = le_bytes[1];
                                        bytes[4 * idx + 2] = le_bytes[2];
                                        bytes[4 * idx + 3] = le_bytes[3];
                                    }
                                    Some(bytes)
                                }
                                _ => None,
                            };

                            if let Some(raw_bytes) = raw_bytes {
                                let values: &ValueMap = header;

                                images.push(Self {
                                    trim1,
                                    trim2,
                                    trim3,
                                    width,
                                    height,
                                    depth,
                                    bitpix,
                                    bscale,
                                    wcs,
                                    bzero,
                                    blank,
                                    data_byte_offset,
                                    raw_bytes: Cow::Owned(raw_bytes),
                                    header: values.clone(),
                                });
                            }
                        }
                    }
                }
                _ => (),
            }
        }

        if !images.is_empty() {
            Ok(images)
        } else {
            Err(JsValue::from_str("Image HDU not found in the FITS"))
        }
    }
}

impl FitsImage<'_> {
    /// The image as it was before a "trim" (draft HiPS 2.0, 4.3.2) removed its blank borders:
    /// a raster of `size` pixels in FITS file order that holds the stored pixels at `offset`
    /// and blank pixels elsewhere, NaN for floating-point data and the raw `BLANK` value for
    /// integers.
    pub fn untrimmed(&self, offset: (u32, u32), size: (u32, u32)) -> Result<Vec<u8>, &'static str> {
        let blank = self.blank_pixel()?;
        let n = blank.len();
        let row = self.width as usize * n;
        let fits = |offset: u32, stored: u32, full: u32| {
            offset.checked_add(stored).is_some_and(|end| end <= full)
        };
        if self.depth != 1
            || !fits(offset.0, self.width, size.0)
            || !fits(offset.1, self.height, size.1)
            || self.raw_bytes.len() != row * self.height as usize
        {
            return Err("A trimmed FITS image does not fit in its original size");
        }
        let (width, height) = (size.0 as usize, size.1 as usize);
        let num_pixels = width
            .checked_mul(height)
            .filter(|num_pixels| num_pixels.checked_mul(n).is_some())
            .ok_or("The original size of a trimmed FITS image is too large")?;
        let mut full = blank.repeat(num_pixels);
        if row > 0 {
            let start = offset.0 as usize * n;
            for (dst, src) in full
                .chunks_exact_mut(width * n)
                .skip(offset.1 as usize)
                .zip(self.raw_bytes.chunks_exact(row))
            {
                dst[start..start + row].copy_from_slice(src);
            }
        }
        Ok(full)
    }

    /// A 2D tile of `size` pixels with the blank margins of a trimmed one put back. The image
    /// is returned as it is if it is not a 2D tile trimmed with the draft HiPS 2.0 keywords
    /// or if its margins cannot be filled (integers without `BLANK`).
    pub fn untrimmed_tile(self, size: (u32, u32, u32)) -> Self {
        let trimmed = || {
            ["TRIM1", "TRIM2", "ONAXIS1", "ONAXIS2"]
                .iter()
                .any(|key| self.header.get(key).is_some())
        };
        if size.2 != 1 || (self.width, self.height) == (size.0, size.1) || !trimmed() {
            return self;
        }
        match self.untrimmed((self.trim1, self.trim2), (size.0, size.1)) {
            Ok(raw_bytes) => Self {
                trim1: 0,
                trim2: 0,
                width: size.0,
                height: size.1,
                raw_bytes: Cow::Owned(raw_bytes),
                ..self
            },
            Err(_) => self,
        }
    }

    fn blank_pixel(&self) -> Result<Vec<u8>, &'static str> {
        let (min, max) = match self.bitpix {
            Bitpix::F32 => return Ok(f32::NAN.to_be_bytes().to_vec()),
            Bitpix::F64 => return Ok(f64::NAN.to_be_bytes().to_vec()),
            Bitpix::U8 => (0, i64::from(u8::MAX)),
            Bitpix::I16 => (i64::from(i16::MIN), i64::from(i16::MAX)),
            // 64-bit integer pixels are converted to i32 for rendering.
            Bitpix::I32 | Bitpix::I64 => (i64::from(i32::MIN), i64::from(i32::MAX)),
        };
        let blank = self
            .header
            .get_parsed::<i64>("BLANK")
            .map_err(|_| "A trimmed integer FITS image requires an integer BLANK value")?;
        if !(min..=max).contains(&blank) {
            return Err("The BLANK of a trimmed FITS image is outside the rendered integer range");
        }
        Ok(blank.to_be_bytes()[8 - self.bitpix.byte_size()..].to_vec())
    }
}

use crate::{image::Image, texture::Tex3D};
impl Image for FitsImage<'_> {
    fn insert_into_3d_texture<T: Tex3D>(
        &self,
        // The texture array
        textures: &T,
        // An offset to write the image in the texture array
        offset: &Vector3<i32>,
    ) -> Result<(), JsValue> {
        // The view does not borrow the converted bytes: keep them alive
        // until the upload below has read them.
        let new_bytes: Vec<u8>;
        let view = unsafe {
            match self.bitpix {
                Bitpix::I64 => {
                    // convert to i64 first
                    new_bytes = self
                        .raw_bytes
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .flat_map(|bytes| {
                            let value = i64::from_be_bytes(*bytes);

                            (value as i32).to_be_bytes()
                        })
                        .collect();

                    R8U::view(&new_bytes)
                }
                Bitpix::F64 => {
                    // convert to i64 first
                    new_bytes = self
                        .raw_bytes
                        .as_chunks::<8>()
                        .0
                        .iter()
                        .flat_map(|bytes| {
                            let value = f64::from_be_bytes(*bytes);

                            (value as f32).to_be_bytes()
                        })
                        .collect();

                    R8U::view(&new_bytes)
                }
                _ => R8U::view(&self.raw_bytes),
            }
        };

        textures.tex_sub_image_3d_with_opt_array_buffer_view(
            offset.x + self.trim1 as i32,
            offset.y + self.trim2 as i32,
            offset.z + self.trim3 as i32,
            self.width as i32,
            self.height as i32,
            self.depth as i32,
            Some(view.as_ref()),
        );

        Ok(())
    }

    fn get_size(&self) -> (u32, u32, u32) {
        // The true image size is given by ONAXISi keywords
        (self.width, self.height, self.depth)
    }
}
