//! Rust core WebGL entry point
//!
//! This is the starting point of the Rust core backend
//! of Aladin Lite v3. It features the code that handles:
//!
//! - The call to the WebGL API, the GPU shaders, and the
//!   definition of Vertex/Index buffer to send to the GPU.
//! - The HEALPix tiles retrieving heuristic.
//! - All the spherical geometry maths for the computation
//!   of the equatorial/galactic coordinates grid.
//extern crate console_error_panic_hook;
//extern crate egui;
//extern crate epi;
//extern crate fontdue;
//extern crate image_decoder;
//extern crate itertools_num;
//extern crate num;
//extern crate num_traits;
//use crate::time::Time;

#[cfg(feature = "dbg")]
use std::panic;

#[macro_export]
macro_rules! log {
    // The pattern for a single `eval`
    ($arg:tt) => {
        let s = format!("{:?}", $arg);
        web_sys::console::log_1(&s.into());
    };
}

pub trait Abort {
    type Item;
    fn unwrap_abort(self) -> Self::Item
    where
        Self: Sized;
}

impl<T> Abort for Option<T> {
    type Item = T;

    #[inline(always)]
    fn unwrap_abort(self) -> Self::Item {
        use std::process;
        match self {
            Some(t) => t,
            None => process::abort(),
        }
    }
}
impl<T, E> Abort for Result<T, E> {
    type Item = T;

    #[inline(always)]
    fn unwrap_abort(self) -> Self::Item {
        use std::process;
        match self {
            Ok(t) => t,
            Err(_) => process::abort(),
        }
    }
}

extern crate serde_json;
#[macro_use]
extern crate enum_dispatch;

#[inline(always)]
pub fn unwrap_abort<T>(o: Option<T>) -> T {
    use std::process;
    match o {
        Some(t) => t,
        None => process::abort(),
    }
}

#[wasm_bindgen]
extern "C" {
    #[derive(Debug)]
    pub type Catalog;
}

#[macro_use]
mod utils;

pub mod worker;

use math::projection::*;

//use votable::votable::VOTableWrapper;
use crate::tile_fetcher::HiPSLocalFiles;
use al_api::moc::MOCOptions;
use wasm_bindgen::prelude::*;
use web_sys::HtmlElement;

use fitsrs::{WCSParams, WCS};

use crate::math::angle::ToAngle;

mod app;
pub mod async_task;
mod camera;
mod shaders {
    include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
}

mod browser_support;
mod coosys;
mod downloader;
mod event;
mod fifo_cache;
mod healpix;
mod inertia;
pub mod math;
pub mod renderable;
mod shader;
pub mod spectra_displayer;
mod tile_fetcher;
mod time;

use crate::{
    camera::CameraViewPort, healpix::moc::SpaceMoc, math::lonlat::LonLatT, shader::ShaderManager,
};

use al_api::color::{Color, ColorRGBA};
use al_api::coo_system::CooSystem;
use al_api::hips::HiPSProperties;

use al_core::colormap::Colormaps;
use al_core::Colormap;
use al_core::WebGlContext;

use app::App;
use cgmath::{Vector2, Vector3};

use crate::healpix::cell::HEALPixCell;
use math::angle::ArcDeg;

#[wasm_bindgen]
pub struct PollInfo {
    pub needs_draw: bool,
    pub has_pending: bool,
    pub is_inerting: bool,
    pub ra: f64,
    pub dec: f64,
    pub moving: bool,
    pub zoom_factor: f64,
    pub fov_x: f64,
    pub fov_y: f64,
}

#[wasm_bindgen]
pub struct WebClient {
    // The app
    app: App,
}

use al_api::hips::ImageMetadata;
use std::convert::TryInto;
#[wasm_bindgen]
impl WebClient {
    /// Create the Aladin Lite webgl backend
    ///
    /// # Arguments
    ///
    /// * `aladin_div_name` - The name of the div where aladin is created
    /// * `gl_canvas` - The canvas to render onto, it can be shared by several instances
    /// * `shaders` - The list of shader objects containing the GLSL code source
    /// * `resources` - Image resource files
    /// * `context_attributes` - WebGL context attributes, e.g. `{antialias: false}`
    #[wasm_bindgen(constructor)]
    pub fn new(
        aladin_div: &HtmlElement,
        gl_canvas: &web_sys::HtmlCanvasElement,
        resources: JsValue,
        context_attributes: JsValue,
    ) -> Result<WebClient, JsValue> {
        #[cfg(feature = "dbg")]
        panic::set_hook(Box::new(console_error_panic_hook::hook));

        //let shaders = serde_wasm_bindgen::from_value(shaders)?;
        let resources = serde_wasm_bindgen::from_value(resources)?;
        let gl = WebGlContext::new(gl_canvas, &context_attributes)?;

        let shaders = ShaderManager::new().unwrap_abort();

        let app = App::new(&gl, aladin_div, shaders, resources)?;

        let webclient = WebClient { app };

        Ok(webclient)
    }

    /*#[wasm_bindgen(js_name = setCallbackPositionChanged)]
    pub fn set_callback_position_changed(&mut self, callback: js_sys::Function) {
        self.app.set_callback_position_changed(callback);
    }*/

    /// Update the view
    ///
    /// # Arguments
    ///
    /// * `dt` - The time elapsed from the last frame update
    ///
    /// # Return
    /// Whether the view is moving or not
    #[wasm_bindgen(js_name = draw)]
    pub fn draw(&mut self) -> Result<(), JsValue> {
        // dt refers to the time taking (in ms) rendering the previous frame
        //self.dt = DeltaTime::from_millis(dt as f32);

        // Update the application and get back the
        // world coordinates of the center of projection in (ra, dec)
        self.app.draw()
    }

