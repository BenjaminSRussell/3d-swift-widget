//! View/projection maths and grid-mesh generation (ports of
//! `ViewProjectionUnprojection.swift` and `GridMeshGenerator.swift`).
//! Matrices are 16 floats, column-major (the layout of `simd_float4x4`).

use glam::{Mat4, Vec2, Vec3, Vec4};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Ray {
    pub origin: Vec<f32>,
    pub direction: Vec<f32>,
}

fn mat(m: &[f32]) -> Option<Mat4> {
    <[f32; 16]>::try_from(m)
        .ok()
        .map(|a| Mat4::from_cols_array(&a))
}

/// World → screen (origin top-left). `None` when `w == 0`, the point is outside the
/// `0...1` NDC depth range, or a matrix is malformed.
#[uniffi::export]
pub fn project_point(
    position: Vec<f32>,
    view: Vec<f32>,
    projection: Vec<f32>,
    viewport: Vec<f32>,
) -> Option<Vec<f32>> {
    let (v, p) = (mat(&view)?, mat(&projection)?);
    let pos = Vec3::from_slice(position.get(..3)?);
    let vp = Vec2::from_slice(viewport.get(..2)?);
    let clip = p * v * pos.extend(1.0);
    if clip.w == 0.0 {
        return None;
    }
    let ndc = Vec3::new(clip.x / clip.w, clip.y / clip.w, clip.z / clip.w);
    if ndc.z < 0.0 || ndc.z > 1.0 {
        return None;
    }
    Some(vec![(ndc.x + 1.0) * 0.5 * vp.x, (1.0 - ndc.y) * 0.5 * vp.y])
}

/// Screen → world ray (origin on the near plane, normalised direction).
#[uniffi::export]
pub fn unproject_point(
    screen: Vec<f32>,
    view: Vec<f32>,
    projection: Vec<f32>,
    viewport: Vec<f32>,
) -> Option<Ray> {
    let (v, p) = (mat(&view)?, mat(&projection)?);
    let s = Vec2::from_slice(screen.get(..2)?);
    let vp = Vec2::from_slice(viewport.get(..2)?);
    let x = (s.x / vp.x) * 2.0 - 1.0;
    let y = -((s.y / vp.y) * 2.0 - 1.0);
    let inv = (p * v).inverse();
    let near = inv * Vec4::new(x, y, 0.0, 1.0);
    let far = inv * Vec4::new(x, y, 1.0, 1.0);
    let o = near.truncate() / near.w;
    let e = far.truncate() / far.w;
    let d = (e - o).normalize();
    Some(Ray {
        origin: o.to_array().to_vec(),
        direction: d.to_array().to_vec(),
    })
}

/// Line-grid mesh. `vertices` is interleaved `[px, py, pz, r, g, b, a]` (7 floats per
/// vertex, matching `Vertex` = SIMD3 position + SIMD4 colour once padded on the Swift side).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct GridMesh {
    pub positions: Vec<f32>,
    pub colors: Vec<f32>,
    pub indices: Vec<u16>,
}

/// `None` when `segments` is zero or the vertex count would overflow `u16` indices.
#[uniffi::export]
pub fn generate_grid(size: f32, segments: u32) -> Option<GridMesh> {
    let n = segments as usize;
    if n == 0 || (n + 1) * (n + 1) > u16::MAX as usize + 1 {
        return None;
    }
    let half = size / 2.0;
    let step = size / segments as f32;
    let mut positions = Vec::with_capacity((n + 1) * (n + 1) * 3);
    let mut colors = Vec::with_capacity((n + 1) * (n + 1) * 4);
    for z in 0..=n {
        for x in 0..=n {
            positions.extend([-half + x as f32 * step, 0.0, -half + z as f32 * step]);
            colors.extend([0.0, 1.0, 1.0, 1.0]);
        }
    }
    let mut indices = Vec::with_capacity(4 * n * (n + 1));
    for z in 0..=n {
        for x in 0..n {
            let cur = (z * (n + 1) + x) as u16;
            indices.extend([cur, cur + 1]);
        }
    }
    for x in 0..=n {
        for z in 0..n {
            let cur = (z * (n + 1) + x) as u16;
            indices.extend([cur, cur + (n as u16 + 1)]);
        }
    }
    Some(GridMesh {
        positions,
        colors,
        indices,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn persp() -> Vec<f32> {
        // Metal-style 0..1 depth right-handed perspective.
        Mat4::perspective_rh(1.0, 1.5, 0.1, 100.0)
            .to_cols_array()
            .to_vec()
    }
    fn view() -> Vec<f32> {
        Mat4::look_at_rh(Vec3::new(0.0, 0.0, 5.0), Vec3::ZERO, Vec3::Y)
            .to_cols_array()
            .to_vec()
    }

    #[test]
    fn origin_projects_to_centre_and_round_trips() {
        let vp = vec![800.0, 600.0];
        let s = project_point(vec![0.0, 0.0, 0.0], view(), persp(), vp.clone()).unwrap();
        assert!((s[0] - 400.0).abs() < 1e-3 && (s[1] - 300.0).abs() < 1e-3);
        let ray = unproject_point(s, view(), persp(), vp).unwrap();
        // Ray from the camera towards -Z through the origin.
        assert!(ray.direction[2] < -0.99 && ray.direction[0].abs() < 1e-4);
    }

    #[test]
    fn behind_camera_is_none_and_bad_matrix_is_none() {
        assert!(project_point(vec![0.0, 0.0, 10.0], view(), persp(), vec![800.0, 600.0]).is_none());
        assert!(project_point(vec![0.0; 3], vec![0.0; 3], persp(), vec![1.0, 1.0]).is_none());
    }

    #[test]
    fn grid_counts() {
        let g = generate_grid(20.0, 40).unwrap();
        assert_eq!(g.positions.len(), 41 * 41 * 3);
        assert_eq!(g.indices.len(), 2 * 2 * 40 * 41);
        assert_eq!(&g.positions[..3], &[-10.0, 0.0, -10.0]);
        assert!(generate_grid(1.0, 300).is_none());
    }
}
