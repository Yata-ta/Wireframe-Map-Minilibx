# Wireframe Map

A low-level Rust FDF terrain viewer for Windows and Linux. Projection, three-axis
rotation, line clipping, color interpolation, and Bresenham rasterization run on
the CPU. `minifb` provides the window/framebuffer and input; `rfd` provides native
file dialogs.

## Build and run

Install a current stable Rust toolchain from <https://rustup.rs>.

### Windows

Use the MSVC Rust toolchain with Visual Studio Build Tools and its **Desktop
development with C++** workload (including the Windows SDK).

```powershell
cargo run --release -- .\maps\42.fdf
cargo run --release
```

### Linux

The window uses X11, including XWayland on Wayland desktops. Native Wayland-only
sessions without XWayland are not supported by this build configuration.
The file picker uses GTK3. On Ubuntu/Debian:

```sh
sudo apt-get update
sudo apt-get install build-essential pkg-config libx11-dev libxcursor-dev libxrandr-dev libxi-dev libgtk-3-dev
cargo run --release -- maps/mars.fdf
```

A graphical desktop is required to run the application, but not to run the unit
tests. On other distributions, install the equivalent X11 and GTK3 development
packages.

### Loading maps

Supply one path (quote paths containing spaces), or run without arguments to
open a native file picker immediately. Canceling leaves an empty viewer; press
**O** to try again. A successful load restores the default isometric view and
fits the map to the window.

Interactive loading errors appear in a message dialog and stderr, preserving
the current map and camera. An unreadable or invalid command-line map exits
with a nonzero status. `--help` prints usage without opening a window.

```sh
cargo run --release -- --help
```

## Controls

| Input | Action |
| --- | --- |
| Left mouse drag | Pan |
| Right or middle mouse drag | Rotate around X/Y |
| Mouse wheel | Zoom in/out |
| Arrow keys | Rotate around X/Y |
| Q / E | Rotate around Z |
| W / A / S / D | Pan up / left / down / right |
| + / - (also numpad) | Zoom in / out |
| [ / ] | Decrease / increase terrain height scale |
| I / T | Isometric / top preset, fitting the current height scale |
| F | Fit the current orientation; clear pan and zoom |
| R | Reset orientation, height scale, pan, and zoom; fit |
| O | Open another map |
| Escape or window close button | Exit |

Zoom is bounded to 0.01x-1000x the fitted scale; height scale is bounded to 0-100.
Zoom is centered on the viewport, not the mouse cursor. Resizing preserves the
camera and recenters the viewport; press F to refit if needed. Essential controls
and map dimensions appear in the title; full controls are also printed to the
console.

## FDF format

Maps are rectangular grids. Each whitespace-separated vertex is a signed 32-bit
integer height, optionally followed by a comma and a hexadecimal RGB color:

```text
0             1,0xFF0000  0
-1,0xff       4,0x00FF00  2
```

Colors accept `0x` or `0X` and one to six hexadecimal digits: `0xff` is blue,
`0x0` is black. Uncolored vertices use an elevation gradient; flat uncolored
maps use its midpoint. Colors interpolate along edges. Rows connect only to
horizontal and vertical neighbors.

Windows/Linux line endings, tabs, and leading/trailing blank lines are
accepted. Empty maps, internal blank rows, inconsistent row widths, invalid
heights, and malformed colors are rejected with line/column diagnostics rather
than dropping vertices.

**Known fixture issue:** [`maps/pylone.fdf`](maps/pylone.fdf) has 47 entries on
line 20 instead of 48. It is intentionally left unchanged and rejected with a
clear error. All other bundled maps parse successfully.

## Validation and architecture

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --release
```

Tests cover map parsing and bundled fixtures, transform/fitting edge cases,
bounded camera controls, clipped rasterization, map connectivity, transactional
loading, and drag-state reset. The CI workflow runs these checks on Windows and
Linux; it does not exercise native dialogs or graphical interaction.

- [`src/file.rs`](src/file.rs): validated map model, parser, and file reading.
- [`src/camera.rs`](src/camera.rs): centered transforms, orthographic projection,
  fit, and camera state.
- [`src/drawing.rs`](src/drawing.rs): reusable framebuffer, projected vertex
  cache, clipping, and colored line drawing.
- [`src/main.rs`](src/main.rs): command line, native window/dialogs, application
  state, input, and event loop.

Use release builds for large terrains. Each changed frame projects each vertex
once and clips edges before rasterization; unchanged geometry is not redrawn.
The loop targets 60 updates per second, not a guaranteed rendering frame rate.

This is a wireframe viewer: it has no perspective, filled surfaces, hidden-line
removal, GPU renderer, or anti-aliasing. Back-facing grid edges remain visible.