    #[wasm_bindgen(js_name = poll)]
    pub fn poll(
        &mut self,
        dt: f64,
        pan: Option<Box<[f64]>>,
        zoom: Option<f64>,
    ) -> Result<PollInfo, JsValue> {
        // dt refers to the time taking (in ms) rendering the previous frame
        //self.dt = DeltaTime::from_millis(dt as f32);

        // Update the application and get back the
        // world coordinates of the center of projection in (ra, dec)
        self.app.poll(
            // Time of the previous frame rendering
            dt, pan, zoom,
        )
    }

    /// Resize the window
    ///
    /// # Arguments
    ///
    /// * `width` - The width in pixels of the view
    /// * `height` - The height in pixels of the view
    pub fn resize(&mut self, width: f32, height: f32) -> Result<(), JsValue> {
        self.app.resize(width, height);
        Ok(())
    }

    /// Set the type of projections
    ///
    /// # Arguments
    ///
    /// * `name` - Can be aitoff, mollweide, arc, sinus, tan or mercator
    #[wasm_bindgen(js_name = setProjection)]
    pub fn set_projection(&mut self, projection: &str) -> Result<(), JsValue> {
        match projection {
            // Zenithal
            "TAN" => self
                .app
                .set_projection(ProjectionType::Tan(mapproj::zenithal::tan::Tan::new())), /* Gnomonic projection      */
            "STG" => self
                .app
                .set_projection(ProjectionType::Stg(mapproj::zenithal::stg::Stg::new())), /* Stereographic projection */
            "SIN" => self
                .app
                .set_projection(ProjectionType::Sin(mapproj::zenithal::sin::Sin::new())), /* Orthographic		         */
            "ZEA" => self
                .app
                .set_projection(ProjectionType::Zea(mapproj::zenithal::zea::Zea::new())), /* Equal-area 		         */
            "FEYE" => self
                .app
                .set_projection(ProjectionType::Feye(mapproj::zenithal::feye::Feye::new())),
            "AIR" => {
                let air_proj = mapproj::zenithal::air::Air::new();
                //air_proj.set_n_iter(10);
                //air_proj.set_eps(1e-12);
                self.app.set_projection(ProjectionType::Air(air_proj))
            }
            //"AZP",
            "ARC" => self
                .app
                .set_projection(ProjectionType::Arc(mapproj::zenithal::arc::Arc::new())),
            "NCP" => self
                .app
                .set_projection(ProjectionType::Ncp(mapproj::zenithal::ncp::Ncp::new())),
            // Cylindrical
            "MER" => self
                .app
                .set_projection(ProjectionType::Mer(mapproj::cylindrical::mer::Mer::new())),
            "CAR" => self
                .app
                .set_projection(ProjectionType::Car(mapproj::cylindrical::car::Car::new())),
            "CEA" => self
                .app
                .set_projection(ProjectionType::Cea(mapproj::cylindrical::cea::Cea::new())),
            "CYP" => self
                .app
                .set_projection(ProjectionType::Cyp(mapproj::cylindrical::cyp::Cyp::new())),
            // Pseudo-cylindrical
            "AIT" => self
                .app
                .set_projection(ProjectionType::Ait(mapproj::pseudocyl::ait::Ait::new())),
            "PAR" => self
                .app
                .set_projection(ProjectionType::Par(mapproj::pseudocyl::par::Par::new())),
            "SFL" => self
                .app
                .set_projection(ProjectionType::Sfl(mapproj::pseudocyl::sfl::Sfl::new())),
            "MOL" => {
                let mut mol_proj = mapproj::pseudocyl::mol::Mol::new();
                mol_proj.set_n_iter(10);
                mol_proj.set_epsilon(1e-12);

                self.app.set_projection(ProjectionType::Mol(mol_proj))
            } // Conic
            "COD" => self
                .app
                .set_projection(ProjectionType::Cod(mapproj::conic::cod::Cod::new())),
            // Hybrid
            "HPX" => self
                .app
                .set_projection(ProjectionType::Hpx(mapproj::hybrid::hpx::Hpx::new())),
            _ => Err(JsValue::from_str(
                "Not a valid projection name. AIT, ZEA, SIN, STG, TAN, MOL and MER are accepted",
            )),
        }
    }

    /*
    /// Check whether the app is ready
    ///
    /// Aladin Lite is in a good state when the root tiles of the
    /// HiPS chosen have all been retrieved and accessible for the GPU
    ///
    /// Surveys can be changed only if Aladin Lite is ready
    #[wasm_bindgen(js_name = isReady)]
    pub fn is_ready(&mut self) -> Result<bool, JsValue> {
        self.app.is_ready()
    }
    */

    #[wasm_bindgen(js_name = getNOrder)]
    pub fn get_norder(&mut self) -> Result<i32, JsValue> {
        Ok(self.app.get_norder())
    }

    /// Set new image hips
    ///
    /// Send the image hips to render inside the Aladin Lite view
    ///
    /// # Arguments
    ///
    /// * `hips` - A list/array of hips. A hips is a javascript object
    /// having the specific form. Please check the file in core/src/hips.rs to see
    /// the different semantics accepted.
    ///
    /// # Panics
    ///
    /// * If the hips do not match SimpleHiPS type
    /// * If the number of hips is greater than 4. For the moment, due to the limitations
    ///   of WebGL2 texture units on some architectures, the total number of hips rendered is
    ///   limited to 4.
    #[wasm_bindgen(js_name = addHiPS)]
    pub fn add_hips(
        &mut self,
        hips: JsValue,
        files: Option<HiPSLocalFiles>,
    ) -> Result<(), JsValue> {
        // Deserialize the hips objects that compose the hips
        let hips = serde_wasm_bindgen::from_value(hips)?;
        self.app.add_hips(hips, files)?;

        Ok(())
    }

