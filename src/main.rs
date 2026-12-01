mod camera;
mod drawing;
mod file;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    process::ExitCode,
    time::Instant,
};

use camera::Camera;
use drawing::Renderer;
use file::Map;
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};

const INITIAL_SIZE: (usize, usize) = (1080, 720);
const HELP: &str = "\
Wireframe Map - CPU-rendered FDF terrain viewer
Usage: Wireframe-Map [map.fdf]
Without a path, opens a native file picker. Cancel to leave an empty viewer.

Mouse: left-drag pan | right/middle-drag rotate | wheel zoom
Keys: arrows rotate X/Y | Q/E rotate Z | WASD pan | +/- zoom
      [/] decrease/increase height | I isometric | T top view
      F fit current view | R reset all | O open map | Esc quit
";

enum Command {
    Help,
    View(Option<PathBuf>),
}

fn arguments(args: impl IntoIterator<Item = OsString>) -> Result<Command, String> {
    let mut args = args.into_iter();
    let Some(first) = args.next() else {
        return Ok(Command::View(None));
    };
    if args.next().is_some() {
        return Err("expected at most one map path; use --help for usage".to_string());
    }
    if first == "--help" || first == "-h" {
        Ok(Command::Help)
    } else if first.to_string_lossy().starts_with('-') {
        Err(format!(
            "unknown option '{}'; use --help",
            first.to_string_lossy()
        ))
    } else {
        Ok(Command::View(Some(PathBuf::from(first))))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum DragMode {
    Rotate,
    Pan,
}

struct App {
    map: Option<Map>,
    path: Option<PathBuf>,
    camera: Camera,
    renderer: Renderer,
    previous_drag: Option<([f64; 2], DragMode)>,
    dirty: bool,
}

impl App {
    fn new(size: (usize, usize)) -> Result<Self, String> {
        Ok(Self {
            map: None,
            path: None,
            camera: Camera::default(),
            renderer: Renderer::new(size.0, size.1)?,
            previous_drag: None,
            dirty: true,
        })
    }

    fn load(&mut self, path: &Path) -> Result<(), String> {
        let map = file::load(path)?;
        self.camera.reset(&map, self.renderer.size());
        self.map = Some(map);
        self.path = Some(path.to_path_buf());
        self.previous_drag = None;
        self.dirty = true;
        Ok(())
    }

    fn title(&self) -> String {
        match (&self.map, &self.path) {
            (Some(map), Some(path)) => {
                format!(
                "Wireframe Map - {} ({}x{}) | Drag: pan/rotate | Wheel: zoom | O: open | R: reset",
                path.file_name().unwrap_or(path.as_os_str()).to_string_lossy(),
                map.width,
                map.height
            )
            }
            _ => "Wireframe Map - No map | O: open a map | Esc: quit".to_string(),
        }
    }

    fn open_dialog(&mut self) {
        self.previous_drag = None;
        if let Some(path) = rfd::FileDialog::new()
            .set_title("Open an FDF map")
            .add_filter("FDF maps", &["fdf"])
            .pick_file()
        {
            match self.load(&path) {
                Ok(()) => println!("Loaded {}", path.display()),
                Err(error) => {
                    eprintln!("Cannot open map: {error}");
                    rfd::MessageDialog::new()
                        .set_title("Cannot open map")
                        .set_description(&error)
                        .set_level(rfd::MessageLevel::Error)
                        .show();
                }
            }
        }
    }

    fn drag(&mut self, position: Option<[f64; 2]>, mode: Option<DragMode>) {
        let current = position.zip(mode);
        if let (Some((previous, previous_mode)), Some((position, mode))) =
            (self.previous_drag, current)
        {
            if mode == previous_mode {
                let dx = position[0] - previous[0];
                let dy = position[1] - previous[1];
                if dx != 0.0 || dy != 0.0 {
                    match mode {
                        DragMode::Rotate => self.camera.rotate([dy * 0.008, dx * 0.008, 0.0]),
                        DragMode::Pan => self.camera.pan_by(dx, dy),
                    }
                    self.dirty = true;
                }
            }
        }
        self.previous_drag = current;
    }

    fn input(&mut self, window: &Window, dt: f64) {
        if !window.is_active() || self.map.is_none() {
            self.previous_drag = None;
            return;
        }
        let mode = if window.get_mouse_down(MouseButton::Right)
            || window.get_mouse_down(MouseButton::Middle)
        {
            Some(DragMode::Rotate)
        } else if window.get_mouse_down(MouseButton::Left) {
            Some(DragMode::Pan)
        } else {
            None
        };
        let position = window
            .get_mouse_pos(MouseMode::Discard)
            .map(|(x, y)| [f64::from(x), f64::from(y)]);
        self.drag(position, mode);

        let axis = |negative, positive| {
            f64::from(u8::from(window.is_key_down(positive)))
                - f64::from(u8::from(window.is_key_down(negative)))
        };
        let rotation = [
            axis(Key::Up, Key::Down),
            axis(Key::Left, Key::Right),
            axis(Key::Q, Key::E),
        ];
        let pan = [axis(Key::A, Key::D), axis(Key::W, Key::S)];
        let zoom = axis(Key::Minus, Key::Equal) + axis(Key::NumPadMinus, Key::NumPadPlus);
        let height = axis(Key::LeftBracket, Key::RightBracket);
        let scroll = window.get_scroll_wheel().map_or(0.0, |(_, y)| f64::from(y));
        if rotation != [0.0; 3] || pan != [0.0; 2] || zoom != 0.0 || height != 0.0 || scroll != 0.0
        {
            self.camera.rotate(rotation.map(|value| value * dt * 1.5));
            self.camera.pan_by(pan[0] * dt * 350.0, pan[1] * dt * 350.0);
            self.camera.zoom_by(zoom * dt * 1.5 + scroll * 0.12);
            self.camera.adjust_height(height * dt * 2.0);
            self.dirty = true;
        }

        let map = self.map.as_ref().expect("map was checked above");
        for key in window.get_keys_pressed(KeyRepeat::No) {
            match key {
                Key::R => self.camera.reset(map, self.renderer.size()),
                Key::F => self.camera.fit(map, self.renderer.size()),
                Key::I => self.camera.preset(false, map, self.renderer.size()),
                Key::T => self.camera.preset(true, map, self.renderer.size()),
                _ => continue,
            }
            self.dirty = true;
        }
    }
}

fn run() -> Result<(), String> {
    let path = match arguments(std::env::args_os().skip(1))? {
        Command::Help => {
            print!("{HELP}");
            return Ok(());
        }
        Command::View(path) => path,
    };
    let mut app = App::new(INITIAL_SIZE)?;
    if let Some(path) = &path {
        app.load(path)?;
    }
    let mut window = Window::new(
        &app.title(),
        INITIAL_SIZE.0,
        INITIAL_SIZE.1,
        WindowOptions {
            resize: true,
            ..WindowOptions::default()
        },
    )
    .map_err(|error| format!("cannot create window: {error}"))?;
    window.set_target_fps(60);
    print!("{HELP}");
    if path.is_none() {
        window
            .update_with_buffer(&app.renderer.buffer, INITIAL_SIZE.0, INITIAL_SIZE.1)
            .map_err(|error| format!("cannot present window: {error}"))?;
        app.open_dialog();
        window.set_title(&app.title());
    }

    let mut previous_frame = Instant::now();
    while window.is_open() {
        let size = window.get_size();
        if size.0 == 0 || size.1 == 0 {
            app.previous_drag = None;
            window.update();
            previous_frame = Instant::now();
            continue;
        }
        if size != app.renderer.size() {
            app.renderer.resize(size.0, size.1)?;
            app.previous_drag = None;
            app.dirty = true;
        }
        if app.dirty {
            app.renderer.render(app.map.as_ref(), &app.camera);
            app.dirty = false;
        }
        window
            .update_with_buffer(&app.renderer.buffer, size.0, size.1)
            .map_err(|error| format!("cannot present window: {error}"))?;
        if !window.is_open() || (window.is_active() && window.is_key_down(Key::Escape)) {
            break;
        }
        let now = Instant::now();
        let dt = (now - previous_frame).as_secs_f64().min(0.1);
        previous_frame = now;
        if window.is_active() && window.is_key_pressed(Key::O, KeyRepeat::No) {
            app.open_dialog();
            window.set_title(&app.title());
            previous_frame = Instant::now();
            continue;
        }
        app.input(&window, dt);
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Wireframe Map: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_line_accepts_optional_path_and_help_and_rejects_extra_arguments() {
        let parse = |args: &[&str]| arguments(args.iter().map(OsString::from));
        assert!(matches!(parse(&[]).unwrap(), Command::View(None)));
        assert!(matches!(parse(&["--help"]).unwrap(), Command::Help));
        assert!(matches!(parse(&["-h"]).unwrap(), Command::Help));
        match parse(&["map with spaces.fdf"]).unwrap() {
            Command::View(Some(path)) => assert_eq!(path, Path::new("map with spaces.fdf")),
            _ => panic!("expected map path"),
        }
        assert!(parse(&["--unknown"]).is_err());
        assert!(parse(&["one.fdf", "two.fdf"]).is_err());
    }

    #[test]
    fn failed_load_preserves_map_camera_and_rendered_frame() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("maps");
        let mut app = App::new((100, 100)).unwrap();
        app.load(&directory.join("42.fdf")).unwrap();
        app.camera.pan_by(20.0, 10.0);
        let before = app
            .camera
            .projector(app.map.as_ref().unwrap(), (100, 100))
            .project(0);
        app.renderer.render(app.map.as_ref(), &app.camera);
        let pixels = app.renderer.buffer.clone();
        for path in [
            directory.join("pylone.fdf"),
            directory.join("not-present.fdf"),
        ] {
            assert!(app.load(&path).is_err());
            assert_eq!(app.path.as_ref().unwrap(), &directory.join("42.fdf"));
            assert_eq!(
                app.camera
                    .projector(app.map.as_ref().unwrap(), (100, 100))
                    .project(0),
                before
            );
            app.renderer.render(app.map.as_ref(), &app.camera);
            assert_eq!(app.renderer.buffer, pixels);
        }
    }

    #[test]
    fn drag_requires_a_continuous_button_and_resets_after_focus_loss() {
        let mut app = App::new((100, 100)).unwrap();
        app.map = Some(Map::parse("0 1\n2 3").unwrap());
        let corner = |app: &App| app.camera.projector(app.map.as_ref().unwrap(), (100, 100)).project(3);
        let before = corner(&app);
        app.drag(Some([10.0, 10.0]), Some(DragMode::Rotate));
        assert_eq!(corner(&app), before);
        app.drag(Some([15.0, 20.0]), Some(DragMode::Rotate));
        let rotated_point = corner(&app);
        assert_ne!(rotated_point, before);
        app.drag(None, None);
        app.drag(Some([80.0, 90.0]), Some(DragMode::Rotate));
        assert_eq!(corner(&app), rotated_point);
        app.drag(Some([90.0, 90.0]), Some(DragMode::Pan));
        assert_eq!(corner(&app), rotated_point);
    }
}
