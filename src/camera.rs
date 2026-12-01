use std::f64::consts::{FRAC_PI_4, TAU};

use crate::file::Map;

#[derive(Clone, Copy)]
struct Rotation {
    sin: [f64; 3],
    cos: [f64; 3],
}

impl Rotation {
    fn new(angles: [f64; 3]) -> Self {
        Self {
            sin: angles.map(f64::sin),
            cos: angles.map(f64::cos),
        }
    }

    fn apply(self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let a = self.cos[2] * x - self.sin[2] * y;
        let b = self.sin[2] * x + self.cos[2] * y;
        let c = self.cos[0] * b - self.sin[0] * z;
        let d = self.sin[0] * b + self.cos[0] * z;
        [
            self.cos[1] * a + self.sin[1] * d,
            c,
            -self.sin[1] * a + self.cos[1] * d,
        ]
    }
}

pub struct Camera {
    angles: [f64; 3],
    pan: [f64; 2],
    zoom: f64,
    height_scale: f64,
    fit_scale: f64,
    view_center: [f64; 2],
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            angles: [2.0_f64.sqrt().atan(), 0.0, FRAC_PI_4],
            pan: [0.0; 2],
            zoom: 1.0,
            height_scale: 1.0,
            fit_scale: 1.0,
            view_center: [0.0; 2],
        }
    }
}

impl Camera {
    pub fn reset(&mut self, map: &Map, size: (usize, usize)) {
        *self = Self::default();
        self.fit(map, size);
    }

    pub fn preset(&mut self, top: bool, map: &Map, size: (usize, usize)) {
        self.angles = if top {
            [0.0; 3]
        } else {
            Self::default().angles
        };
        self.fit(map, size);
    }

    pub fn rotate(&mut self, delta: [f64; 3]) {
        for (angle, change) in self.angles.iter_mut().zip(delta) {
            *angle = (*angle + change).rem_euclid(TAU);
        }
    }

    pub fn pan_by(&mut self, dx: f64, dy: f64) {
        self.pan[0] = (self.pan[0] + dx).clamp(-1.0e7, 1.0e7);
        self.pan[1] = (self.pan[1] + dy).clamp(-1.0e7, 1.0e7);
    }

    pub fn zoom_by(&mut self, logarithmic_delta: f64) {
        self.zoom = (self.zoom * logarithmic_delta.clamp(-20.0, 20.0).exp()).clamp(0.01, 1000.0);
    }

    pub fn adjust_height(&mut self, delta: f64) {
        self.height_scale = (self.height_scale + delta).clamp(0.0, 100.0);
    }

    pub fn fit(&mut self, map: &Map, size: (usize, usize)) {
        let rotation = Rotation::new(self.angles);
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for index in 0..map.vertices.len() {
            let point = rotation.apply(model_point(map, index, self.height_scale));
            for axis in 0..2 {
                min[axis] = min[axis].min(point[axis]);
                max[axis] = max[axis].max(point[axis]);
            }
        }
        self.fit_scale = ((size.0.saturating_sub(1) as f64 * 0.85) / (max[0] - min[0]).max(1.0))
            .min((size.1.saturating_sub(1) as f64 * 0.85) / (max[1] - min[1]).max(1.0));
        self.view_center = [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0];
        self.pan = [0.0; 2];
        self.zoom = 1.0;
    }

    pub fn projector<'a>(&self, map: &'a Map, size: (usize, usize)) -> Projector<'a> {
        let scale = self.fit_scale * self.zoom;
        Projector {
            map,
            rotation: Rotation::new(self.angles),
            height_scale: self.height_scale,
            scale,
            origin: [
                size.0.saturating_sub(1) as f64 / 2.0 + self.pan[0] - self.view_center[0] * scale,
                size.1.saturating_sub(1) as f64 / 2.0 + self.pan[1] - self.view_center[1] * scale,
            ],
        }
    }
}