    #[wasm_bindgen(js_name = addFITSImage)]
    pub fn add_fits_image(
        &mut self,
        bytes: &[u8],
        cfg: JsValue,
        layer: String,
    ) -> Result<js_sys::Promise, JsValue> {
        let cfg: ImageMetadata = serde_wasm_bindgen::from_value(cfg)?;
        self.app.add_fits_image(bytes, cfg, layer)
    }

    #[wasm_bindgen(js_name = isHDUVisible)]
    pub fn is_hdu_visible(&self, layer: String, hdu_id: usize) -> Result<bool, JsValue> {
        self.app.is_hdu_visible(layer.as_str(), hdu_id)
    }

    #[wasm_bindgen(js_name = makeHDUVisible)]
    pub fn make_hdu_visible(
        &mut self,
        layer: String,
        hdu_id: usize,
        visible: bool,
    ) -> Result<(), JsValue> {
        self.app.make_hdu_visible(layer.as_str(), hdu_id, visible)
    }

    #[wasm_bindgen(js_name = addRGBAImage)]
    pub fn add_rgba_image(
        &mut self,
        bytes: &[u8],
        wcs: JsValue,
        cfg: JsValue,
        layer: String,
    ) -> Result<js_sys::Promise, JsValue> {
        let cfg: ImageMetadata = serde_wasm_bindgen::from_value(cfg)?;
        let wcs_params: WCSParams = serde_wasm_bindgen::from_value(wcs)?;

        let wcs = WCS::new(&wcs_params).map_err(|e| JsValue::from_str(&format!("{e:?}")))?;

        self.app.add_rgba_image(layer, bytes, wcs, cfg)
    }

    #[wasm_bindgen(js_name = removeLayer)]
    pub fn remove_layer(&mut self, layer: String) -> Result<(), JsValue> {
        // Deserialize the hips objects that compose the hips
        self.app.remove_layer(&layer)?;

        Ok(())
    }

    #[wasm_bindgen(js_name = swapLayers)]
    pub fn swap_layers(
        &mut self,
        first_layer: String,
        second_layer: String,
    ) -> Result<(), JsValue> {
        // Deserialize the hips objects that compose the hips
        self.app.swap_layers(&first_layer, &second_layer)
    }

    #[wasm_bindgen(js_name = setHiPSUrl)]
    pub fn set_hips_url(&mut self, cdid: String, new_url: String) -> Result<(), JsValue> {
        self.app.set_hips_url(&cdid, new_url)
    }

    #[wasm_bindgen(js_name = "setSpectraDisplayerRadius")]
    pub fn set_spectra_radius(&mut self, rad_deg: f64) {
        self.app.set_spectra_radius(rad_deg.to_radians().to_angle());
    }

    #[wasm_bindgen(js_name = "showSpectraDisplayer")]
    pub fn show_spectra_displayer(&mut self) {
        self.app.show_spectra_displayer();
    }

    #[wasm_bindgen(js_name = "hideSpectraDisplayer")]
    pub fn hide_spectra_displayer(&mut self) {
        self.app.hide_spectra_displayer();
    }

    #[wasm_bindgen(js_name = "setSpectraDisplayerCenter")]
    pub fn set_spectra_center(&mut self, ra_deg: f64, dec_deg: f64) {
        self.app.set_spectra_center(
            ra_deg.to_radians().to_angle(),
            dec_deg.to_radians().to_angle(),
        );
    }

    #[wasm_bindgen(js_name = getImageMetadata)]
    pub fn get_layer_cfg(&self, layer: String) -> Result<ImageMetadata, JsValue> {
        self.app.get_layer_cfg(&layer)
    }

    // Set a new color associated with a layer
    #[wasm_bindgen(js_name = setImageMetadata)]
    pub fn set_hips_color_cfg(&mut self, layer: String, meta: JsValue) -> Result<(), JsValue> {
        let meta = serde_wasm_bindgen::from_value(meta)?;

        self.app.set_image_hips_color_cfg(layer, meta)
    }

    #[wasm_bindgen(js_name = setQty)]
    pub fn set_hips_quantity(&mut self, layer: String, mut qty: f64) -> Result<(), JsValue> {
        qty = qty.clamp(1e-6, 1e30);
        self.app.set_hips_quantity(&layer, qty)
    }

    #[wasm_bindgen(js_name = getFreq)]
    pub fn get_hips_quantity(&mut self, layer: String) -> Result<f32, JsValue> {
        self.app.get_hips_quantity(&layer)
    }

    #[wasm_bindgen(js_name = attachHiPS3D)]
    pub fn attach_hips3d(&mut self, layer: String) -> Result<(), JsValue> {
        self.app.attach_hips3d(layer.as_str());

        Ok(())
    }

    #[wasm_bindgen(js_name = setFreqResolution)]
    pub fn set_dq(&mut self, dq: f64) -> Result<(), JsValue> {
        self.app.set_dq(dq)
    }

    #[wasm_bindgen(js_name = spectraDisplayerFreqOrder)]
    pub fn get_spectra_displayer_order(&mut self) -> u8 {
        self.app.spectra_displayer.q_order()
    }

    #[wasm_bindgen(js_name = freq2hash)]
    pub fn freq2hash(&mut self, freq: f64, order: u8) -> u64 {
        self.app.freq2hash(freq, order)
    }

    #[wasm_bindgen(js_name = hash2freq)]
    pub fn hash2freq(&mut self, hash: u64, order: u8) -> f64 {
        self.app.hash2freq(hash, order)
    }

    #[wasm_bindgen(js_name = setBackgroundColor)]
    pub fn set_background_color(&mut self, color: JsValue) -> Result<(), JsValue> {
        let color = color.try_into()?;
        self.app.set_background_color(color);

        Ok(())
    }

    #[wasm_bindgen(js_name = setOutsideProjectionColor)]
    pub fn set_outside_projection_color(&mut self, color: JsValue) -> Result<(), JsValue> {
        let color = color.try_into()?;
        self.app.set_outside_projection_color(color);

        Ok(())
    }

