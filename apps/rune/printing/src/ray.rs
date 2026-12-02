use crate::math::{centroid, cross, dot, sub};
use crate::{Bounds, Point, Triangle};

const LEAF_SIZE: usize = 8;
const MAX_RAY_TESTS: usize = 4096;
const BARYCENTRIC_EPSILON: f64 = 1e-12;

struct Primitive {
    index: usize,
    bounds: Bounds,
    center: Point,
}

enum NodeKind {
    Leaf { first: usize, count: usize },
    Branch([usize; 2]),
}

struct Node {
    bounds: Bounds,
    kind: NodeKind,
}

/// A median-split AABB tree with near-first traversal for finite f64 triangle meshes.
pub(crate) struct RayTree {
    nodes: Vec<Node>,
    indices: Vec<usize>,
    root: usize,
}

impl RayTree {
    pub(crate) fn new(triangles: &[Triangle]) -> Self {
        let mut primitives: Vec<_> = triangles
            .iter()
            .enumerate()
            .map(|(index, triangle)| {
                let mut bounds = Bounds::at(triangle[0]);
                bounds.include(triangle[1]);
                bounds.include(triangle[2]);
                Primitive {
                    index,
                    bounds,
                    center: centroid(*triangle),
                }
            })
            .collect();
        let mut nodes = Vec::new();
        let root = build(&mut nodes, &mut primitives, 0);
        let indices = primitives
            .into_iter()
            .map(|primitive| primitive.index)
            .collect();
        Self {
            nodes,
            indices,
            root,
        }
    }

    pub(crate) fn nearest(
        &self,
        triangles: &[Triangle],
        origin: Point,
        direction: Point,
        near: f64,
        source: usize,
    ) -> Option<f64> {
        let mut ray = Ray {
            origin,
            direction,
            near,
            closest: f64::INFINITY,
            budget: MAX_RAY_TESTS,
        };
        let root_entry = ray.entry(self.nodes[self.root].bounds)?;
        self.traverse(self.root, root_entry, triangles, source, &mut ray)?;
        ray.closest.is_finite().then_some(ray.closest)
    }

    fn traverse(
        &self,
        index: usize,
        entry: f64,
        triangles: &[Triangle],
        source: usize,
        ray: &mut Ray,
    ) -> Option<()> {
        if entry > ray.closest {
            return Some(());
        }
        ray.spend_test()?;
        match self.nodes[index].kind {
            NodeKind::Leaf { first, count } => {
                for &index in &self.indices[first..first + count] {
                    if index != source {
                        ray.spend_test()?;
                        ray.intersect(triangles[index]);
                    }
                }
            }
            NodeKind::Branch([left, right]) => {
                match (
                    ray.entry(self.nodes[left].bounds),
                    ray.entry(self.nodes[right].bounds),
                ) {
                    (Some(a), Some(b)) if b < a => {
                        self.traverse(right, b, triangles, source, ray)?;
                        self.traverse(left, a, triangles, source, ray)?;
                    }
                    (Some(a), Some(b)) => {
                        self.traverse(left, a, triangles, source, ray)?;
                        self.traverse(right, b, triangles, source, ray)?;
                    }
                    (Some(a), None) => self.traverse(left, a, triangles, source, ray)?,
                    (None, Some(b)) => self.traverse(right, b, triangles, source, ray)?,
                    (None, None) => {}
                }
            }
        }
        Some(())
    }
}

fn build(nodes: &mut Vec<Node>, primitives: &mut [Primitive], first: usize) -> usize {
    let mut bounds = primitives[0].bounds;
    let mut centers = Bounds::at(primitives[0].center);
    for primitive in &primitives[1..] {
        bounds.merge(primitive.bounds);
        centers.include(primitive.center);
    }
    let kind = if primitives.len() <= LEAF_SIZE {
        NodeKind::Leaf {
            first,
            count: primitives.len(),
        }
    } else {
        let spread = centers.dimensions();
        let axis = (0..3)
            .max_by(|&a, &b| spread[a].total_cmp(&spread[b]))
            .unwrap();
        let median = primitives.len() / 2;
        primitives.select_nth_unstable_by(median, |a, b| {
            a.center[axis]
                .total_cmp(&b.center[axis])
                .then(a.index.cmp(&b.index))
        });
        let (left, right) = primitives.split_at_mut(median);
        NodeKind::Branch([
            build(nodes, left, first),
            build(nodes, right, first + median),
        ])
    };
    let index = nodes.len();
    nodes.push(Node { bounds, kind });
    index
}

struct Ray {
    origin: Point,
    direction: Point,
    near: f64,
    closest: f64,
    budget: usize,
}

impl Ray {
    fn spend_test(&mut self) -> Option<()> {
        self.budget = self.budget.checked_sub(1)?;
        Some(())
    }

    fn entry(&self, bounds: Bounds) -> Option<f64> {
        let mut entry = self.near;
        let mut exit = self.closest;
        for axis in 0..3 {
            let origin = self.origin[axis];
            let direction = self.direction[axis];
            if direction == 0.0 {
                if origin < bounds.min[axis] || origin > bounds.max[axis] {
                    return None;
                }
            } else {
                let a = (bounds.min[axis] - origin) / direction;
                let b = (bounds.max[axis] - origin) / direction;
                entry = entry.max(a.min(b));
                exit = exit.min(a.max(b));
                if entry > exit {
                    return None;
                }
            }
        }
        Some(entry)
    }

    // Double-sided Möller-Trumbore. Keep shared triangle edges inclusive.
    fn intersect(&mut self, [a, b, c]: Triangle) {
        let ab = sub(b, a);
        let ac = sub(c, a);
        let p = cross(self.direction, ac);
        let determinant = dot(ab, p);
        if determinant == 0.0 {
            return;
        }
        let offset = sub(self.origin, a);
        let u = dot(offset, p) / determinant;
        if !(-BARYCENTRIC_EPSILON..=1.0 + BARYCENTRIC_EPSILON).contains(&u) {
            return;
        }
        let q = cross(offset, ab);
        let v = dot(self.direction, q) / determinant;
        if v < -BARYCENTRIC_EPSILON || u + v > 1.0 + BARYCENTRIC_EPSILON {
            return;
        }
        let distance = dot(ac, q) / determinant;
        if distance >= self.near && distance < self.closest {
            self.closest = distance;
        }
    }
}
