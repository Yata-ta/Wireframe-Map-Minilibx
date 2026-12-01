use std::{fmt, fs, path::Path};

#[derive(Clone, Copy, Debug)]
pub struct Vertex {
    pub height: i32,
    pub color: Option<u32>,
}

#[derive(Debug)]
pub struct Map {
    pub width: usize,
    pub height: usize,
    pub vertices: Vec<Vertex>,
    pub min_height: i32,
    pub max_height: i32,
}

#[derive(Debug, PartialEq)]
pub struct ParseError {
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl ParseError {
    fn new(line: usize, column: usize, message: impl Into<String>) -> Self {
        Self {
            line,
            column,
            message: message.into(),
        }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "line {}, column {}: {}",
            self.line, self.column, self.message
        )
    }
}

impl std::error::Error for ParseError {}

impl Map {
    pub fn parse(contents: &str) -> Result<Self, ParseError> {
        let lines: Vec<_> = contents.lines().collect();
        let first = lines
            .iter()
            .position(|line| !line.trim().is_empty())
            .ok_or_else(|| ParseError::new(1, 1, "map is empty"))?;
        let last = lines
            .iter()
            .rposition(|line| !line.trim().is_empty())
            .expect("a nonempty first line exists");
        let mut vertices = Vec::new();
        let mut width = 0;
        let mut min_height = i32::MAX;
        let mut max_height = i32::MIN;

        for (row, line) in lines.iter().enumerate().take(last + 1).skip(first) {
            let mut count = 0;
            let mut offset = 0;
            let mut column = 1;
            for token in line.split_whitespace() {
                let start = offset + line[offset..].find(token).expect("token belongs to line");
                column += line[offset..start].chars().count();
                let (height, color) = match token.split_once(',') {
                    Some((height, color)) => (height, Some(color)),
                    None => (token, None),
                };
                let height = height.parse::<i32>().map_err(|_| {
                    ParseError::new(
                        row + 1,
                        column,
                        format!("invalid integer height '{height}'"),
                    )
                })?;
                let color = color
                    .map(|color| {
                        let hex = color
                            .strip_prefix("0x")
                            .or_else(|| color.strip_prefix("0X"))
                            .unwrap_or("");
                        if hex.is_empty()
                            || hex.len() > 6
                            || !hex.bytes().all(|c| c.is_ascii_hexdigit())
                        {
                            return Err(ParseError::new(
                                row + 1,
                                column,
                                format!("invalid RGB color '{color}'; expected 0x000000..0xFFFFFF"),
                            ));
                        }
                        u32::from_str_radix(hex, 16)
                            .map_err(|err| ParseError::new(row + 1, column, err.to_string()))
                    })
                    .transpose()?;
                min_height = min_height.min(height);
                max_height = max_height.max(height);
                vertices.push(Vertex { height, color });
                count += 1;
                offset = start + token.len();
                column += token.chars().count();
            }
            if count == 0 {
                return Err(ParseError::new(row + 1, 1, "blank row inside map"));
            }
            if row == first {
                width = count;
            } else if count != width {
                return Err(ParseError::new(
                    row + 1,
                    line.chars().count() + 1,
                    format!("ragged row: expected {width} vertices, found {count}"),
                ));
            }
        }
        Ok(Self {
            width,
            height: last - first + 1,
            vertices,
            min_height,
            max_height,
        })
    }
}

pub fn load(path: &Path) -> Result<Map, String> {
    let contents =
        fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    Map::parse(&contents).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_signed_heights_colors_and_whitespace() {
        let map = Map::parse("\r\n  -2,0xff\t+3 \r\n0,0XAbCdEf 1,0x0\r\n \r\n").unwrap();
        assert_eq!((map.width, map.height), (2, 2));
        assert_eq!((map.min_height, map.max_height), (-2, 3));
        assert_eq!(map.vertices[0].color, Some(0xff));
        assert_eq!(map.vertices[1].color, None);
        assert_eq!(map.vertices[2].color, Some(0xabcdef));
        assert_eq!(map.vertices[3].color, Some(0));
    }

    #[test]
    fn rejects_invalid_maps_without_skipping_vertices() {
        for input in [
            "",
            " \n ",
            "1 2\n3",
            "1\n\n2",
            "1 nope",
            "1.5",
            "2147483648",
            "1,ff",
            "1,0x",
            "1,0x1000000",
            "1,0xgg",
            "1,0xff,0xff",
        ] {
            assert!(Map::parse(input).is_err(), "accepted {input:?}");
        }
        let error = Map::parse("\n1 2\n 3 bad").unwrap_err();
        assert_eq!((error.line, error.column), (3, 4));
    }

    #[test]
    fn validates_every_bundled_map_including_known_ragged_fixture() {
        let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("maps");
        let mut count = 0;
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|extension| extension == "fdf") {
                let contents = fs::read_to_string(&path).unwrap();
                if path.file_name().unwrap() == "pylone.fdf" {
                    let error = Map::parse(&contents).unwrap_err();
                    assert_eq!((error.line, error.column), (20, 109));
                    assert_eq!(error.message, "ragged row: expected 48 vertices, found 47");
                } else {
                    let map = load(&path).unwrap_or_else(|error| panic!("{error}"));
                    assert_eq!(map.vertices.len(), map.width * map.height);
                }
                count += 1;
            }
        }
        assert!(count > 0, "no bundled fixtures found");
    }
}