    /// Set the equatorial grid color
    ///
    /// # Arguments
    ///
    /// * `red` - Red amount (between 0.0 and 1.0)
    /// * `green` - Green amount (between 0.0 and 1.0)
    /// * `blue` - Blue amount (between 0.0 and 1.0)
    /// * `alpha` - Alpha amount (between 0.0 and 1.0)
    #[wasm_bindgen(js_name = setGridOptions)]
    pub fn set_grid_cfg(&mut self, cfg: JsValue) -> Result<(), JsValue> {
        let cfg = serde_wasm_bindgen::from_value(cfg)?;

        self.app.set_grid_cfg(cfg)
    }

    /// Set the coordinate system for the view
    ///
    /// # Arguments
    ///
    /// * `coo_system` - The coordinate system
    #[wasm_bindgen(js_name = setCooSystem)]
    pub fn set_coo_system(&mut self, coo_system: String) -> Result<(), JsValue> {
        let coo_system = serde_wasm_bindgen::from_value(coo_system.into())?;
        self.app.set_coo_system(coo_system);

        Ok(())
    }

    /// Get the field of the view in degrees
    #[wasm_bindgen(js_name = getFieldOfView)]
    pub fn get_fov(&self) -> Result<Vec<f64>, JsValue> {
        let fov = self.app.get_fov();
        Ok(fov.into())
    }

    /// Get the max aperture of a projection (in degrees)
    #[wasm_bindgen(js_name = atZoomBoundaries)]
    pub fn get_max_aperture(&self) -> bool {
        self.app.camera.at_zoom_boundaries(&self.app.projection)
    }

    /// Set the field of view
    ///
    /// # Arguments
    ///
    /// * `fov` - The field of view in degrees
    #[wasm_bindgen(js_name = setFieldOfView)]
    pub fn set_fov(&mut self, fov: f64) -> Result<(), JsValue> {
        self.app.set_fov(fov.to_radians());

        Ok(())
    }

    /// Enable/Disable inertia effect after panning and releasing the mouse
    #[wasm_bindgen(js_name = setInertia)]
    pub fn set_inertia(&mut self, inertia: bool) -> Result<(), JsValue> {
        self.app.set_inertia(inertia);

        Ok(())
    }

    /// Set a range of FoVs that contrains the zooming in that range
    ///
    /// # Arguments
    ///
    /// * `min_fov` - The minimum field of view value in degrees
    /// * `max_fov` - The maximum field of view value in degrees
    #[wasm_bindgen(js_name = setFoVRange)]
    pub fn set_fov_range(
        &mut self,
        min_fov: Option<f64>,
        max_fov: Option<f64>,
    ) -> Result<(), JsValue> {
        self.app.set_fov_range(min_fov, max_fov);

        Ok(())
    }

    /// Get the FoV range in degrees
    #[wasm_bindgen(js_name = getFoVRange)]
    pub fn get_fov_range(&self) -> Box<[f64]> {
        Box::new([
            self.app
                .camera
                .min_fov
                .map(|v| v.to_degrees())
                .unwrap_or(-1.0),
            self.app
                .camera
                .max_fov
                .map(|v| v.to_degrees())
                .unwrap_or(-1.0),
        ])
    }

    /// Set the absolute orientation of the view
    ///
    /// # Arguments
    ///
    /// * `theta` - The rotation angle in degrees
    #[wasm_bindgen(js_name = setRotation)]
    pub fn set_rotation(&mut self, theta: f64) -> Result<(), JsValue> {
        let theta = ArcDeg(theta);
        self.app.set_position_angle(theta);

        Ok(())
    }

    /// Get the absolute orientation angle of the view
    #[wasm_bindgen(js_name = getRotation)]
    pub fn get_rotation(&mut self) -> Result<f64, JsValue> {
        let phi = self.app.get_position_angle();
        Ok(phi.to_degrees())
    }

    #[wasm_bindgen(js_name = getNorthPoleCelestialPosition)]
    pub fn get_north_pole_celestial_position(&mut self) -> Result<Box<[f64]>, JsValue> {
        let np = self
            .app
            .projection
            .north_pole_celestial_space(&self.app.camera);

        let (lon, lat) = (np.lon().to_degrees(), np.lat().to_degrees());
        Ok(Box::new([lon, lat]))
    }

    /// Get if the longitude axis is reversed
    #[wasm_bindgen(js_name = getLongitudeReversed)]
    pub fn get_longitude_reversed(&self) -> bool {
        self.app.get_longitude_reversed()
    }

    /// Set the longitude axis reversed globally
    #[wasm_bindgen(js_name = setLongitudeReversed)]
    pub fn set_longitude_reversed(&mut self, longitude_reversed: bool) {
        self.app.set_longitude_reversed(longitude_reversed);
    }

    /// Get the field of view angle value when the view is zoomed out to its maximum
    ///
    /// This method is dependent of the projection currently set.
    /// All sky projections should return 360 degrees whereas
    /// the sinus would be 180 degrees.
    #[wasm_bindgen(js_name = getMaxFieldOfView)]
    pub fn get_max_fov(&mut self) -> f64 {
        self.app.get_max_fov().to_degrees()
    }

    /// Get the zoom factor of the view
    ///
    /// This factor is deduced from the field of view angle.
    /// It is a constant which when multiplied to the screen coordinates
    /// gives the coordinates in clipping space.
    #[wasm_bindgen(js_name = getZoomFactor)]
    pub fn get_zoom_factor(&self) -> Result<f64, JsValue> {
        Ok(self.app.get_zoom_factor())
    }

    /// Set the zoom factor of the view
    #[wasm_bindgen(js_name = setZoomFactor)]
    pub fn set_zoom_factor(&mut self, zoom_factor: f64) -> Result<(), JsValue> {
        self.app.set_zoom_factor(zoom_factor);
        Ok(())
    }

