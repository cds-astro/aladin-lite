#[derive(PartialEq, Clone, Copy)]
pub enum UserAction {
    Zooming = 1,
    Unzooming = 2,
    Moving = 3,
    Starting = 4,
}

use web_sys::WebGl2RenderingContext;
// Longitude reversed identity matrix
const ID_R: &Matrix3<f64> = &Matrix3::new(-1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0);

use super::{fov::FieldOfView, view_hpx_cells::ViewHpxCells};
use crate::healpix::cell::HEALPixCell;
use crate::healpix::moc::SpaceMoc;
use crate::math::angle::ToAngle;
use crate::math::{projection::coo_space::XYZModel, projection::domain::sdf::ProjDef};
use cgmath::{InnerSpace, Vector3};

use cgmath::{Matrix3, Vector2};
const APERTURE_LOWER_LIMIT_RAD: f64 = (1.0_f64 / 36000.0).to_radians();
const ZOOM_FACTOR_UPPER_LIMIT: f64 = 2.0;

pub struct CameraViewPort {
    // The field of view angle
    aperture: f64,
    aperture_y: f64,
    // The rotation of the camera
    center: Vector3<f64>,
    w2m_rot: Rotation<f64>,

    w2m: Matrix3<f64>,
    m2w: Matrix3<f64>,
    // The width over height ratio
    aspect: f32,
    // The width of the screen in pixels
    width: f32,
    // The height of the screen in pixels
    height: f32,
    // dpi. Equals to 1.0 normally but HDI screens
    // can have greater values. For macbook pro retina screen, this
    // should be equal to 2
    dpi: f32,

    // HEALPix depth of 512 large tiles
    texture_depth: u8,

    // Internal variable used for projection purposes
    ndc_to_clip: Vector2<f64>,
    zoom_factor: f64,
    // The vertices in model space of the camera
    // This is useful for computing views according
    // to different image surveys
    fov: FieldOfView,
    // A data structure storing HEALPix cells contained in the fov
    // for different frame and depth
    view_hpx_cells: ViewHpxCells,

    // A flag telling whether the camera has been moved during the frame
    moved: bool,
    // A flag telling whether the camera has zoomed during the frame
    zoomed: bool,

    // Tag the last action done by the user
    last_user_action: UserAction,

    // longitude reversed flag
    is_allsky: bool,

    // Time when the camera has moved
    time_last_move: Time,

    // A reference to the WebGL2 context
    gl: WebGlContext,
    coo_sys: CooSystem,
    reversed_longitude: bool,

    // min field of view, by default 0.1 arcsec
    pub(crate) min_fov: Option<f64>,
    // an optional max field of view
    pub(crate) max_fov: Option<f64>,

    scissor_w: f64,
    scissor_h: f64,
}
use al_api::coo_system::CooSystem;
use al_core::WebGlContext;

use crate::{
    coosys,
    math::{angle::Angle, projection::Projection, rotation::Rotation},
};

use crate::LonLatT;
use cgmath::SquareMatrix;
use wasm_bindgen::JsCast;

