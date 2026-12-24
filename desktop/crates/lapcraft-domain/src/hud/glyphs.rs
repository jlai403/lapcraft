use std::collections::HashMap;

pub const MAGIC: &[u8; 4] = b"HUD2";
pub const PIPELINE_VERSION: i32 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct GlyphTemplate {
    pub ch: char,
    pub pixels: Vec<f32>,
    pub aspect: f32,
}

#[derive(Clone, Debug)]
pub struct HudGlyphs {
    cell_width: i32,
    cell_height: i32,
    templates: Vec<GlyphTemplate>,
    chars: Vec<char>,
    index: HashMap<char, usize>,
}

impl HudGlyphs {
    pub fn cell_width(&self) -> i32 {
        self.cell_width
    }

    pub fn cell_height(&self) -> i32 {
        self.cell_height
    }

    pub fn class_count(&self) -> usize {
        self.chars.len()
    }

    pub fn pixel_count(&self) -> usize {
        (self.cell_width * self.cell_height).max(0) as usize
    }

    pub fn index_of(&self, ch: char) -> Option<usize> {
        self.index.get(&ch).copied()
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, String> {
        let mut reader = ByteReader::new(bytes);
        let magic = reader.take(4)?;
        if magic != MAGIC {
            return Err(format!(
                "bad atlas magic: expected {}, got {:?}",
                String::from_utf8_lossy(MAGIC),
                String::from_utf8_lossy(magic)
            ));
        }
        let version = reader.i32()?;
        if version != PIPELINE_VERSION {
            return Err(format!(
                "atlas pipeline {version} != {PIPELINE_VERSION}, rebuild with tools/hud/hud-glyphs.sh"
            ));
        }
        let width = reader.i32()?;
        let height = reader.i32()?;
        let count = reader.i32()?;
        if width <= 0 || height <= 0 || count < 0 {
            return Err("invalid atlas dimensions".to_owned());
        }
        let pixel_count = (width * height) as usize;
        let mut templates = Vec::with_capacity(count as usize);
        for _ in 0..count {
            let ch = reader.u8()? as char;
            let aspect = reader.f32()?;
            let mut pixels = Vec::with_capacity(pixel_count);
            for _ in 0..pixel_count {
                pixels.push(f32::from(reader.u8()?) / 255.0);
            }
            templates.push(GlyphTemplate { ch, pixels, aspect });
        }
        let mut chars: Vec<char> = templates
            .iter()
            .map(|template| template.ch)
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        chars.sort_unstable();
        let index = chars
            .iter()
            .enumerate()
            .map(|(position, ch)| (*ch, position))
            .collect();
        Ok(Self {
            cell_width: width,
            cell_height: height,
            templates,
            chars,
            index,
        })
    }

    pub fn scores(&self, cell: &[f32], aspect: f32, holes: i32, out: &mut [f32]) {
        for value in out.iter_mut() {
            *value = -1e9;
        }
        for template in &self.templates {
            let Some(class_index) = self.index_of(template.ch) else {
                continue;
            };
            let raw = ncc(cell, &template.pixels);
            let aspect_penalty = 0.5 * (aspect - template.aspect).abs() / template.aspect.max(0.1);
            let score = raw - aspect_penalty;
            if score > out[class_index] {
                out[class_index] = score;
            }
        }
        for (class_index, ch) in self.chars.iter().enumerate() {
            let expected = hole_expectation(*ch);
            if expected >= 0.0 {
                out[class_index] -= 0.4 * (f32::from(holes as i16) - expected).abs();
            }
        }
    }
}

pub fn hole_expectation(ch: char) -> f32 {
    match ch {
        '0' | '6' | '9' => 1.0,
        '1' | '2' | '3' | '5' | '7' => 0.0,
        '8' => 2.0,
        _ => -1.0,
    }
}

pub fn ncc(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return 0.0;
    }
    let count = a.len() as f32;
    let sum_a: f32 = a.iter().sum();
    let sum_b: f32 = b.iter().sum();
    let mean_a = sum_a / count;
    let mean_b = sum_b / count;
    let mut dot = 0.0f32;
    let mut da = 0.0f32;
    let mut db = 0.0f32;
    for (va, vb) in a.iter().zip(b.iter()) {
        let da_v = *va - mean_a;
        let db_v = *vb - mean_b;
        dot += da_v * db_v;
        da += da_v * da_v;
        db += db_v * db_v;
    }
    if da < 1e-9 || db < 1e-9 {
        return 0.0;
    }
    dot / (da * db).sqrt()
}

pub(crate) struct ByteReader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> ByteReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        if self.offset + count > self.bytes.len() {
            return Err("atlas truncated".to_owned());
        }
        let slice = &self.bytes[self.offset..self.offset + count];
        self.offset += count;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }

    fn i32(&mut self) -> Result<i32, String> {
        let bytes = self.take(4)?;
        Ok(i32::from_le_bytes(bytes.try_into().unwrap()))
    }

    fn f32(&mut self) -> Result<f32, String> {
        let bytes = self.take(4)?;
        Ok(f32::from_le_bytes(bytes.try_into().unwrap()))
    }
}
