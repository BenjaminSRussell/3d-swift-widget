//! Ports of the remaining CPU-side numerics: octree/frustum culling, input-entropy
//! tracking, transfer-function gradients, 0-D persistent homology and the Mapper graph.
//! Matrices are 16 floats, column-major (`m[c * 4 + r]` == Swift `m[c][r]`).

use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;

// ---------------------------------------------------------------- octree / frustum

/// Six frustum planes (left, right, bottom, top, near, far) as `[nx, ny, nz, d]` each.
#[uniffi::export]
pub fn frustum_planes(view_projection: Vec<f32>) -> Option<Vec<f32>> {
    if view_projection.len() != 16 {
        return None;
    }
    let m = |c: usize, r: usize| view_projection[c * 4 + r];
    let norm = |x: f32, y: f32, z: f32| {
        let l = (x * x + y * y + z * z).sqrt();
        [x / l, y / l, z / l]
    };
    let mut out = Vec::with_capacity(24);
    let mut push = |n: [f32; 3], d: f32| out.extend([n[0], n[1], n[2], d]);
    push(
        norm(m(0, 3) + m(0, 0), m(1, 3) + m(1, 0), m(2, 3) + m(2, 0)),
        m(3, 3) + m(3, 0),
    );
    push(
        norm(m(0, 3) - m(0, 0), m(1, 3) - m(1, 0), m(2, 3) - m(2, 0)),
        m(3, 3) - m(3, 0),
    );
    push(
        norm(m(0, 3) + m(0, 1), m(1, 3) + m(1, 1), m(2, 3) + m(2, 1)),
        m(3, 3) + m(3, 1),
    );
    push(
        norm(m(0, 3) - m(0, 1), m(1, 3) - m(1, 1), m(2, 3) - m(2, 1)),
        m(3, 3) - m(3, 1),
    );
    push(norm(m(0, 2), m(1, 2), m(2, 2)), m(3, 2));
    push(
        norm(m(0, 3) - m(0, 2), m(1, 3) - m(1, 2), m(2, 3) - m(2, 2)),
        m(3, 3) - m(3, 2),
    );
    Some(out)
}

/// AABB (centre `bounds`, edge length `size`) vs planes (`[nx, ny, nz, d]` each).
#[uniffi::export]
pub fn aabb_intersects_frustum(bounds: Vec<f32>, size: f32, planes: Vec<f32>) -> bool {
    if bounds.len() < 3 {
        return false;
    }
    let h = size / 2.0;
    let (min, max) = (
        [bounds[0] - h, bounds[1] - h, bounds[2] - h],
        [bounds[0] + h, bounds[1] + h, bounds[2] + h],
    );
    for p in planes.chunks(4).filter(|p| p.len() == 4) {
        let pv = [
            if p[0] > 0.0 { max[0] } else { min[0] },
            if p[1] > 0.0 { max[1] } else { min[1] },
            if p[2] > 0.0 { max[2] } else { min[2] },
        ];
        if p[0] * pv[0] + p[1] * pv[1] + p[2] * pv[2] + p[3] < 0.0 {
            return false;
        }
    }
    true
}

/// Eight child cells as `[cx, cy, cz, size]` each, in x-major / y / z order.
#[uniffi::export]
pub fn octree_subdivide(bounds: Vec<f32>, size: f32) -> Vec<f32> {
    let half = size / 2.0;
    let quarter = size / 4.0;
    let mut out = Vec::with_capacity(32);
    for x in 0..2 {
        for y in 0..2 {
            for z in 0..2 {
                out.extend([
                    bounds[0] + (x as f32 * half - quarter),
                    bounds[1] + (y as f32 * half - quarter),
                    bounds[2] + (z as f32 * half - quarter),
                    half,
                ]);
            }
        }
    }
    out
}

// ---------------------------------------------------------------- entropy monitor

struct EntropyState {
    last: VecDeque<[f32; 2]>,
    entropy: f32,
}

/// Cursor/touch jitter tracker (port of `EntropyMonitor`).
#[derive(uniffi::Object)]
pub struct CoreEntropyMonitor {
    state: Mutex<EntropyState>,
}

const WINDOW: usize = 30;

/// Overflow-safe length (scale by the largest component), matching simd's `length`
/// so axis-aligned vectors normalise to exactly 1.
fn length2(v: [f32; 2]) -> f32 {
    let m = v[0].abs().max(v[1].abs());
    if m == 0.0 {
        return 0.0;
    }
    let (a, b) = (v[0] / m, v[1] / m);
    m * (a * a + b * b).sqrt()
}

