//! Clean-room noise-based overworld terrain for the single-player mode.
//!
//! The generator layers several gradient-noise fields (continentalness, erosion,
//! ridge/peaks, temperature and humidity) to pick ocean basins, rolling land,
//! beaches and mountain ranges, and selects a surface biome for each column.
//! It is an independent implementation and is not derived from any third-party
//! launcher or from Minecraft's own worldgen sources.

/// Sea level of the generated overworld (vanilla uses 63).
pub const SEA_LEVEL: i32 = 63;

/// Default world seed for the local terrain.
pub const DEFAULT_SEED: u64 = 0x5859_434C_3236_34;

fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Classic improved Perlin noise over a 256-entry permutation table.
#[derive(Clone)]
pub struct Perlin {
    perm: [u8; 512],
}

impl Perlin {
    pub fn new(seed: u64) -> Self {
        let mut p = [0u8; 256];
        for (i, slot) in p.iter_mut().enumerate() { *slot = i as u8; }
        let mut state = seed | 1;
        for i in (1..256).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let j = (state % (i as u64 + 1)) as usize;
            p.swap(i, j);
        }
        let mut perm = [0u8; 512];
        for i in 0..512 { perm[i] = p[i & 255]; }
        Self { perm }
    }

    fn fade(t: f32) -> f32 { t * t * t * (t * (t * 6.0 - 15.0) + 10.0) }

    fn grad(hash: u8, x: f32, y: f32) -> f32 {
        match hash & 7 {
            0 => x + y,
            1 => -x + y,
            2 => x - y,
            3 => -x - y,
            4 => x,
            5 => -x,
            6 => y,
            _ => -y,
        }
    }

    pub fn noise2(&self, x: f32, y: f32) -> f32 {
        let xi = x.floor();
        let yi = y.floor();
        let xf = x - xi;
        let yf = y - yi;
        let xi = (xi as i32 & 255) as usize;
        let yi = (yi as i32 & 255) as usize;
        let u = Self::fade(xf);
        let v = Self::fade(yf);
        let aa = self.perm[self.perm[xi] as usize + yi];
        let ab = self.perm[self.perm[xi] as usize + yi + 1];
        let ba = self.perm[self.perm[xi + 1] as usize + yi];
        let bb = self.perm[self.perm[xi + 1] as usize + yi + 1];
        let x1 = lerp(Self::grad(aa, xf, yf), Self::grad(ba, xf - 1.0, yf), u);
        let x2 = lerp(Self::grad(ab, xf, yf - 1.0), Self::grad(bb, xf - 1.0, yf - 1.0), u);
        lerp(x1, x2, v) * 0.72
    }

    pub fn fbm2(&self, x: f32, y: f32, octaves: u32, gain: f32) -> f32 {
        let mut amp = 1.0f32;
        let mut freq = 1.0f32;
        let mut sum = 0.0f32;
        let mut norm = 0.0f32;
        for _ in 0..octaves {
            sum += self.noise2(x * freq, y * freq) * amp;
            norm += amp;
            amp *= gain;
            freq *= 2.0;
        }
        sum / norm
    }
}

/// Biomes the local generator distinguishes (only surface/tree style differ).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Biome {
    Ocean,
    Beach,
    Plains,
    Forest,
    Desert,
    Taiga,
    SnowyPlains,
    Mountains,
}

impl Biome {
    /// True for biomes whose surface (or trees) use cold-weather blocks.
    pub fn is_cold(self) -> bool { matches!(self, Biome::Taiga | Biome::SnowyPlains) }
    pub fn name(self) -> &'static str {
        match self {
            Biome::Ocean => "ocean",
            Biome::Beach => "beach",
            Biome::Plains => "plains",
            Biome::Forest => "forest",
            Biome::Desert => "desert",
            Biome::Taiga => "taiga",
            Biome::SnowyPlains => "snowy_plains",
            Biome::Mountains => "mountains",
        }
    }
}

pub struct TerrainNoise {
    pub continental: Perlin,
    pub erosion: Perlin,
    pub peaks: Perlin,
    pub temperature: Perlin,
    pub humidity: Perlin,
}

impl TerrainNoise {
    pub fn new(seed: u64) -> Self {
        let mix = |salt: u64| -> Perlin {
            let mut s = seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
            s ^= s >> 29;
            s = s.wrapping_mul(0xBF58_476D_1CE4_E5B9);
            s ^= s >> 32;
            Perlin::new(s)
        };
        Self {
            continental: mix(1),
            erosion: mix(2),
            peaks: mix(3),
            temperature: mix(4),
            humidity: mix(5),
        }
    }

    /// Continentalness in roughly -1..=1: negative is ocean, positive is inland.
    pub fn continentalness(&self, x: f32, z: f32) -> f32 {
        (self.continental.fbm2(x / 1300.0, z / 1300.0, 4, 0.5) * 3.5).clamp(-1.0, 1.0)
    }

    pub fn erosion(&self, x: f32, z: f32) -> f32 {
        (self.erosion.fbm2(x / 650.0, z / 650.0, 3, 0.5) * 3.5).clamp(-1.0, 1.0)
    }

    /// Ridged peaks factor in 0..=1 (1 = ridge crest).
    pub fn peaks(&self, x: f32, z: f32) -> f32 {
        let r = self.peaks.fbm2(x / 260.0, z / 260.0, 3, 0.5) * 3.0;
        (1.0 - (r * 2.0).abs()).clamp(0.0, 1.0)
    }