    /// Set the center of the view in ICRS coosys
    ///
    /// The core works in ICRS system so
    /// the location must be given in this system
    ///
    /// # Arguments
    ///
    /// * `lon` - A longitude in degrees
    /// * `lat` - A latitude in degrees
    #[wasm_bindgen(js_name = setCenter)]
    pub fn set_center(&mut self, lon: f64, lat: f64) -> Result<(), JsValue> {
        let location = LonLatT::new(ArcDeg(lon).into(), ArcDeg(lat).into());

        self.app.set_center(&location);

        Ok(())
    }

    #[wasm_bindgen(js_name = lockNorthUp)]
    pub fn lock_north_up(&mut self) {
        self.app.lock_north_up();
    }

    /// Get the center of the view
    ///
    /// This returns a javascript array of size 2.
    /// The first component is the longitude, the second one is the latitude.
    /// The angles are given in degrees.
    #[wasm_bindgen(js_name = getCenter)]
    pub fn get_center(&self) -> Result<Box<[f64]>, JsValue> {
        let center = self.app.get_center();

        let (lon, lat) = (center.lon(), center.lat());

        let lon_deg: ArcDeg<f64> = lon.into();
        let lat_deg: ArcDeg<f64> = lat.into();

        Ok(Box::new([lon_deg.0, lat_deg.0]))
    }

    /// View frame to ICRS coosys conversion
    ///
    /// Coordinates must be given in the ICRS coo system
    ///
    /// # Arguments
    ///
    /// * `lon` - A longitude in degrees
    /// * `lat` - A latitude in degrees
    #[wasm_bindgen(js_name = viewToICRSCooSys)]
    pub fn view_to_icrs_coosys(&self, lon: f64, lat: f64) -> Box<[f64]> {
        let lonlat = LonLatT::new(ArcDeg(lon).into(), ArcDeg(lat).into());

        let res = self.app.view_to_icrs_coosys(&lonlat);

        let lon_deg: ArcDeg<f64> = res.lon().into();
        let lat_deg: ArcDeg<f64> = res.lat().into();

        Box::new([lon_deg.0, lat_deg.0])
    }

    /// World to screen projection
    ///
    /// Coordinates must be given in the ICRS or FK5J2000 coo system
    /// ICRS coordinates are lightly different from FK5J2000 but for aladin lite visualization purposes the different is not noticeable.
    ///
    /// # Arguments
    ///
    /// * `lon` - A longitude in degrees
    /// * `lat` - A latitude in degrees
    #[wasm_bindgen(js_name = world2pix)]
    pub fn world_to_pixel(
        &self,
        mut lon: f64,
        mut lat: f64,
        frame: Option<CooSystem>,
    ) -> Option<Box<[f64]>> {
        if let Some(frame) = frame {
            // first convert the coo to the view frame
            use crate::math::lonlat::LonLat;
            let xyz =
                LonLatT::new(lon.to_radians().to_angle(), lat.to_radians().to_angle()).vector();
            let lonlat = coosys::apply_coo_system(frame, CooSystem::ICRS, &xyz).lonlat();
            lon = lonlat.lon().to_degrees();
            lat = lonlat.lat().to_degrees();
        }

        self.app
            .world_to_screen(lon, lat)
            .map(|v| Box::new([v.x, v.y]) as Box<[f64]>)
    }

    #[wasm_bindgen(js_name = angularDist)]
    pub fn ang_dist(&self, lon1: f64, lat1: f64, lon2: f64, lat2: f64) -> f64 {
        crate::math::lonlat::ang_between_lonlat(
            LonLatT::new(lon1.to_radians().to_angle(), lat1.to_radians().to_angle()),
            LonLatT::new(lon2.to_radians().to_angle(), lat2.to_radians().to_angle()),
        )
        .to_degrees()
    }

    #[wasm_bindgen(js_name = screenToClip)]
    pub fn screen_to_clip(&self, x: f64, y: f64) -> Box<[f64]> {
        let v = self.app.screen_to_clip(&Vector2::new(x, y));

        Box::new([v.x, v.y]) as Box<[f64]>
    }

    #[wasm_bindgen(js_name = worldToScreenVec)]
    pub fn world_to_screen_vec(&self, lon: &[f64], lat: &[f64]) -> Box<[f64]> {
        let vertices = lon
            .iter()
            .zip(lat.iter())
            .flat_map(|(&lon, &lat)| {
                self.app
                    .world_to_screen(lon, lat)
                    .map(|v| [v.x, v.y])
                    .unwrap_or([0.0, 0.0])
            })
            .collect::<Vec<_>>();

        vertices.into_boxed_slice()
    }

    /*#[wasm_bindgen(js_name = drawCatalog)]
    pub fn world_to_screen_vec(&self, lon: &[f64], lat: &[f64], shape: &'static str, pixel_size) -> Box<[f64]> {
        let vertices = Time::measure_perf("projection rust side", || {
            Ok(lon
                .iter()
                .zip(lat.iter())
                .map(|(&lon, &lat)| {
                    let xy = self
                        .app
                        .world_to_screen(lon, lat)
                        .map(|v| [v.x, v.y])
                        .unwrap_or([0.0, 0.0]);

                    xy
                })
                .flatten()
                .collect::<Vec<_>>())
        })
        .unwrap();

        vertices.into_boxed_slice()
    }*/

    #[wasm_bindgen(js_name = setCatalog)]
    pub fn set_catalog(&self, _catalog: &Catalog) {}