const MAX_DPI_LIMIT: f32 = 2.0;
use crate::math;
use crate::time::Time;
use crate::Abort;
impl CameraViewPort {
    pub fn new(
        gl: &WebGlContext,
        coo_sys: CooSystem,
        projection: &ProjectionType,
    ) -> CameraViewPort {
        let last_user_action = UserAction::Starting;

        let aperture = projection.aperture_start().to_radians();
        let aperture_y = aperture;

        let w2m = Matrix3::identity();
        let m2w = w2m;
        let center = Vector3::new(0.0, 0.0, 0.0);
        let moved = false;
        let zoomed = false;

        let w2m_rot = Rotation::zero();

        // Get the initial size of the window
        let window = web_sys::window().unwrap_abort();
        let width = window.inner_width().unwrap_abort().as_f64().unwrap_abort() as f32;
        let height = window.inner_height().unwrap_abort().as_f64().unwrap_abort() as f32;
        // Clamp it to 3 at maximum, this for limiting the number of pixels drawn
        let dpi = if window.device_pixel_ratio() as f32 > MAX_DPI_LIMIT {
            MAX_DPI_LIMIT
        } else {
            window.device_pixel_ratio() as f32
        };

        let width = width * dpi;
        let height = height * dpi;

        let scissor_w = width as f64;
        let scissor_h = height as f64;

        let aspect = height / width;
        let ndc_to_clip = Vector2::new(1.0, (height as f64) / (width as f64));
        let zoom_factor = 1.0;

        let fov = FieldOfView::new(&ndc_to_clip, zoom_factor, &w2m, projection);
        let gl = gl.clone();

        let is_allsky = true;
        let time_last_move = Time::now();
        let reversed_longitude = false;

        let texture_depth = 0;

        let view_hpx_cells = ViewHpxCells::new();
        CameraViewPort {
            // The field of view angle
            aperture,
            aperture_y,

            center,
            // The rotation of the cameraq
            w2m_rot,
            w2m,
            m2w,

            dpi,
            // The width over height ratio
            aspect,
            // The width of the screen in pixels
            width,
            // The height of the screen in pixels
            height,
            is_allsky,

            // Internal variable used for projection purposes
            ndc_to_clip,
            zoom_factor,
            // The field of view
            fov,
            view_hpx_cells,
            // A flag telling whether the camera has been moved during the frame
            moved,
            // A flag telling if the camera has zoomed during the frame
            zoomed,

            // Tag the last action done by the user
            last_user_action,
            // Time when the camera has moved
            // for the last time
            time_last_move,

            texture_depth,

            // A reference to the WebGL2 context
            gl,
            // coo system
            coo_sys,
            // a flag telling if the viewport has a reversed longitude axis
            reversed_longitude,

            min_fov: None,
            max_fov: None,

            scissor_w,
            scissor_h,
        }
    }

    pub fn register_view_frame(&mut self, frame: CooSystem, proj: &ProjectionType) {
        self.view_hpx_cells.register_frame(
            self.texture_depth,
            &self.fov,
            &self.center,
            self.coo_sys,
            proj,
            frame,
        );
    }

    pub fn unregister_view_frame(&mut self, frame: CooSystem, proj: &ProjectionType) {
        self.view_hpx_cells.unregister_frame(
            self.texture_depth,
            &self.fov,
            &self.center,
            self.coo_sys,
            proj,
            frame,
        );
    }

    /*pub fn has_new_hpx_cells(&mut self) -> bool {
        self.view_hpx_cells.has_changed()
    }*/

    pub fn get_cov(&self, frame: CooSystem) -> &SpaceMoc {
        self.view_hpx_cells.get_cov(frame)
    }

    pub fn intersects_hpx_cell(&self, cell: &HEALPixCell, frame: CooSystem) -> bool {
        self.view_hpx_cells.intersects_hpx_cell(cell, frame)
    }