    pub fn temperature(&self, x: f32, z: f32) -> f32 {
        (self.temperature.fbm2(x / 1500.0, z / 1500.0, 2, 0.5) + self.temperature.noise2(x / 180.0, z / 180.0) * 0.25) * 3.0
    }

    pub fn humidity(&self, x: f32, z: f32) -> f32 {
        self.humidity.fbm2(x / 1100.0, z / 1100.0, 2, 0.5) * 3.5
    }

    /// Top solid block y of the terrain column at (x, z).
    pub fn height(&self, x: i32, z: i32) -> i32 {
        let xf = x as f32;
        let zf = z as f32;
        let c = self.continentalness(xf, zf);
        let e = self.erosion(xf, zf);
        let pv = self.peaks(xf, zf);
        let detail = self.peaks.noise2(xf / 36.0, zf / 36.0) * 1.4;
        let h = if c < -0.18 {
            let depth = smoothstep(0.0, 1.0, (-c - 0.18) / 0.45);
            62.0 - depth * 34.0 + pv * 4.0 + detail
        } else {
            let land = smoothstep(-0.18, 0.05, c);
            let inland = smoothstep(0.0, 0.45, c);
            let mountains = smoothstep(0.50, 0.92, pv) * (1.0 - smoothstep(-0.35, 0.25, e));
            63.0 + land * 5.0 + inland * 8.0 + e * 3.0 + detail + mountains * (12.0 + inland * 46.0)
        };
        (h.round() as i32).clamp(20, 180)
    }

    /// Surface biome at (x, z), consistent with `height`.
    pub fn biome(&self, x: i32, z: i32) -> Biome {
        let h = self.height(x, z);
        let xf = x as f32;
        let zf = z as f32;
        let t = self.temperature(xf, zf);
        let u = self.humidity(xf, zf);
        if h < SEA_LEVEL { return Biome::Ocean; }
        if h <= SEA_LEVEL + 2 { return Biome::Beach; }
        if h >= 96 { return Biome::Mountains; }
        if t > 0.22 && u < 0.05 { return Biome::Desert; }
        if t < -0.25 {
            return if u > 0.0 { Biome::Taiga } else { Biome::SnowyPlains };
        }
        if u > 0.1 { Biome::Forest } else { Biome::Plains }
    }
}

static TERRAIN: std::sync::OnceLock<TerrainNoise> = std::sync::OnceLock::new();

pub fn terrain() -> &'static TerrainNoise {
    TERRAIN.get_or_init(|| TerrainNoise::new(DEFAULT_SEED))
}

/// Deterministic terrain height (top solid block y) at world x,z.
pub fn height_at(x: i32, z: i32) -> i32 { terrain().height(x, z) }

/// Deterministic surface biome at world x,z.
pub fn biome_at(x: i32, z: i32) -> Biome { terrain().biome(x, z) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perlin_noise_is_deterministic_and_bounded() {
        let a = Perlin::new(7);
        let b = Perlin::new(7);
        let mut min = f32::MAX;
        let mut max = f32::MIN;
        for i in 0..200 {
            let x = i as f32 * 0.37;
            let y = i as f32 * 0.11;
            let n = a.noise2(x, y);
            assert_eq!(n, b.noise2(x, y));
            min = min.min(n);
            max = max.max(n);
        }
        assert!(min > -1.5 && max < 1.5, "noise range {min}..{max}");
        assert!(max - min > 0.5, "noise should vary");
    }

    #[test]
    fn terrain_mixes_oceans_and_land() {
        let mut ocean = 0;
        let mut land = 0;
        let mut max_h = i32::MIN;
        let mut min_h = i32::MAX;
        for gx in 0..48 {
            for gz in 0..48 {
                let h = height_at(gx * 96 - 2304, gz * 96 - 2304);
                if h < SEA_LEVEL { ocean += 1; } else { land += 1; }
                max_h = max_h.max(h);
                min_h = min_h.min(h);
            }
        }
        let total = ocean + land;
        assert!(ocean * 100 / total >= 10, "too few ocean columns: {ocean}/{total}");
        assert!(land > ocean, "land should dominate: land={land} ocean={ocean}");
        assert!(max_h >= 70 && max_h <= 180, "max height {max_h}");
        assert!(min_h >= 20, "min height {min_h}");
    }

    #[test]
    fn biomes_are_consistent_with_heights() {
        let mut seen = std::collections::HashSet::new();
        for gx in 0..60 {
            for gz in 0..60 {
                let x = gx * 80 - 2400;
                let z = gz * 80 - 2400;
                let h = height_at(x, z);
                let b = biome_at(x, z);
                seen.insert(b.name());
                if h < SEA_LEVEL { assert_eq!(b, Biome::Ocean); }
                if b == Biome::Beach { assert!(h <= SEA_LEVEL + 2); }
            }
        }
        for name in ["ocean", "beach", "plains", "forest", "desert", "taiga", "snowy_plains", "mountains"] {
            assert!(seen.contains(name), "biome {name} never generated; saw {seen:?}");
        }
    }

    #[test]
    fn spawn_column_is_land() {
        assert!(height_at(0, 0) > SEA_LEVEL, "spawn height {} is underwater", height_at(0, 0));
    }
}