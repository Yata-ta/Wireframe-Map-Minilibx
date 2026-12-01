use crate::{camera::Camera, file::Map};

pub const BACKGROUND: u32 = 0x101820;

#[derive(Clone, Copy)]
struct ScreenVertex {
    position: [f64; 2],
    color: u32,
}

pub struct Renderer {
    pub buffer: Vec<u32>,
    width: usize,
    height: usize,
    projected: Vec<ScreenVertex>,
}

impl Renderer {
    pub fn new(width: usize, height: usize) -> Result<Self, String> {
        let mut renderer = Self {
            buffer: Vec::new(),
            width: 0,
            height: 0,
            projected: Vec::new(),
        };
        renderer.resize(width, height)?;
        Ok(renderer)
    }

    pub fn size(&self) -> (usize, usize) {
        (self.width, self.height)
    }

    pub fn resize(&mut self, width: usize, height: usize) -> Result<(), String> {
        if width > i32::MAX as usize || height > i32::MAX as usize {
            return Err("window dimensions exceed the rasterizer's range".to_string());
        }
        let length = width
            .checked_mul(height)
            .ok_or("framebuffer size overflow")?;
        self.buffer
            .try_reserve(length.saturating_sub(self.buffer.len()))
            .map_err(|error| format!("cannot allocate framebuffer: {error}"))?;
        self.buffer.resize(length, BACKGROUND);
        self.width = width;
        self.height = height;
        Ok(())
    }

    pub fn render(&mut self, map: Option<&Map>, camera: &Camera) {
        self.buffer.fill(BACKGROUND);
        self.projected.clear();
        if self.width == 0 || self.height == 0 {
            return;
        }
        let Some(map) = map else {
            return;
        };
        let projector = camera.projector(map, self.size());
        self.projected
            .extend(map.vertices.iter().enumerate().map(|(index, vertex)| {
                let range = f64::from(map.max_height) - f64::from(map.min_height);
                let fraction = if range == 0.0 {
                    0.5
                } else {
                    (f64::from(vertex.height) - f64::from(map.min_height)) / range
                };
                ScreenVertex {
                    position: projector.project(index),
                    color: vertex
                        .color
                        .unwrap_or_else(|| interpolate_color(0x35a7ff, 0xffc857, fraction)),
                }
            }));

        if self.projected.len() == 1 {
            self.line(self.projected[0], self.projected[0]);
        }
        for index in 0..self.projected.len() {
            let start = self.projected[index];
            if index % map.width + 1 < map.width {
                self.line(start, self.projected[index + 1]);
            }
            if index / map.width + 1 < map.height {
                self.line(start, self.projected[index + map.width]);
            }
        }
    }

    fn line(&mut self, a: ScreenVertex, b: ScreenVertex) {
        let Some((a, b)) = clip(a, b, self.width, self.height) else {
            return;
        };
        let [mut x, mut y] = a.position.map(|value| value.round() as i64);
        let [end_x, end_y] = b.position.map(|value| value.round() as i64);
        let dx = (end_x - x).abs();
        let dy = -(end_y - y).abs();
        let sx = if x < end_x { 1 } else { -1 };
        let sy = if y < end_y { 1 } else { -1 };
        let mut error = dx + dy;
        let steps = dx.max(-dy).max(1) as f64;
        let mut step = 0;
        loop {
            self.buffer[y as usize * self.width + x as usize] =
                interpolate_color(a.color, b.color, step as f64 / steps);
            if x == end_x && y == end_y {
                break;
            }
            let twice = 2 * error;
            if twice >= dy {
                error += dy;
                x += sx;
            }
            if twice <= dx {
                error += dx;
                y += sy;
            }
            step += 1;
        }
    }
}

fn interpolate_color(a: u32, b: u32, fraction: f64) -> u32 {
    if a == b {
        return a;
    }
    let mut color = 0;
    for shift in [0, 8, 16] {
        let start = f64::from((a >> shift) & 0xff);
        let end = f64::from((b >> shift) & 0xff);
        color |= ((start + (end - start) * fraction).round() as u32) << shift;
    }
    color
}