    pub fn get_hpx_cells(
        &self,
        depth: u8,
        frame: CooSystem,
    ) -> Box<dyn Iterator<Item = HEALPixCell> + '_> {
        self.view_hpx_cells.get_cells(depth, frame)
    }

    // This method has the role to determine the render mode based on the fov
    // For large FoV, raytracing drawing mode, rasterizer otherwise
    pub fn is_raytracing(&self, proj: &ProjectionType) -> bool {
        // Check whether the tile depth is 0 for square projection
        // definition domains i.e. Mercator
        if self.is_allsky() {
            return true;
        }

        // check the projection
        match proj {
            ProjectionType::Tan(_) => self.aperture >= 100.0_f64.to_radians(),
            ProjectionType::Mer(_) => self.aperture >= 120.0_f64.to_radians(),
            ProjectionType::Stg(_) => self.aperture >= 200.0_f64.to_radians(),
            ProjectionType::Sin(_) => false,
            ProjectionType::Ait(_) => self.aperture >= 100.0_f64.to_radians(),
            ProjectionType::Mol(_) => self.aperture >= 100.0_f64.to_radians(),
            ProjectionType::Zea(_) => self.aperture >= 140.0_f64.to_radians(),
            _ => self.aperture >= 140.0_f64.to_radians(),
        }
    }

    /// Several views can share the same WebGL context: set back the canvas size,
    /// the viewport and the scissor of this view before drawing it
    pub fn bind_viewport(&mut self) {
        let canvas = self
            .gl
            .canvas()
            .unwrap_abort()
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .unwrap_abort();

        // Resizing a canvas reallocates it, only do it when the size differs
        if canvas.width() != self.width as u32 || canvas.height() != self.height as u32 {
            canvas.set_width(self.width as u32);
            canvas.set_height(self.height as u32);
        }

        self.gl
            .viewport(0, 0, self.width as i32, self.height as i32);
        self.recompute_scissor();
    }

    fn recompute_scissor(&mut self) {
        // Clear all the screen before updating the scissor
        //self.gl.scissor(0, 0, self.width as i32, self.height as i32);
        //self.gl.clear(web_sys::WebGl2RenderingContext::COLOR_BUFFER_BIT);

        // Width and Height of the clipping space
        const WC: f64 = 2.0;
        const HC: f64 = 2.0;

        let tl_c = Vector2::new(-WC * 0.5, HC * 0.5);
        let tr_c = Vector2::new(WC * 0.5, HC * 0.5);
        let br_c = Vector2::new(WC * 0.5, -HC * 0.5);
        let mut tl_s = crate::math::projection::clip_to_screen_space(&tl_c, self);
        let mut tr_s = crate::math::projection::clip_to_screen_space(&tr_c, self);
        let mut br_s = crate::math::projection::clip_to_screen_space(&br_c, self);

        tl_s.x *= self.dpi as f64;
        tl_s.y *= self.dpi as f64;

        tr_s.x *= self.dpi as f64;
        tr_s.y *= self.dpi as f64;

        br_s.x *= self.dpi as f64;
        br_s.y *= self.dpi as f64;

        let w = (tr_s.x - tl_s.x).min(self.width as f64);
        let h = (br_s.y - tr_s.y).min(self.height as f64);

        self.scissor_w = w;
        self.scissor_h = h;

        // Specify a scissor here
        self.gl.scissor(
            (tl_s.x as i32).max(0),
            (tl_s.y as i32).max(0),
            w as i32,
            h as i32,
        );
    }

    pub fn set_screen_size(&mut self, width: f32, height: f32, projection: &ProjectionType) {
        let old_w = self.width;
        self.width = width * self.dpi;
        self.height = height * self.dpi;

        self.aspect = width / height;
        // Compute the new clip zoom factor
        self.compute_ndc_to_clip_factor(projection);

        self.set_zoom_factor(self.zoom_factor * ((self.width / old_w) as f64), projection);

        //self.set_aperture(self.aperture * ((self.width / old_w) as f64), projection);

        let proj_area = projection.get_area();
        self.is_allsky = !proj_area.is_in(&math::projection::ndc_to_clip_space(
            &Vector2::new(-1.0, -1.0),
            self,
        ));

        // Update the size of the canvas
        let canvas = self
            .gl
            .canvas()
            .unwrap_abort()
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .unwrap_abort();

        canvas.set_width(self.width as u32);
        canvas.set_height(self.height as u32);
        // Once the canvas size is changed, we have to set the viewport as well
        self.gl
            .viewport(0, 0, self.width as i32, self.height as i32);
        // Once it is done, recompute the scissor
        self.recompute_scissor();
    }

    pub fn compute_ndc_to_clip_factor(&mut self, proj: &ProjectionType) {
        self.ndc_to_clip = Vector2::new(1.0, (self.height as f64) / (self.width as f64));

        let bounds_size_ratio = proj.bounds_size_ratio();
        self.ndc_to_clip.y *= bounds_size_ratio;
    }

    pub fn set_projection(&mut self, proj: &ProjectionType) {
        // Compute the new clip zoom factor
        self.compute_ndc_to_clip_factor(proj);
        self.set_aperture(self.aperture, proj);
    }

    /// Give a FoV range in radians
    pub(crate) fn set_fov_range(
        &mut self,
        mut min_fov: Option<f64>,
        mut max_fov: Option<f64>,
        proj: &ProjectionType,
    ) {
        // Invert the min and max bounds if min > max
        if let (Some(min_fov), Some(max_fov)) = (min_fov.as_mut(), max_fov.as_mut()) {
            if *max_fov < *min_fov {
                std::mem::swap(max_fov, min_fov);
            }
        }

        self.min_fov = min_fov;
        self.max_fov = max_fov;

        self.set_aperture(self.aperture, proj);
    }

    pub(crate) fn at_zoom_boundaries(&self, proj: &ProjectionType) -> bool {
        // The zoom factor cannot exceed an upper limit
        if self.zoom_factor >= ZOOM_FACTOR_UPPER_LIMIT {
            return true;
        }

        // The field of view cannot go deeper a lower limit
        if self.aperture <= APERTURE_LOWER_LIMIT_RAD {
            return true;
        }

        // The field of view might be forced in a user defined range
        if let Some(min_fov) = self.min_fov {
            if self.aperture <= min_fov {
                return true;
            }
        }
        if let Some(max_fov) = self.max_fov {
            if self.aperture >= max_fov {
                return true;
            }
        }

        let can_unzoom_more = !matches!(
            proj,
            ProjectionType::Tan(_) | ProjectionType::Mer(_) | ProjectionType::Stg(_)
        );

        !can_unzoom_more && self.zoom_factor >= 1.0
    }

    pub(crate) fn set_aperture(&mut self, mut aperture: f64, proj: &ProjectionType) {
        // Force the given aperture by a range given by the user
        if let Some(min_fov) = self.min_fov {
            aperture = aperture.max(min_fov);
        }

        if let Some(max_fov) = self.max_fov {
            aperture = aperture.min(max_fov);
        }

        // Limit internally the aperture to 0.1 arcsec
        aperture = aperture.max(APERTURE_LOWER_LIMIT_RAD);

        // Checking if we are zooming or unzooming
        // This is used internaly for the raytracer to compute
        // blending between tiles and their parents (or children)
        self.last_user_action = if self.get_aperture() > aperture {
            UserAction::Zooming
        } else if self.get_aperture() < aperture {
            UserAction::Unzooming
        } else {
            self.last_user_action
        };

        let can_unzoom_more = !matches!(
            proj,
            ProjectionType::Tan(_) | ProjectionType::Mer(_) | ProjectionType::Stg(_)
        );

        let aperture_start: f64 = proj.aperture_start().to_radians();

        self.zoom_factor = if aperture > aperture_start {
            if can_unzoom_more {
                aperture / aperture_start
            } else {
                1.0
            }
        } else {
            // Compute the new clip zoom factor
            let a = aperture.abs();

            let v0 = math::lonlat::radec_to_xyz(-a.to_angle() / 2.0, 0.0.to_angle());
            let v1 = math::lonlat::radec_to_xyz(a.to_angle() / 2.0, 0.0.to_angle());

            // Vertex in the WCS of the FOV
            if let (Some(p0), Some(p1)) =
                (proj.world_to_clip_space(&v0), proj.world_to_clip_space(&v1))
            {
                (0.5 * (p1.x - p0.x).abs()).min(1.0)
            } else {
                1.0
            }
        };

        // Limit the zoom factor to not unzoom too much
        self.zoom_factor = self.zoom_factor.min(ZOOM_FACTOR_UPPER_LIMIT);

        // Limit later the aperture to aperture_start
        self.aperture = aperture.min(aperture_start);

        if self.scissor_h < (self.height - 1.0).into() {
            self.aperture_y = aperture_start;
        } else {
            self.aperture_y = self.aperture / (self.aspect as f64);
        }

        // Project this vertex into the screen
        self.moved = true;
        self.zoomed = true;
        self.time_last_move = Time::now();

        self.fov
            .set_aperture(&self.ndc_to_clip, self.zoom_factor, &self.w2m, proj);

        let proj_area = proj.get_area();
        self.is_allsky = !proj_area.is_in(&math::projection::ndc_to_clip_space(
            &Vector2::new(-1.0, -1.0),
            self,
        ));

        self.compute_texture_depth();

        // Recompute the scissor with the new aperture
        self.recompute_scissor();

        // Compute the hpx cells
        self.view_hpx_cells.update(
            self.texture_depth,
            &self.fov,
            &self.center,
            self.get_coo_system(),
            proj,
        );
    }

    pub(crate) fn set_zoom_factor(&mut self, zoom_factor: f64, proj: &ProjectionType) {
        // Checking if we are zooming or unzooming
        // This is used internaly for the raytracer to compute
        // blending between tiles and their parents (or children)
        self.last_user_action = if self.zoom_factor > zoom_factor {
            UserAction::Zooming
        } else if self.zoom_factor < zoom_factor {
            UserAction::Unzooming
        } else {
            self.last_user_action
        };

        let can_unzoom_more = !matches!(
            proj,
            ProjectionType::Tan(_) | ProjectionType::Mer(_) | ProjectionType::Stg(_)
        );

        // Set the zoom factor
        self.zoom_factor = zoom_factor;
        // Limit it to prevent unzooming infinitely
        self.zoom_factor = self.zoom_factor.min(ZOOM_FACTOR_UPPER_LIMIT);

        let aperture_start = proj.aperture_start().to_radians();

        // clamp it to one if we cannot unzoom more (because of the projection)
        let aperture = if !can_unzoom_more && zoom_factor >= 1.0 {
            self.zoom_factor = 1.0;

            aperture_start
        } else if can_unzoom_more && zoom_factor >= 1.0 {
            aperture_start
        } else {
            // zoom_factor < 1.0
            if let Some((lon, _)) = proj
                .clip_to_world_space(&Vector2::new(self.zoom_factor, 0.0))
                .map(|xyz| math::lonlat::xyz_to_radec(&xyz))
            {
                lon.to_radians().abs() * 2.0
            } else {
                aperture_start
            }
        };

        // Force the given aperture to be in an optional range given by the user
        let mut clamped_aperture = aperture;
        if let Some(min_fov) = self.min_fov {
            clamped_aperture = clamped_aperture.max(min_fov);
        }

        if let Some(max_fov) = self.max_fov {
            clamped_aperture = clamped_aperture.min(max_fov);
        }

        // The aperture must also be > to a lower limit
        clamped_aperture = clamped_aperture.max(APERTURE_LOWER_LIMIT_RAD);

        if clamped_aperture != aperture {
            // there has been a clamping of the aperture, then we recompute the zoom factor
            // with the new clamped aperture
            self.set_aperture(clamped_aperture, proj);
            return;
        }

        self.aperture = aperture;

        if self.scissor_h < (self.height - 1.0).into() {
            self.aperture_y = aperture_start;
        } else {
            self.aperture_y = self.aperture / (self.aspect as f64);
        }

        // Project this vertex into the screen
        self.moved = true;
        self.zoomed = true;
        self.time_last_move = Time::now();

        self.fov
            .set_aperture(&self.ndc_to_clip, self.zoom_factor, &self.w2m, proj);

        let proj_area = proj.get_area();
        self.is_allsky = !proj_area.is_in(&math::projection::ndc_to_clip_space(
            &Vector2::new(-1.0, -1.0),
            self,
        ));

        self.compute_texture_depth();

        // recompute the scissor with the new aperture
        self.recompute_scissor();

        // compute the hpx cells
        self.view_hpx_cells.update(
            self.texture_depth,
            &self.fov,
            &self.center,
            self.get_coo_system(),
            proj,
        );
    }

    fn compute_texture_depth(&mut self) {
        // Compute a depth from a number of pixels on screen
        /*let width = self.width;
                let aperture = self.aperture as f32;

                let angle_per_pixel = aperture / width;

                let two_power_two_times_depth_pixel =
                    std::f32::consts::PI / (3.0 * angle_per_pixel * angle_per_pixel);
                let depth_pixel = (two_power_two_times_depth_pixel.log2() / 2.0).ceil() as u32;

                //let survey_max_depth = conf.get_max_depth();
                // The depth of the texture
                // A texture of 512x512 pixels will have a depth of 9
                const DEPTH_OFFSET_TEXTURE: u32 = 9;
                // The depth of the texture corresponds to the depth of a pixel
                // minus the offset depth of the texture
                self.texture_depth = if DEPTH_OFFSET_TEXTURE > depth_pixel {
                    0_u8
                } else {
                    (depth_pixel - DEPTH_OFFSET_TEXTURE) as u8
                };
        */
        let w_screen_device_px = self.width as f64 / (self.dpi as f64);
        //let depth_pixel = 29_usize;

        let pixel_angle_rad = self.get_aperture() / w_screen_device_px;

        // Find the smallest depth such that MEAN_HPX_CELL_RES[depth] > pixel_angle_rad
        let depth_pixel = match crate::healpix::utils::MEAN_HPX_CELL_RES.binary_search_by(|&res| {
            if res < pixel_angle_rad {
                std::cmp::Ordering::Greater
            } else if res > pixel_angle_rad {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        }) {
            Ok(idx) => idx, // exact match
            Err(idx) => idx,
        };

        const DEPTH_OFFSET_TEXTURE: usize = 9;
        self.texture_depth = if DEPTH_OFFSET_TEXTURE > depth_pixel {
            0_u8
        } else {
            (depth_pixel - DEPTH_OFFSET_TEXTURE) as u8
        };
    }

    pub fn get_tile_depth(&self) -> u8 {
        self.texture_depth
    }

    pub fn apply_axis_rotation(
        &mut self,
        axis: &cgmath::Vector3<f64>,
        angle: Angle<f64>,
        proj: &ProjectionType,
    ) {
        // Rotate the axis:
        let drot = Rotation::from_axis_angle(axis, angle);
        self.w2m_rot = drot * self.w2m_rot;

        self.update_rot_matrices(proj);
    }

    pub fn apply_lonlat_rotation(
        &mut self,
        dlon: Angle<f64>,
        dlat: Angle<f64>,
        proj: &ProjectionType,
    ) {
        let center = self.get_center();
        let rot =
            Rotation::from_axis_angle(&Vector3::new(center.z, 0.0, -center.x).normalize(), dlat)
                * Rotation::from_axis_angle(&Vector3::unit_y(), -dlon)
                * Rotation::from_sky_position(center);

        self.set_rotation(&rot, proj);
    }

    /// center lonlat must be given in icrs frame
    pub fn set_center(&mut self, lonlat: &LonLatT<f64>, proj: &ProjectionType) {
        let icrs_pos = lonlat.vector();
        self.set_center_xyz(&icrs_pos, proj);
    }

    pub fn set_center_xyz(&mut self, xyz: &Vector3<f64>, proj: &ProjectionType) {
        let center = CooSystem::ICRS.to(self.get_coo_system()) * xyz;
        let rot_to_center = Rotation::from_sky_position(&center);

        let phi = self.get_position_angle();
        let third_euler_rot = Rotation::from_axis_angle(&center, phi);

        let rot = third_euler_rot * rot_to_center;

        // Apply the rotation to the camera to go
        // to the next lonlat
        self.set_rotation(&rot, proj);
    }

    pub fn set_position_angle(&mut self, phi: Angle<f64>, proj: &ProjectionType) {
        let c = self.center;
        let rot_to_center = Rotation::from_sky_position(&c);
        let third_euler_rot = Rotation::from_axis_angle(&c, phi);

        let total_rot = third_euler_rot * rot_to_center;
        self.set_rotation(&total_rot, proj);
    }

    pub fn set_rotation(&mut self, rot: &Rotation<f64>, proj: &ProjectionType) {
        self.w2m_rot = *rot;

        self.update_rot_matrices(proj);
    }

    pub fn get_field_of_view(&self) -> &FieldOfView {
        &self.fov
    }

    pub fn set_coo_system(&mut self, new_coo_sys: CooSystem, proj: &ProjectionType) {
        // Compute the center position according to the new coordinate frame system
        let new_center = coosys::apply_coo_system(self.coo_sys, new_coo_sys, &self.center);
        // Create a rotation object from that position
        let new_rotation = Rotation::from_sky_position(&new_center);
        // Apply it to the center of the view
        self.set_rotation(&new_rotation, proj);

        // unregister the coo sys
        //self.view_hpx_cells.unregister_frame(self.coo_sys);
        // register the new one
        //self.view_hpx_cells.register_frame(new_coo_sys);
        // recompute the coverage if necessary
        self.view_hpx_cells.update(
            self.texture_depth,
            &self.fov,
            &self.center,
            new_coo_sys,
            proj,
        );

        // Record the new system
        self.coo_sys = new_coo_sys;
    }

    pub fn set_longitude_reversed(&mut self, reversed_longitude: bool, proj: &ProjectionType) {
        if self.reversed_longitude != reversed_longitude {
            self.reversed_longitude = reversed_longitude;

            // Change the cull face, this fixes the display of MOC hpx cells when longitude is reversed
            if self.reversed_longitude {
                self.gl.cull_face(WebGl2RenderingContext::FRONT);
            } else {
                self.gl.cull_face(WebGl2RenderingContext::BACK);
            }

            self.update_rot_matrices(proj);
        }
    }

    pub fn get_longitude_reversed(&self) -> bool {
        self.reversed_longitude
    }

    // Accessors
    pub fn get_w2m(&self) -> &cgmath::Matrix3<f64> {
        &self.w2m
    }

    pub fn get_m2w(&self) -> &cgmath::Matrix3<f64> {
        &self.m2w
    }

    pub fn get_aspect(&self) -> f32 {
        self.aspect
    }

    pub fn get_ndc_to_clip(&self) -> &Vector2<f64> {
        &self.ndc_to_clip
    }

    pub fn get_zoom_factor(&self) -> f64 {
        self.zoom_factor
    }

    pub fn get_vertices(&self) -> Option<&Vec<XYZModel<f64>>> {
        self.fov.get_vertices()
    }

    pub fn get_screen_size(&self) -> Vector2<f32> {
        Vector2::new(self.width, self.height)
    }

    pub fn get_width(&self) -> f32 {
        self.width
    }

    pub fn get_height(&self) -> f32 {
        self.height
    }

    pub fn get_last_user_action(&self) -> UserAction {
        self.last_user_action
    }

    pub fn get_dpi(&self) -> f32 {
        self.dpi
    }

    pub fn has_moved(&self) -> bool {
        self.moved
    }

    pub fn has_zoomed(&self) -> bool {
        self.zoomed
    }

    // Reset moving flag
    pub fn reset(&mut self) {
        self.moved = false;
        self.zoomed = false;
    }

    /// Aperture is given in radians
    #[inline]
    pub fn get_aperture(&self) -> f64 {
        self.aperture
    }

    #[inline]
    pub fn get_aperture_y(&self) -> f64 {
        self.aperture_y
    }

    #[inline]
    pub fn get_center(&self) -> &Vector3<f64> {
        &self.center
    }

    #[inline]
    pub fn is_allsky(&self) -> bool {
        self.is_allsky
    }

    pub fn get_time_of_last_move(&self) -> Time {
        self.time_last_move
    }

    pub fn get_coo_system(&self) -> CooSystem {
        self.coo_sys
    }

    pub fn get_position_angle(&self) -> Angle<f64> {
        (self.w2m.x.y).atan2(self.w2m.y.y).to_angle()
    }
}
use crate::ProjectionType;
use cgmath::Matrix;
//use crate::coo_conversion::CooBaseFloat;
impl CameraViewPort {
    // private methods
    fn update_rot_matrices(&mut self, proj: &ProjectionType) {
        self.w2m = (&(self.w2m_rot)).into();

        if self.reversed_longitude {
            self.w2m = self.w2m * ID_R;
        }
        self.m2w = self.w2m.transpose();

        self.center = self.w2m.z;

        // Rotate the fov vertices
        self.fov.set_rotation(&self.w2m);

        self.time_last_move = Time::now();
        self.last_user_action = UserAction::Moving;
        self.moved = true;

        // compute the hpx cells
        self.view_hpx_cells.update(
            self.texture_depth,
            &self.fov,
            &self.center,
            self.get_coo_system(),
            proj,
        );
    }
}

use al_core::shader::{SendUniforms, ShaderBound};
impl SendUniforms for CameraViewPort {
    fn attach_uniforms<'a>(&self, shader: &'a ShaderBound<'a>) -> &'a ShaderBound<'a> {
        shader
            .attach_uniform("ndc_to_clip", &self.ndc_to_clip) // Send ndc to clip
            .attach_uniform("czf", &self.zoom_factor); // Send clip zoom factor

        shader
    }
}
