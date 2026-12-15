use crate::math::projection::Projection;

use al_core::VecData;
use al_core::{shader::ShaderBound, VertexArrayObject, WebGlContext};

use super::triangulation::DiscSampling;
pub use super::triangulation::Triangulation;

pub trait RayTracingProjection {
    fn get_raytracer_vertex_array_object(raytracer: &RayTracer) -> &VertexArrayObject;
}

fn create_vertices_array(proj: &ProjectionType) -> (Vec<f32>, Vec<u16>) {
    let Triangulation { vertices, idx } = match proj {
        ProjectionType::Ait(_) | ProjectionType::Mol(_) => Triangulation::disc(DiscSampling::Polar),
        ProjectionType::Sin(_) | ProjectionType::Zea(_) => Triangulation::disc(DiscSampling::Limb),
        _ => Triangulation::build(proj.get_area()),
    };

    let vertices = vertices
        .into_iter()
        .flat_map(|pos_clip_space| {
            // Cast all the double into float
            // simple precision because this buffer
            // is sent to the GPU
            let pos_world_space = proj
                .clip_to_world_space(&pos_clip_space)
                .or_else(|| {
                    // Mercator accepts [-π, π). The right edge is the same
                    // meridian as the left edge, at exactly the same latitude.
                    if matches!(proj, ProjectionType::Mer(_)) && pos_clip_space.x == 1.0 {
                        proj.clip_to_world_space(&cgmath::Vector2::new(-1.0, pos_clip_space.y))
                    } else {
                        proj.clip_to_world_space(&(pos_clip_space * 0.99))
                    }
                })
                .unwrap();
            [
                pos_clip_space.x as f32,
                pos_clip_space.y as f32,
                pos_world_space.x as f32,
                pos_world_space.y as f32,
                pos_world_space.z as f32,
            ]
        })
        .collect::<Vec<_>>();

    (vertices, idx)
}

use web_sys::WebGl2RenderingContext;

pub struct RayTracer {
    vao: VertexArrayObject,
}

/*const SIZE_POSITION_TEX: usize = 512;
fn generate_xyz_position(projection: &ProjectionType) -> Vec<f32> {
    let (w, h) = (SIZE_POSITION_TEX, SIZE_POSITION_TEX);
    let mut data = vec![0.0; SIZE_POSITION_TEX * SIZE_POSITION_TEX * 3];
    let mut set_pixel = |r: f32, g: f32, b: f32, x: usize, y: usize| {
        data[3 * (y * w + x)] = r;
        data[3 * (y * w + x) + 1] = g;
        data[3 * (y * w + x) + 2] = b;
    };

    let mut t1 = 1.0;
    let mut t2 = 0.0;
    let mut t3 = 0.0;
    for y in 0..h {
        for x in 0..w {
            let xy = Vector2::new(x, y);
            let clip_xy = Vector2::new(
                2.0 * ((xy.x as f64) / (w as f64)) - 1.0,
                2.0 * ((xy.y as f64) / (h as f64)) - 1.0,
            );
            if let Some(pos) = projection.clip_to_world_space(&clip_xy) {
                let pos = pos.normalize();
                /*let mut d: u32 = 0;
                d |= 3 << 30;
                d |= (((pos.z * 0.5 + 0.5) * (1024.0 as f64)) as u32) << 20;
                d |= (((pos.y * 0.5 + 0.5) * (1024.0 as f64)) as u32) << 10;
                d |= ((pos.x * 0.5 + 0.5) * (1024.0 as f64)) as u32;

                data.push(d);*/

                t1 = pos.x as f32;
                t2 = pos.y as f32;
                t3 = pos.z as f32;
                set_pixel(t1, t2, t3, x, y);
                if x > 0 {
                    set_pixel(t1, t2, t3, x - 1, y);
                }

                if y > 0 {
                    set_pixel(t1, t2, t3, x, y - 1);
                }

                if x < w - 1 {
                    set_pixel(t1, t2, t3, x + 1, y);
                }

                if y < h - 1 {
                    set_pixel(t1, t2, t3, x, y + 1);
                }
            } else {
                set_pixel(t1, t2, t3, x, y);
            }
        }
    }

    data
}*/

use crate::ProjectionType;
use wasm_bindgen::JsValue;
impl RayTracer {
    pub fn new(gl: &WebGlContext, proj: &ProjectionType) -> Result<RayTracer, JsValue> {
        let (vertices, idx) = create_vertices_array(proj);

        let mut vao = VertexArrayObject::new(gl);
        // layout (location = 0) in vec2 pos_clip_space;
        #[cfg(feature = "webgl2")]
        vao.bind_for_update()
            .add_array_buffer(
                "vertices",
                5 * std::mem::size_of::<f32>(),
                &[2, 3],
                &[0, 2 * std::mem::size_of::<f32>()],
                WebGl2RenderingContext::STATIC_DRAW,
                VecData::<f32>(&vertices),
            )
            /*.add_array_buffer(
                5 * std::mem::size_of::<f32>(),
                &[2, 3],
                &[0, 2 * std::mem::size_of::<f32>()],
                WebGl2RenderingContext::STATIC_DRAW,
                VecData::<f32>(&vertices),
            )*/
            // Set the element buffer
            .add_element_buffer(WebGl2RenderingContext::STATIC_DRAW, VecData::<u16>(&idx))
            // Unbind the buffer
            .unbind();

        // create position data
        /*let data = generate_xyz_position(proj);
        let position_tex = Texture2D::create_from_raw_pixels::<al_core::image::format::RGB32F>(
            gl,
            SIZE_POSITION_TEX as i32,
            SIZE_POSITION_TEX as i32,
            &[
                (
                    WebGl2RenderingContext::TEXTURE_MIN_FILTER,
                    WebGl2RenderingContext::NEAREST,
                ),
                (
                    WebGl2RenderingContext::TEXTURE_MAG_FILTER,
                    WebGl2RenderingContext::NEAREST,
                ),
                // Prevents s-coordinate wrapping (repeating)
                (
                    WebGl2RenderingContext::TEXTURE_WRAP_S,
                    WebGl2RenderingContext::CLAMP_TO_EDGE,
                ),
                // Prevents t-coordinate wrapping (repeating)
                (
                    WebGl2RenderingContext::TEXTURE_WRAP_T,
                    WebGl2RenderingContext::CLAMP_TO_EDGE,
                ),
            ],
            Some(&data),
        )?;*/

        Ok(RayTracer { vao })
    }