fn model_point(map: &Map, index: usize, height_scale: f64) -> [f64; 3] {
    [
        (index % map.width) as f64 - (map.width - 1) as f64 / 2.0,
        (index / map.width) as f64 - (map.height - 1) as f64 / 2.0,
        (f64::from(map.vertices[index].height)
            - (f64::from(map.min_height) + f64::from(map.max_height)) / 2.0)
            * height_scale,
    ]
}

pub struct Projector<'a> {
    map: &'a Map,
    rotation: Rotation,
    height_scale: f64,
    scale: f64,
    origin: [f64; 2],
}

impl Projector<'_> {
    pub fn project(&self, index: usize) -> [f64; 2] {
        let point = self
            .rotation
            .apply(model_point(self.map, index, self.height_scale));
        [
            point[0] * self.scale + self.origin[0],
            point[1] * self.scale + self.origin[1],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::FRAC_PI_2;

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-8, "{a} != {b}");
    }

    #[test]
    fn rotates_all_three_axes_around_the_origin() {
        for (angles, input, expected) in [
            ([FRAC_PI_2, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.0, FRAC_PI_2, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            ([0.0, 0.0, FRAC_PI_2], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
        ] {
            for (actual, expected) in Rotation::new(angles).apply(input).into_iter().zip(expected) {
                near(actual, expected);
            }
            assert_eq!(Rotation::new(angles).apply([0.0; 3]), [0.0; 3]);
        }
    }

    #[test]
    fn fits_regular_and_degenerate_maps() {
        for contents in ["0", "0 0 0", "0\n0\n0", "-2147483648 2147483647\n0 -1"] {
            let map = Map::parse(contents).unwrap();
            for size in [(800, 600), (1, 1), (200, 900)] {
                let mut camera = Camera::default();
                camera.fit(&map, size);
                for index in 0..map.vertices.len() {
                    let [x, y] = camera.projector(&map, size).project(index);
                    assert!(x.is_finite() && y.is_finite());
                    assert!(x >= -0.5 && x <= size.0 as f64 - 0.5, "x={x}");
                    assert!(y >= -0.5 && y <= size.1 as f64 - 0.5, "y={y}");
                }
            }
        }
    }

    #[test]
    fn centered_vertex_is_a_fixed_rotation_pivot() {
        let map = Map::parse("0 0 0\n0 0 0\n0 0 0").unwrap();
        let mut camera = Camera::default();
        camera.fit(&map, (801, 601));
        camera.rotate([0.3, 0.7, -0.8]);
        let point = camera.projector(&map, (801, 601)).project(4);
        near(point[0], 400.0);
        near(point[1], 300.0);
        camera.pan_by(20.0, -10.0);
        assert_eq!(
            camera.projector(&map, (801, 601)).project(4),
            [420.0, 290.0]
        );
    }

    #[test]
    fn repeated_controls_remain_finite_and_reset_recovers() {
        let map = Map::parse("-2147483648 2147483647").unwrap();
        let mut camera = Camera::default();
        camera.fit(&map, (800, 600));
        for delta in [20.0, -20.0] {
            for _ in 0..1000 {
                camera.zoom_by(delta);
                camera.adjust_height(delta);
                camera.rotate([0.1, -0.1, 0.2]);
                camera.pan_by(delta * 1.0e6, delta * 1.0e6);
            }
            assert!((0.01..=1000.0).contains(&camera.zoom));
            assert!((0.0..=100.0).contains(&camera.height_scale));
            assert!(camera
                .projector(&map, (800, 600))
                .project(0)
                .into_iter()
                .all(f64::is_finite));
        }
        camera.reset(&map, (800, 600));
        assert_eq!(camera.pan, [0.0; 2]);
        near(camera.zoom, 1.0);
        near(camera.height_scale, 1.0);
        camera.preset(true, &map, (800, 600));
        let a = camera.projector(&map, (800, 600)).project(0);
        let b = camera.projector(&map, (800, 600)).project(1);
        near(a[1], b[1]);
        assert!(a[0] < b[0]);
    }
}