    /// Screen to world unprojection
    ///
    /// # Arguments
    ///
    /// * `pos_x` - The x screen coordinate in pixels
    /// * `pos_y` - The y screen coordinate in pixels
    /// * `frame` - If not given, the coo given will be in the current view frame
    #[wasm_bindgen(js_name = pix2world)]
    pub fn pixel_to_world(
        &self,
        pos_x: f64,
        pos_y: f64,
        frame: Option<CooSystem>,
    ) -> Option<Box<[f64]>> {
        self.app
            .screen_to_world(&Vector2::new(pos_x, pos_y))
            .map(|mut lonlat| {
                if let Some(frame) = frame {
                    use crate::math::lonlat::LonLat;
                    let xyz = lonlat.vector();
                    lonlat =
                        coosys::apply_coo_system(self.app.get_coo_system(), frame, &xyz).lonlat();
                }

                let lon_deg: ArcDeg<f64> = lonlat.lon().into();
                let lat_deg: ArcDeg<f64> = lonlat.lat().into();

                Box::new([lon_deg.0, lat_deg.0]) as Box<[f64]>
            })
    }

    /// Signal the backend when the left mouse button has been released.
    ///
    /// This is useful for beginning inerting.
    #[wasm_bindgen(js_name = releaseLeftButtonMouse)]
    pub fn release_left_button_mouse(&mut self) -> Result<(), JsValue> {
        self.app.release_left_button_mouse();

        Ok(())
    }

    #[wasm_bindgen(js_name = setOnTileResolved)]
    pub fn set_on_tile_resolved(&mut self, cb: js_sys::Function) {
        use crate::downloader::request::on_resolved::set_on_resolved_cb;
        set_on_resolved_cb(cb);
    }

    /// Signal the backend when the left mouse button has been pressed.
    #[wasm_bindgen(js_name = pressLeftMouseButton)]
    pub fn press_left_button_mouse(&mut self) -> Result<(), JsValue> {
        self.app.press_left_button_mouse();

        Ok(())
    }

    /// Add a catalog rendered as a heatmap.
    ///
    /// # Arguments
    ///
    /// * `name_catalog` - The name of the catalog
    /// * `data` - The list of the catalog sources.
    /// * `colormap` - The name of the colormap. Check out the list of possible colormaps names `getAvailableColormapList`.
    #[wasm_bindgen(js_name = addCatalog)]
    pub fn add_catalog(
        &mut self,
        name_catalog: String,
        data: JsValue,
        colormap: String,
    ) -> Result<(), JsValue> {
        self.app.add_catalog(name_catalog, data, colormap);

        Ok(())
    }

    /// Set the catalog heatmap colormap
    ///
    /// # Arguments
    ///
    /// * `name_catalog` - The name of the catalog to apply this change to
    /// * `colormap` - The name of the colormap. Check out the list of possible colormaps names `getAvailableColormapList`.
    ///
    /// # Panics
    ///
    /// If the catalog has not been found
    #[wasm_bindgen(js_name = isCatalogLoaded)]
    pub fn is_catalog_loaded(&mut self) -> Result<bool, JsValue> {
        let cat_loaded = self.app.is_catalog_loaded();
        Ok(cat_loaded)
    }

    /// Set the catalog heatmap opacity
    ///
    /// # Arguments
    ///
    /// * `name_catalog` - The name of the catalog to apply this change to
    /// * `opacity` - The opacity factor (between 0.0 and 1.0)
    ///
    /// # Panics
    ///
    /// If the catalog has not been found
    #[wasm_bindgen(js_name = setCatalogOpacity)]
    pub fn set_catalog_opacity(
        &mut self,
        name_catalog: String,
        opacity: f32,
    ) -> Result<(), JsValue> {
        self.app.set_catalog_opacity(name_catalog, opacity)?;

        Ok(())
    }

    /// Set the kernel strength for the catalog heatmap rendering
    ///
    /// # Arguments
    ///
    /// * `name_catalog` - The name of the catalog to apply this change to
    /// * `strength` - The strength of the kernel
    ///
    /// # Panics
    ///
    /// If the catalog has not been found
    #[wasm_bindgen(js_name = setCatalogKernelStrength)]
    pub fn set_kernel_strength(
        &mut self,
        name_catalog: String,
        strength: f32,
    ) -> Result<(), JsValue> {
        self.app.set_kernel_strength(name_catalog, strength)?;

        Ok(())
    }

    /// Project a great circle arc on the screen
    ///
    /// # Returns
    ///
    /// A list of xy screen coordinates defining the projected line.
    /// The algorithm involved is recursive and can return different number of
    /// control points depending on the projection used and therefore
    /// the deformation of the line.
    ///
    /// # Arguments
    ///
    /// * `lon1` - The longitude in degrees of the starting line point
    /// * `lat1` - The latitude in degrees of the starting line point
    /// * `lon2` - The longitude in degrees of the ending line point
    /// * `lat2` - The latitude in degrees of the ending line point
    #[wasm_bindgen(js_name = projectGreatCircleArc)]
    pub fn project_great_circle_arc(
        &self,
        lon1: f64,
        lat1: f64,
        lon2: f64,
        lat2: f64,
    ) -> Result<Box<[f64]>, JsValue> {
        let vertices = crate::renderable::line::great_circle_arc::project(
            lon1.to_radians(),
            lat1.to_radians(),
            lon2.to_radians(),
            lat2.to_radians(),
            &self.app.camera,
            &self.app.projection,
        );

        let vertices = vertices
            .into_iter()
            .flat_map(|ndc| {
                let sxy = crate::math::projection::ndc_to_screen_space(&ndc, &self.app.camera);
                [sxy.x, sxy.y]
            })
            .collect::<Vec<_>>();

        Ok(vertices.into_boxed_slice())
    }

    /// Get the list of colormap supported
    ///
    /// This list must be updated whenever a new colormap is added
    /// in core/img/colormaps/colormaps.png
    #[wasm_bindgen(js_name = getAvailableColormapList)]
    pub fn get_available_colormap_list(&self) -> Result<Vec<JsValue>, JsValue> {
        let colormaps = self
            .app
            .get_colormaps()
            .get_list_available_colormaps()
            .iter()
            .map(|s| JsValue::from_str(s))
            .collect::<Vec<_>>();

        Ok(colormaps)
    }