    pub fn get_vao(&self) -> &VertexArrayObject {
        &self.vao
    }

    pub fn draw(&self, shader: &ShaderBound<'_>) {
        #[cfg(feature = "webgl2")]
        shader
            .bind_vertex_array_object_ref(&self.vao)
            .draw_elements_with_i32(
                WebGl2RenderingContext::TRIANGLES,
                None,
                WebGl2RenderingContext::UNSIGNED_SHORT,
                0,
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cgmath::Vector2;

    #[test]
    fn ait_mesh_samples_the_direction_at_each_interior_vertex() {
        let projection = ProjectionType::Ait(mapproj::pseudocyl::ait::Ait::new());
        let (vertices, _) = create_vertices_array(&projection);
        let mut checked = 0;
        for vertex in vertices.as_chunks::<5>().0 {
            let clip = Vector2::new(f64::from(vertex[0]), f64::from(vertex[1]));
            // Avoid the boundary and the origin. Both can hide the uniform radial error.
            if clip.x.abs() < 0.125 || clip.x.abs() > 0.5 || clip.y.abs() > 0.5 {
                continue;
            }
            let expected = projection.clip_to_world_space(&clip).unwrap();
            for (actual, expected) in vertex[2..].iter().zip([expected.x, expected.y, expected.z]) {
                assert!(
                    (f64::from(*actual) - expected).abs() < 1e-6,
                    "clip {:?}",
                    clip
                );
            }
            checked += 1;
        }
        assert!(checked > 0);
    }

    #[test]
    fn disc_mesh_covers_the_rim_without_folding_or_losing_the_poles() {
        use cgmath::{InnerSpace, Vector3};
        use std::f64::consts::PI;

        // Test the uploaded f32 geometry, including the two polar fans. The
        // SIN and ZEA inverses have a square-root singularity at the limb.
        for (proj, max_degrees) in [
            (
                ProjectionType::Ait(mapproj::pseudocyl::ait::Ait::new()),
                0.15,
            ),
            (
                ProjectionType::Mol(mapproj::pseudocyl::mol::Mol::new()),
                0.15,
            ),
            (ProjectionType::Sin(mapproj::zenithal::sin::Sin), 1.25),
            (ProjectionType::Zea(mapproj::zenithal::zea::Zea), 2.5),
        ] {
            let (vertices, indices) = create_vertices_array(&proj);
            let vertex = |i: u16| {
                let v = &vertices[usize::from(i) * 5..];
                (
                    Vector2::new(f64::from(v[0]), f64::from(v[1])),
                    Vector3::new(f64::from(v[2]), f64::from(v[3]), f64::from(v[4])),
                )
            };
            let mut area = 0.0;
            for &[i, j, k] in indices.as_chunks::<3>().0 {
                let (a, u) = vertex(i);
                let (b, v) = vertex(j);
                let (c, w) = vertex(k);
                let cross = (b - a).perp_dot(c - a);
                assert!(cross > 0.0);
                area += cross * 0.5;
                // The sky ray has the opposite handedness to clip space.
                assert!(u.dot(v.cross(w)) < 0.0, "fold at {:?}", a);
                let center = (a + b + c) / 3.0;
                let expected = proj.clip_to_world_space(&center).unwrap();
                let error = expected.angle(u + v + w).0.to_degrees();
                assert!(error < max_degrees, "{} degrees at {:?}", error, center);
            }
            assert!((area - PI).abs() < PI * 0.0002);

            // Probe both tips between the pole and the first complete strip.
            if matches!(proj, ProjectionType::Ait(_) | ProjectionType::Mol(_)) {
                for y in [-0.9999, 0.9999] {
                    let p = Vector2::new(0.01, y);
                    assert!(
                        indices.as_chunks::<3>().0.iter().any(|&[i, j, k]| {
                            let [a, b, c] = [i, j, k].map(|n| vertex(n).0 - p);
                            a.perp_dot(b) >= 0.0 && b.perp_dot(c) >= 0.0 && c.perp_dot(a) >= 0.0
                        }),
                        "missing {:?}",
                        p
                    );
                }
            }
        }
    }

    #[test]
    fn mercator_mesh_joins_at_the_seam() {
        use cgmath::InnerSpace;
        let proj = ProjectionType::Mer(mapproj::cylindrical::mer::Mer);
        let (vertices, _) = create_vertices_array(&proj);
        let mut checked = 0;
        for &[x, y, a, b, c] in vertices.as_chunks::<5>().0 {
            if x == 1.0 {
                let left = proj
                    .clip_to_world_space(&Vector2::new(-1.0, f64::from(y)))
                    .unwrap();
                let right = cgmath::Vector3::new(f64::from(a), f64::from(b), f64::from(c));
                assert!((left - right).magnitude() < 1e-6);
                checked += 1;
            }
        }
        assert!(checked > 0);
    }
}