#[uniffi::export]
impl CoreEntropyMonitor {
    #[uniffi::constructor]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(EntropyState {
                last: VecDeque::new(),
                entropy: 0.0,
            }),
        }
    }

    pub fn update(&self, x: f32, y: f32) {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        s.last.push_back([x, y]);
        if s.last.len() > WINDOW {
            s.last.pop_front();
        }
        if s.last.len() < 2 {
            return;
        }
        let mut jitter = 0.0f32;
        for i in 1..s.last.len() {
            let v1 = [
                s.last[i][0] - s.last[i - 1][0],
                s.last[i][1] - s.last[i - 1][1],
            ];
            let d = length2(v1);
            if d > 0.001 && i > 1 {
                let v0 = [
                    s.last[i - 1][0] - s.last[i - 2][0],
                    s.last[i - 1][1] - s.last[i - 2][1],
                ];
                let l0 = length2(v0);
                let dot = (v1[0] / d) * (v0[0] / l0) + (v1[1] / d) * (v0[1] / l0);
                // Swift: max(-1, min(1, dot)); NaN (zero-length v0) resolves to 1.
                let lo = if dot < 1.0 { dot } else { 1.0 };
                let clamped = if lo >= -1.0 { lo } else { -1.0 };
                jitter += clamped.acos() * d;
            }
        }
        s.entropy = (jitter / 5.0).min(1.0);
    }

    pub fn normalized_entropy(&self) -> f32 {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).entropy
    }
}

impl Default for CoreEntropyMonitor {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------- transfer function

#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ControlPoint {
    pub t: f32,
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

fn sample_gradient(t: f32, p: &[ControlPoint]) -> [f32; 4] {
    let c = |q: &ControlPoint| [q.r, q.g, q.b, q.a];
    if t <= p[0].t {
        return c(&p[0]);
    }
    if t >= p[p.len() - 1].t {
        return c(&p[p.len() - 1]);
    }
    for w in p.windows(2) {
        if t >= w[0].t && t <= w[1].t {
            let lt = (t - w[0].t) / (w[1].t - w[0].t);
            let (a, b) = (c(&w[0]), c(&w[1]));
            return [0, 1, 2, 3].map(|i| a[i] * (1.0 - lt) + b[i] * lt);
        }
    }
    [0.0, 0.0, 0.0, 1.0]
}

/// RGBA8 gradient (`width * 4` bytes); `None` for no control points.
#[uniffi::export]
pub fn gradient_pixels(mut points: Vec<ControlPoint>, width: u32) -> Option<Vec<u8>> {
    if points.is_empty() {
        return None;
    }
    points.sort_by(|a, b| a.t.partial_cmp(&b.t).unwrap_or(std::cmp::Ordering::Equal));
    let w = width as usize;
    let mut out = Vec::with_capacity(w * 4);
    for i in 0..w {
        let t = i as f32 / (w as f32 - 1.0);
        let col = sample_gradient(t, &points);
        out.extend(col.map(|v| (v * 255.0).clamp(0.0, 255.0) as u8));
    }
    Some(out)
}

// ---------------------------------------------------------------- 0-D persistence

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Persistence0D {
    /// `[birth, death, birth, death, ...]`
    pub pairs: Vec<f32>,
    pub component_map: Vec<u64>,
}

fn find(parent: &mut [usize], mut i: usize) -> usize {
    let mut root = i;
    while parent[root] != root {
        root = parent[root];
    }
    while parent[i] != root {
        let next = parent[i];
        parent[i] = root;
        i = next;
    }
    root
}

/// `edges` is `[u, v, u, v, ...]`; `weights` is the `n x n` distance matrix (indexed `v * n + u`).
/// `None` when an index is out of range.
#[uniffi::export]
pub fn persistence_0d(
    edges: Vec<i32>,
    weights: Vec<f32>,
    point_count: u64,
) -> Option<Persistence0D> {
    let n = point_count as usize;
    if weights.len() < n * n {
        return None;
    }
    let mut list: Vec<(usize, usize, f32)> = Vec::with_capacity(edges.len() / 2);
    for e in edges.chunks(2).filter(|e| e.len() == 2) {
        let (u, v) = (usize::try_from(e[0]).ok()?, usize::try_from(e[1]).ok()?);
        if u >= n || v >= n {
            return None;
        }
        list.push((u, v, weights[v * n + u]));
    }
    list.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));
    let mut parent: Vec<usize> = (0..n).collect();
    let mut pairs = Vec::new();
    for (u, v, w) in list {
        let (ru, rv) = (find(&mut parent, u), find(&mut parent, v));
        if ru != rv {
            pairs.extend([0.0, w]);
            parent[ru] = rv;
        }
    }
    let map: Vec<u64> = (0..n).map(|i| find(&mut parent, i) as u64).collect();
    let roots: HashSet<u64> = map.iter().copied().collect();
    for _ in 0..roots.len() {
        pairs.extend([0.0, f32::INFINITY]);
    }
    Some(Persistence0D {
        pairs,
        component_map: map,
    })
}