    #[wasm_bindgen(js_name = createCustomColormap)]
    pub fn add_custom_colormap(
        &mut self,
        label: String,
        hex_colors: Vec<JsValue>,
    ) -> Result<(), JsValue> {
        let rgba_colors: Result<Vec<_>, JsValue> = hex_colors
            .into_iter()
            .map(|hex_color| {
                let hex_color = serde_wasm_bindgen::from_value(hex_color)?;
                let color = Color::hexToRgba(hex_color);
                let color_rgba: ColorRGBA = color.try_into()?;

                Ok(colorgrad::Color::new(
                    color_rgba.r as f64,
                    color_rgba.g as f64,
                    color_rgba.b as f64,
                    color_rgba.a as f64,
                ))
            })
            .collect();

        let grad = colorgrad::CustomGradient::new()
            .colors(&rgba_colors?)
            .build()
            .map_err(|err| JsValue::from_str(&format!("{err:?}")))?;

        let cmap = Colormap::new(&label, grad);
        self.app.add_cmap(label, cmap)?;
        Ok(())
    }

    /// Get the image canvas where the webgl rendering is done
    #[wasm_bindgen(js_name = canvas)]
    pub fn get_gl_canvas(&mut self) -> Result<Option<js_sys::Object>, JsValue> {
        let canvas = self.app.get_gl_canvas();
        Ok(canvas)
    }

    /// Read the pixel value
    ///
    /// The current implementation only returns the pixel value
    /// of the first hips of the `layer` specified.
    ///
    /// # Returns
    ///
    /// - An array of 3 items (rgb) for JPG tiles
    /// - An array of 4 items (rgba) for PNG tiles
    /// - A single value for FITS tiles
    ///
    /// # Arguments
    ///
    /// * `x` - The x screen coordinate in pixels
    /// * `y` - The y screen coordinate in pixels
    /// * `base_url` - The base url of the hips identifying it
    #[wasm_bindgen(js_name = probePixel)]
    pub fn probe_pixel(&self, x: f64, y: f64, layer: String) -> Result<JsValue, JsValue> {
        self.app.read_pixel(x, y, layer.as_str())
    }

    #[wasm_bindgen(js_name = probeLineOfPixels)]
    pub fn probe_line_of_pixels(
        &self,
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        layer: String,
    ) -> Result<Vec<JsValue>, JsValue> {
        self.app.read_line_of_pixels(x1, y1, x2, y2, layer.as_str())
    }

    #[wasm_bindgen(js_name = getVisibleCells)]
    pub fn get_visible_cells(&self, depth: u8) -> Result<JsValue, JsValue> {
        let cells = self.app.get_visible_cells(depth);
        Ok(serde_wasm_bindgen::to_value(&cells)?)
    }

    #[wasm_bindgen(js_name = drawGridLabels)]
    pub fn draw_grid_labels(&mut self) -> Result<(), JsValue> {
        self.app.draw_grid_labels()
    }

    #[wasm_bindgen(js_name = parseVOTable)]
    pub fn parse_votable(&mut self, _s: &str) -> Result<JsValue, JsValue> {
        /*let votable: VOTableWrapper<votable::impls::mem::InMemTableDataRows> =
            votable::votable::VOTableWrapper::from_ivoa_xml_str(s)
                .map_err(|err| JsValue::from_str(&format!("Error parsing votable: {:?}", err)))?;

        let votable = serde_wasm_bindgen::to_value(&votable)
            .map_err(|_| JsValue::from_str("cannot convert votable to js type"))?;

        Ok(votable)*/
        Ok(JsValue::null())
    }

    #[wasm_bindgen(js_name = addJSONMoc)]
    pub fn add_json_moc(&mut self, options: MOCOptions, data: &JsValue) -> Result<(), JsValue> {
        let str: String = js_sys::JSON::stringify(data)?.into();

        let smoc = SpaceMoc::from_json(&str)?;
        self.app.add_moc(smoc, options)?;

        Ok(())
    }

    #[wasm_bindgen(js_name = addFITSMOC)]
    pub fn add_fits_moc(&mut self, options: MOCOptions, data: &[u8]) -> Result<(), JsValue> {
        //let bytes = js_sys::Uint8Array::new(array_buffer).to_vec();
        let smoc = SpaceMoc::from_fits_raw_bytes(data)?;
        self.app.add_moc(smoc, options)?;

        Ok(())
    }

    #[wasm_bindgen(js_name = addConeMOC)]
    pub fn add_cone_moc(
        &mut self,
        options: MOCOptions,
        ra_deg: f64,
        dec_deg: f64,
        rad_deg: f64,
    ) -> Result<(), JsValue> {
        let tile_d = self.app.get_norder();
        let pixel_d = tile_d + 9;
        let moc = SpaceMoc::from_cone(
            &LonLatT::new(
                ra_deg.to_radians().to_angle(),
                dec_deg.to_radians().to_angle(),
            ),
            rad_deg.to_radians(),
            pixel_d as u8 - 1,
        );

        self.app.add_moc(moc, options)?;

        Ok(())
    }

    #[wasm_bindgen(js_name = addPolyMOC)]
    pub fn add_poly_moc(
        &mut self,
        params: MOCOptions,
        ra_deg: &[f64],
        dec_deg: &[f64],
    ) -> Result<(), JsValue> {
        let tile_d = self.app.get_norder();
        let pixel_d = tile_d + 9;

        let vertex_it = ra_deg
            .iter()
            .zip(dec_deg.iter())
            .map(|(ra, dec)| -> Vector3<f64> {
                let lonlat = LonLatT(ra.to_radians().to_angle(), dec.to_radians().to_angle());
                lonlat.vector()
            });

        let v_in = &Vector3::new(1.0, 0.0, 0.0);

        let mut moc = SpaceMoc::from_3d_coos(pixel_d as u8 - 1, vertex_it, v_in);
        if moc.sky_fraction() > 0.5 {
            moc = moc.not();
        }

        self.app.add_moc(moc, params)?;

        Ok(())
    }