fn clip(
    a: ScreenVertex,
    b: ScreenVertex,
    width: usize,
    height: usize,
) -> Option<(ScreenVertex, ScreenVertex)> {
    if width == 0 || height == 0 {
        return None;
    }
    let [x, y] = a.position;
    let dx = b.position[0] - x;
    let dy = b.position[1] - y;
    let mut enter: f64 = 0.0;
    let mut exit: f64 = 1.0;
    // Liang-Barsky clips before rasterization, including extremely long offscreen edges.
    for (p, q) in [
        (-dx, x),
        (dx, (width - 1) as f64 - x),
        (-dy, y),
        (dy, (height - 1) as f64 - y),
    ] {
        if p == 0.0 {
            if q < 0.0 {
                return None;
            }
        } else {
            let ratio = q / p;
            if p < 0.0 {
                enter = enter.max(ratio);
            } else {
                exit = exit.min(ratio);
            }
            if enter > exit {
                return None;
            }
        }
    }
    let at = |t: f64| ScreenVertex {
        position: [
            (x + dx * t).clamp(0.0, (width - 1) as f64),
            (y + dy * t).clamp(0.0, (height - 1) as f64),
        ],
        color: interpolate_color(a.color, b.color, t),
    };
    Some((at(enter), at(exit)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(x: f64, y: f64, color: u32) -> ScreenVertex {
        ScreenVertex {
            position: [x, y],
            color,
        }
    }

    #[test]
    fn draws_all_octants_and_degenerate_lines() {
        let mut renderer = Renderer::new(11, 11).unwrap();
        for (x, y) in [
            (9, 7),
            (7, 9),
            (3, 9),
            (1, 7),
            (1, 3),
            (3, 1),
            (7, 1),
            (9, 3),
            (5, 5),
        ] {
            renderer.buffer.fill(BACKGROUND);
            renderer.line(
                vertex(5.0, 5.0, 0xffffff),
                vertex(x as f64, y as f64, 0xffffff),
            );
            assert_eq!(renderer.buffer[5 * 11 + 5], 0xffffff);
            assert_eq!(renderer.buffer[y * 11 + x], 0xffffff);
            assert_eq!(
                renderer
                    .buffer
                    .iter()
                    .filter(|&&pixel| pixel != BACKGROUND)
                    .count(),
                x.abs_diff(5).max(y.abs_diff(5)) + 1
            );
        }
    }

    #[test]
    fn clips_huge_lines_and_preserves_color_at_clip_boundaries() {
        let mut renderer = Renderer::new(5, 5).unwrap();
        renderer.line(vertex(-1e12, 0.0, 0xffffff), vertex(1e12, 0.0, 0xffffff));
        assert!(renderer.buffer[..5].iter().all(|&pixel| pixel == 0xffffff));
        renderer.line(vertex(-5.0, 2.0, 0xff0000), vertex(5.0, 2.0, 0x0000ff));
        assert_eq!(renderer.buffer[10], 0x800080);
        assert_eq!(renderer.buffer[14], 0x1a00e6);
        for (a, b) in [
            (vertex(-10.0, -1.0, 0), vertex(10.0, -1.0, 0)),
            (vertex(8.0, 1.0, 0), vertex(9.0, 4.0, 0)),
            (vertex(2.0, 10.0, 0), vertex(2.0, 10.0, 0)),
        ] {
            assert!(clip(a, b, 5, 5).is_none());
        }
        let mut single = Renderer::new(1, 1).unwrap();
        single.line(vertex(-1.0, -1.0, 0xffffff), vertex(1.0, 1.0, 0xffffff));
        assert_eq!(single.buffer, [0xffffff]);
    }

    #[test]
    fn renders_grid_neighbors_without_diagonals_and_single_vertices() {
        let map = Map::parse("0,0xff 0,0xff\n0,0xff 0,0xff").unwrap();
        let mut camera = Camera::default();
        camera.preset(true, &map, (21, 21));
        let mut renderer = Renderer::new(21, 21).unwrap();
        renderer.render(Some(&map), &camera);
        assert_eq!(renderer.buffer[10 * 21 + 10], BACKGROUND);
        for (x, y) in [(2, 2), (10, 2), (19, 10), (10, 19), (2, 10)] {
            assert_eq!(renderer.buffer[y * 21 + x], 0xff);
        }
        let map = Map::parse("9,0x123456").unwrap();
        camera.reset(&map, (21, 21));
        renderer.render(Some(&map), &camera);
        assert_eq!(renderer.buffer[10 * 21 + 10], 0x123456);
        assert_eq!(
            renderer.buffer.iter().filter(|&&c| c != BACKGROUND).count(),
            1
        );
    }

    #[test]
    fn renders_large_bundled_terrains_after_transforms_and_resize() {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("maps");
        let mut renderer = Renderer::new(1080, 720).unwrap();
        let mut camera = Camera::default();
        for name in ["elem-fract.fdf", "julia.fdf"] {
            let map = crate::file::load(&directory.join(name)).unwrap();
            camera.reset(&map, renderer.size());
            let started = std::time::Instant::now();
            renderer.render(Some(&map), &camera);
            eprintln!(
                "{name}: {} vertices rendered in {:?}",
                map.vertices.len(),
                started.elapsed()
            );
            assert!(renderer.buffer.iter().any(|&pixel| pixel != BACKGROUND));
            camera.rotate([0.3, -0.5, 0.1]);
            camera.zoom_by(20.0);
            camera.adjust_height(99.0);
            camera.pan_by(-1000.0, 2000.0);
            renderer.render(Some(&map), &camera);
            assert!(renderer.projected.iter().all(|vertex| {
                vertex
                    .position
                    .iter()
                    .all(|coordinate| coordinate.is_finite())
            }));
            renderer.resize(320, 240).unwrap();
            camera.preset(true, &map, renderer.size());
            renderer.render(Some(&map), &camera);
            assert_eq!(renderer.buffer.len(), 320 * 240);
            assert!(renderer.buffer.iter().any(|&pixel| pixel != BACKGROUND));
            renderer.resize(0, 0).unwrap();
            renderer.render(Some(&map), &camera);
            assert!(renderer.buffer.is_empty());
            renderer.resize(1080, 720).unwrap();
        }
    }
}