// ---------------------------------------------------------------- mapper

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CoreMapperNode {
    pub id: u64,
    pub members: Vec<u64>,
    pub avg_value: f32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CoreMapperEdge {
    pub source_id: u64,
    pub target_id: u64,
    pub weight: f32,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct CoreMapperGraph {
    pub nodes: Vec<CoreMapperNode>,
    pub edges: Vec<CoreMapperEdge>,
}

/// Clustering strategy supplied by the caller (stays in Swift: it may call into Metal).
#[uniffi::export(with_foreign)]
pub trait Clusterer: Send + Sync {
    fn cluster(&self, indices: Vec<u64>) -> Vec<Vec<u64>>;
}

#[uniffi::export]
pub fn mapper_graph(
    point_count: u64,
    lens_values: Vec<f32>,
    intervals: u32,
    overlap: f32,
    clusterer: std::sync::Arc<dyn Clusterer>,
) -> CoreMapperGraph {
    let (mut min_v, mut max_v) = (f32::INFINITY, f32::NEG_INFINITY);
    for &v in &lens_values {
        min_v = min_v.min(v);
        max_v = max_v.max(v);
    }
    let range = max_v - min_v;
    let step = range / intervals as f32;
    let mut nodes: Vec<CoreMapperNode> = Vec::new();
    for i in 0..intervals {
        let center = min_v + step * (i as f32 + 0.5);
        let half = (step * (1.0 + overlap)) / 2.0;
        let (low, high) = (center - half, center + half);
        let idx: Vec<u64> = (0..point_count as usize)
            .filter(|&k| lens_values[k] >= low && lens_values[k] <= high)
            .map(|k| k as u64)
            .collect();
        if idx.is_empty() {
            continue;
        }
        for cluster in clusterer.cluster(idx) {
            nodes.push(CoreMapperNode {
                id: nodes.len() as u64,
                members: cluster,
                avg_value: center,
            });
        }
    }
    let mut edges = Vec::new();
    let sets: Vec<HashSet<u64>> = nodes
        .iter()
        .map(|n| n.members.iter().copied().collect())
        .collect();
    for i in 0..nodes.len() {
        for j in (i + 1)..nodes.len() {
            let common = nodes[j]
                .members
                .iter()
                .filter(|m| sets[i].contains(m))
                .count();
            if common > 0 {
                edges.push(CoreMapperEdge {
                    source_id: nodes[i].id,
                    target_id: nodes[j].id,
                    weight: common as f32,
                });
            }
        }
    }
    CoreMapperGraph { nodes, edges }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subdivide_and_frustum() {
        let c = octree_subdivide(vec![0.0; 3], 8.0);
        assert_eq!(&c[..4], &[-2.0, -2.0, -2.0, 4.0]);
        assert_eq!(&c[28..], &[2.0, 2.0, 2.0, 4.0]);
        let id = [
            1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.,
        ]
        .to_vec();
        let p = frustum_planes(id).unwrap();
        assert_eq!(p.len(), 24);
        assert!(aabb_intersects_frustum(vec![0.0; 3], 1.0, p.clone()));
        assert!(!aabb_intersects_frustum(vec![10.0, 0.0, 0.0], 1.0, p));
    }

    #[test]
    fn entropy_straight_line_is_zero() {
        let m = CoreEntropyMonitor::new();
        for i in 0..10 {
            m.update(i as f32, 0.0);
        }
        assert!(m.normalized_entropy().abs() < 1e-3);
    }

    #[test]
    fn gradient_and_persistence() {
        let px = gradient_pixels(
            vec![
                ControlPoint {
                    t: 1.0,
                    r: 1.0,
                    g: 1.0,
                    b: 1.0,
                    a: 1.0,
                },
                ControlPoint {
                    t: 0.0,
                    r: 0.0,
                    g: 0.0,
                    b: 0.0,
                    a: 1.0,
                },
            ],
            3,
        )
        .unwrap();
        assert_eq!(px, [0, 0, 0, 255, 127, 127, 127, 255, 255, 255, 255, 255]);
        // 3 points; edges 0-1 (w1), 1-2 (w2), 0-2 (w3): MST uses first two, one component remains.
        let mut w = vec![0.0; 9];
        w[3] = 1.0;
        w[7] = 2.0;
        w[6] = 3.0;
        let r = persistence_0d(vec![0, 1, 1, 2, 0, 2], w, 3).unwrap();
        assert_eq!(r.pairs, [0.0, 1.0, 0.0, 2.0, 0.0, f32::INFINITY]);
        assert_eq!(r.component_map.iter().collect::<HashSet<_>>().len(), 1);
    }
}