    #[wasm_bindgen(js_name = removeMoc)]
    pub fn remove_moc(&mut self, moc_uuid: String) -> Result<(), JsValue> {
        self.app.remove_moc(&moc_uuid)?;

        Ok(())
    }

    #[wasm_bindgen(js_name = setMocParams)]
    pub fn set_moc_options(&mut self, options: MOCOptions) -> Result<(), JsValue> {
        self.app.set_moc_options(options)?;

        Ok(())
    }

    #[wasm_bindgen(js_name = mocContains)]
    pub fn moc_contains(&mut self, moc_uuid: String, lon: f64, lat: f64) -> Result<bool, JsValue> {
        let moc = self
            .app
            .get_moc(&moc_uuid)
            .ok_or_else(|| JsValue::from(js_sys::Error::new("MOC not found")))?;
        let location = LonLatT::new(ArcDeg(lon).into(), ArcDeg(lat).into());

        Ok(moc.contains_lonlat(&location))
    }

    #[wasm_bindgen(js_name = mocSerialize)]
    pub fn moc_serialize(
        &mut self,
        moc_uuid: String,
        _format: String, // todo support the fits/ascii serialization
    ) -> Result<JsValue, JsValue> {
        let moc = self
            .app
            .get_moc(&moc_uuid)
            .ok_or_else(|| JsValue::from(js_sys::Error::new("MOC not found")))?;

        let json = moc.serialize_to_json()?;

        serde_wasm_bindgen::to_value(&json).map_err(|err| JsValue::from_str(&format!("{err:?}")))
    }

    #[wasm_bindgen(js_name = getMOCSkyFraction)]
    pub fn get_moc_sky_fraction(&mut self, moc_uuid: String) -> f32 {
        if let Some(moc) = self.app.get_moc(&moc_uuid) {
            moc.sky_fraction() as f32
        } else {
            0.0
        }
    }
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct LonLat {
    pub lon: f64,
    pub lat: f64,
}

#[wasm_bindgen]
#[derive(Clone, Copy)]
pub struct HPXVertices {
    pub v1: LonLat,
    pub v2: LonLat,
    pub v3: LonLat,
    pub v4: LonLat,
}

/* HEALPix utils functions */
fn hpx_depth(nside: u32) -> Result<u8, JsValue> {
    if nside.is_power_of_two() && nside <= 1 << 29 {
        Ok(crate::healpix::cell::nside2depth(nside))
    } else {
        Err(js_sys::Error::new(&format!(
            "nside must be a power of two between 1 and 2^29, got {nside}"
        ))
        .into())
    }
}

fn hpx_check_ipix(nside: u32, ipix: &[u64]) -> Result<u8, JsValue> {
    let depth = hpx_depth(nside)?;
    let n_cells = 12 * (nside as u64) * (nside as u64);
    if let Some(i) = ipix.iter().find(|&&i| i >= n_cells) {
        return Err(
            js_sys::Error::new(&format!("ipix {i} is out of range for nside {nside}")).into(),
        );
    }
    Ok(depth)
}

#[wasm_bindgen(js_name = HEALPixVertices)]
pub fn hpx_vertices(nside: u32, ipix: &[u64]) -> Result<Box<[HPXVertices]>, JsValue> {
    let depth = hpx_check_ipix(nside, ipix)?;
    let vertices = ipix
        .iter()
        .map(|i| {
            let cell = HEALPixCell(depth, *i);
            let vertices = cell.vertices();
            HPXVertices {
                v1: LonLat {
                    lon: vertices[0].0,
                    lat: vertices[0].1,
                },
                v2: LonLat {
                    lon: vertices[1].0,
                    lat: vertices[1].1,
                },
                v3: LonLat {
                    lon: vertices[2].0,
                    lat: vertices[2].1,
                },
                v4: LonLat {
                    lon: vertices[3].0,
                    lat: vertices[3].1,
                },
            }
        })
        .collect::<Vec<_>>()
        .into_boxed_slice();

    Ok(vertices)
}

#[wasm_bindgen(js_name = HEALPixPix2Ang)]
pub fn hpx_pix2ang(nside: u32, ipix: &[u64]) -> Result<Box<[LonLat]>, JsValue> {
    let depth = hpx_check_ipix(nside, ipix)?;
    let vertices = ipix
        .iter()
        .map(|i| {
            let cell = HEALPixCell(depth, *i);
            let (lon, lat) = cell.center();

            LonLat { lon, lat }
        })
        .collect::<Vec<_>>()
        .into_boxed_slice();

    Ok(vertices)
}

#[wasm_bindgen(js_name = HEALPixAng2Pix)]
pub fn hpx_ang2pix(nside: u32, lon: &[f64], lat: &[f64]) -> Result<Box<[u64]>, JsValue> {
    let depth = hpx_depth(nside)?;
    if lon.len() != lat.len() {
        return Err(js_sys::Error::new("lon and lat must have the same length").into());
    }
    if let Some((lon, lat)) = lon.iter().zip(lat.iter()).find(|(lon, lat)| {
        !lon.is_finite()
            || !(-std::f64::consts::FRAC_PI_2..=std::f64::consts::FRAC_PI_2).contains(*lat)
    }) {
        return Err(js_sys::Error::new(&format!(
            "invalid position (lon: {lon}, lat: {lat}): lon must be finite and lat in [-pi/2, pi/2] (radians)"
        ))
        .into());
    }
    let vertices = lon
        .iter()
        .zip(lat.iter())
        .map(|(&lon, &lat)| {
            let cell = HEALPixCell::new(depth, lon, lat);

            cell.idx()
        })
        .collect::<Vec<_>>()
        .into_boxed_slice();

    Ok(vertices)
}
