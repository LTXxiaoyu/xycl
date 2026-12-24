//! Blockstate dispatch and block-model geometry baking for Minecraft 26.4.
use crate::assets::{normalize_id, split_id, Assets};
use crate::blockstate::{canonical_variant_key, parse_props, BlockStateTable};
use serde_json::Value;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FaceDir {
    Down,
    Up,
    North,
    South,
    West,
    East,
}

impl FaceDir {
    pub fn from_name(s: &str) -> Option<Self> {
        Some(match s {
            "down" => Self::Down,
            "up" => Self::Up,
            "north" => Self::North,
            "south" => Self::South,
            "west" => Self::West,
            "east" => Self::East,
            _ => return None,
        })
    }

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn vec(self) -> [i32; 3] {
        match self {
            Self::Down => [0, -1, 0],
            Self::Up => [0, 1, 0],
            Self::North => [0, 0, -1],
            Self::South => [0, 0, 1],
            Self::West => [-1, 0, 0],
            Self::East => [1, 0, 0],
        }
    }

    pub fn normal(self) -> [f32; 3] {
        let v = self.vec();
        [v[0] as f32, v[1] as f32, v[2] as f32]
    }

    /// Face vertex positions in block-local units, in CuboidFace UV-corner order.
    pub fn vertices(self, from: [f32; 3], to: [f32; 3]) -> [[f32; 3]; 4] {
        let [x0, y0, z0] = from;
        let [x1, y1, z1] = to;
        match self {
            Self::Down => [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]],
            Self::Up => [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
            Self::North => [[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]],
            Self::South => [[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]],
            Self::West => [[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]],
            Self::East => [[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]],
        }
    }

    /// Default UV rect [minU, minV, maxU, maxV] in 0..16 units.
    pub fn default_uv(self, from: [f32; 3], to: [f32; 3]) -> [f32; 4] {
        let [fx, fy, fz] = from;
        let [tx, ty, tz] = to;
        match self {
            Self::Down => [fx, 16.0 - tz, tx, 16.0 - fz],
            Self::Up => [fx, fz, tx, tz],
            Self::North => [16.0 - tx, 16.0 - ty, 16.0 - fx, 16.0 - fy],
            Self::South => [fx, 16.0 - ty, tx, 16.0 - fy],
            Self::West => [fz, 16.0 - ty, tz, 16.0 - fy],
            Self::East => [16.0 - tz, 16.0 - ty, 16.0 - fz, 16.0 - fy],
        }
    }
}

/// Rotate a vector around an axis (0=x, 1=y, 2=z) by degrees, right-handed.
pub fn rotate_vec(v: [f32; 3], axis: u8, degrees: f32) -> [f32; 3] {
    let r = degrees.to_radians();
    let (s, c) = (r.sin(), r.cos());
    let [x, y, z] = v;
    match axis {
        0 => [x, y * c - z * s, y * s + z * c],
        1 => [x * c + z * s, y, -x * s + z * c],
        _ => [x * c - y * s, x * s + y * c, z],
    }
}

/// Rotate a block-local point around the block center (0.5, 0.5, 0.5).
fn rotate_about_center(p: [f32; 3], axis: u8, degrees: f32) -> [f32; 3] {
    let q = [p[0] - 0.5, p[1] - 0.5, p[2] - 0.5];
    let r = rotate_vec(q, axis, degrees);
    [r[0] + 0.5, r[1] + 0.5, r[2] + 0.5]
}

fn rotate_int_dir(d: [i32; 3], axis: u8, degrees: f32) -> [i32; 3] {
    let r = rotate_vec([d[0] as f32, d[1] as f32, d[2] as f32], axis, degrees);
    [r[0].round() as i32, r[1].round() as i32, r[2].round() as i32]
}

#[derive(Clone, Debug)]
pub struct Variant {
    pub model: String,
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub uvlock: bool,
}

impl Variant {
    fn from_json(v: &Value) -> Option<Self> {
        let model = v.get("model")?.as_str()?.to_string();
        Some(Self {
            model,
            x: v.get("x").and_then(Value::as_i64).unwrap_or(0) as i32,
            y: v.get("y").and_then(Value::as_i64).unwrap_or(0) as i32,
            z: v.get("z").and_then(Value::as_i64).unwrap_or(0) as i32,
            uvlock: v.get("uvlock").and_then(Value::as_bool).unwrap_or(false),
        })
    }
}

#[derive(Clone, Debug)]
struct StateJson {
    variants: Option<HashMap<String, Vec<Variant>>>,
    multipart: Vec<Part>,
}

#[derive(Clone, Debug)]
struct Part {
    when: Option<Value>,
    variants: Vec<Variant>,
}

fn parse_variant_list(v: &Value) -> Vec<Variant> {
    match v {
        Value::Array(a) => a.iter().filter_map(Variant::from_json).collect(),
        Value::Object(_) => Variant::from_json(v).into_iter().collect(),
        _ => Vec::new(),
    }
}

impl StateJson {
    fn parse(v: &Value) -> Option<Self> {
        let mut variants = None;
        if let Some(map) = v.get("variants").and_then(Value::as_object) {
            let mut out = HashMap::new();
            for (k, val) in map {
                out.insert(k.clone(), parse_variant_list(val));
            }
            variants = Some(out);
        }
        let mut multipart = Vec::new();
        if let Some(parts) = v.get("multipart").and_then(Value::as_array) {
            for p in parts {
                let when = p.get("when").cloned();
                let variants = p.get("apply").map(parse_variant_list).unwrap_or_default();
                multipart.push(Part { when, variants });
            }
        }
        Some(Self { variants, multipart })
    }
}

fn match_when(when: &Value, props: &HashMap<&str, &str>) -> bool {
    match when {
        Value::Object(map) => {
            if let Some(and) = map.get("AND") {
                return and
                    .as_array()
                    .map(|a| a.iter().all(|v| match_when(v, props)))
                    .unwrap_or(false);
            }
            if let Some(or) = map.get("OR") {
                return or
                    .as_array()
                    .map(|a| a.iter().any(|v| match_when(v, props)))
                    .unwrap_or(false);
            }
            map.iter().all(|(k, v)| {
                let Some(want) = v.as_str() else { return false };
                let Some(actual) = props.get(k.as_str()) else { return false };
                want.split('|').any(|w| w == *actual)
            })
        }
        _ => false,
    }
}

#[derive(Clone, Debug)]
struct Face {
    dir: FaceDir,
    texture: String,
    uv: Option<[f32; 4]>,
    rotation: u8,
    tint: i32,
    cull: Option<FaceDir>,
}

#[derive(Clone, Debug)]
struct ElementRotation {
    origin: [f32; 3],
    axis: u8,
    angle: f32,
}

#[derive(Clone, Debug)]
pub(crate) struct Element {
    from: [f32; 3],
    to: [f32; 3],
    faces: Vec<Face>,
    rotation: Option<ElementRotation>,
}

fn parse_vec3(v: &Value) -> Option<[f32; 3]> {
    let a = v.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([
        a[0].as_f64()? as f32,
        a[1].as_f64()? as f32,
        a[2].as_f64()? as f32,
    ])
}

fn parse_elements(arr: &[Value]) -> Vec<Element> {
    let mut out = Vec::new();
    for e in arr {
        let Some(from) = e.get("from").and_then(parse_vec3) else { continue };
        let Some(to) = e.get("to").and_then(parse_vec3) else { continue };
        let mut faces = Vec::new();
        if let Some(map) = e.get("faces").and_then(Value::as_object) {
            for (fname, fv) in map {
                let Some(dir) = FaceDir::from_name(fname) else { continue };
                let texture = fv.get("texture").and_then(Value::as_str).unwrap_or("").to_string();
                let uv = fv.get("uv").and_then(|u| {
                    let a = u.as_array()?;
                    if a.len() != 4 {
                        return None;
                    }
                    Some([
                        a[0].as_f64()? as f32,
                        a[1].as_f64()? as f32,
                        a[2].as_f64()? as f32,
                        a[3].as_f64()? as f32,
                    ])
                });
                let rotation = fv.get("rotation").and_then(Value::as_f64).unwrap_or(0.0) as i32;
                let tint = fv.get("tintindex").and_then(Value::as_i64).unwrap_or(-1) as i32;
                let cull = fv.get("cullface").and_then(Value::as_str).and_then(FaceDir::from_name);
                faces.push(Face {
                    dir,
                    texture,
                    uv,
                    rotation: (rotation / 90).rem_euclid(4) as u8,
                    tint,
                    cull,
                });
            }
        }
        let rotation = e.get("rotation").and_then(|r| {
            let origin = r.get("origin").and_then(parse_vec3)?;
            let angle = r.get("angle").and_then(Value::as_f64).unwrap_or(0.0) as f32;
            let axis = match r.get("axis").and_then(Value::as_str).unwrap_or("y") {
                "x" => 0,
                "z" => 2,
                _ => 1,
            };
            Some(ElementRotation {
                origin: [origin[0] / 16.0, origin[1] / 16.0, origin[2] / 16.0],
                axis,
                angle,
            })
        });
        out.push(Element { from, to, faces, rotation });
    }
    out
}

#[derive(Clone, Debug)]
pub(crate) struct ResolvedModel {
    pub textures: HashMap<String, String>,
    pub elements: Rc<Vec<Element>>,
    pub missing: bool,
}

struct RawModel {
    parent: Option<String>,
    textures: HashMap<String, String>,
    elements: Option<Vec<Element>>,
    missing: bool,
}

/// A baked quad in block-local coordinates (0..1 cube).
#[derive(Clone, Debug)]
pub struct Quad {
    pub positions: [[f32; 3]; 4],
    pub uvs: [[f32; 2]; 4],
    pub normal: [f32; 3],
    /// Resolved texture id, e.g. minecraft:block/stone.
    pub texture: String,
    /// Neighbour direction to cull against, if the face has a cullface.
    pub cull: Option<[i32; 3]>,
    pub tint: i32,
}

/// Fully baked geometry for one block state.
#[derive(Default, Clone, Debug)]
pub struct StateGeometry {
    pub quads: Vec<Quad>,
    pub occluder: bool,
    pub full_cube: bool,
    pub translucent: bool,
}

fn resolve_final(value: &str, textures: &HashMap<String, String>, depth: u8) -> String {
    if depth > 16 {
        return "minecraft:missingno".to_string();
    }
    match value.strip_prefix('#') {
        Some(name) => match textures.get(name) {
            Some(v) => resolve_final(v, textures, depth + 1),
            None => "minecraft:missingno".to_string(),
        },
        None => normalize_id(value),
    }
}

fn normalize_model_id(s: &str) -> String {
    normalize_id(s)
}

/// A full cube used when a model cannot be resolved (all faces missing texture).
fn missing_cube_elements() -> Vec<Element> {
    let mut faces = Vec::new();
    for dir in [FaceDir::Down, FaceDir::Up, FaceDir::North, FaceDir::South, FaceDir::West, FaceDir::East] {
        faces.push(Face {
            dir,
            texture: "minecraft:missingno".to_string(),
            uv: None,
            rotation: 0,
            tint: -1,
            cull: None,
        });
    }
    vec![Element { from: [0.0, 0.0, 0.0], to: [16.0, 16.0, 16.0], faces, rotation: None }]
}

/// Blocks that entities can pass through (no collision), matched on the path
/// part of the block id.
pub fn is_passable_block(path: &str) -> bool {
    if matches!(path, "air" | "cave_air" | "void_air" | "structure_void" | "light" | "barrier") {
        return true;
    }
    if matches!(
        path,
        "water" | "lava" | "bubble_column" | "fire" | "soul_fire" | "cobweb" | "short_grass" | "tall_grass"
            | "fern" | "large_fern" | "dead_bush" | "seagrass" | "tall_seagrass" | "kelp" | "kelp_plant"
            | "sugar_cane" | "lily_pad" | "sweet_berry_bush" | "vine" | "glow_lichen" | "hanging_roots"
            | "small_dripleaf" | "big_dripleaf_stem" | "lever" | "tripwire" | "tripwire_hook" | "redstone_wire"
            | "snow" | "moss_carpet" | "pale_moss_carpet" | "pink_petals" | "wildflowers" | "leaf_litter"
            | "sculk_vein" | "cave_vines" | "cave_vines_plant" | "weeping_vines" | "weeping_vines_plant"
            | "twisting_vines" | "twisting_vines_plant" | "wheat" | "carrots" | "potatoes" | "beetroots"
            | "pumpkin_stem" | "melon_stem" | "attached_pumpkin_stem" | "attached_melon_stem" | "nether_wart"
            | "cocoa" | "chorus_flower" | "torchflower_crop" | "pitcher_crop" | "cactus_flower"
    ) {
        return true;
    }
    path.ends_with("_sapling")
        || path.starts_with("potted_")
        || path.contains("torch")
        || path.ends_with("_sign")
        || path.ends_with("_wall_sign")
        || path.ends_with("_hanging_sign")
        || path.ends_with("_wall_hanging_sign")
        || path.ends_with("_banner")
        || path.ends_with("_wall_banner")
        || path.ends_with("_button")
        || path.ends_with("_pressure_plate")
        || path.ends_with("_rail")
        || path.ends_with("_flower")
        || matches!(
            path,
            "dandelion" | "poppy" | "blue_orchid" | "allium" | "azure_bluet" | "red_tulip" | "orange_tulip"
                | "white_tulip" | "pink_tulip" | "oxeye_daisy" | "cornflower" | "lily_of_the_valley"
                | "wither_rose" | "torchflower" | "pitcher_plant" | "brown_mushroom" | "red_mushroom"
                | "crimson_fungus" | "warped_fungus" | "crimson_roots" | "warped_roots" | "nether_sprouts"
        )
}

pub struct BlockModels {
    assets: Assets,
    table: &'static BlockStateTable,
    blockstates: HashMap<String, Option<Rc<StateJson>>>,
    raw: HashMap<String, Rc<RawModel>>,
    resolved: HashMap<String, Rc<ResolvedModel>>,
    geometry: HashMap<u32, Rc<StateGeometry>>,
}

impl BlockModels {
    pub fn new(assets: Assets) -> Self {
        Self {
            assets,
            table: BlockStateTable::load(),
            blockstates: HashMap::new(),
            raw: HashMap::new(),
            resolved: HashMap::new(),
            geometry: HashMap::new(),
        }
    }

    pub fn assets(&self) -> &Assets {
        &self.assets
    }

    pub fn table(&self) -> &'static BlockStateTable {
        self.table
    }

    fn blockstate_json(&mut self, block_name: &str) -> Option<Rc<StateJson>> {
        if let Some(cached) = self.blockstates.get(block_name) {
            return cached.clone();
        }
        let (ns, path) = split_id(block_name);
        let file = format!("assets/{ns}/blockstates/{path}.json");
        let parsed = self
            .assets
            .read_text(&file)
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| StateJson::parse(&v))
            .map(Rc::new);
        self.blockstates.insert(block_name.to_string(), parsed.clone());
        parsed
    }

    fn raw_model(&mut self, id: &str) -> Rc<RawModel> {
        if let Some(m) = self.raw.get(id) {
            return m.clone();
        }
        let (ns, path) = split_id(id);
        let file = format!("assets/{ns}/models/{path}.json");
        let model = match self.assets.read_text(&file).and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            Some(v) => {
                let parent = v.get("parent").and_then(Value::as_str).map(normalize_model_id);
                let mut textures = HashMap::new();
                if let Some(map) = v.get("textures").and_then(Value::as_object) {
                    for (k, val) in map {
                        let spr = val
                            .as_str()
                            .or_else(|| val.get("sprite").and_then(Value::as_str));
                        if let Some(s) = spr {
                            textures.insert(k.clone(), s.to_string());
                        }
                    }
                }
                let elements = v.get("elements").and_then(Value::as_array).map(|a| parse_elements(a));
                RawModel { parent, textures, elements, missing: false }
            }
            None => RawModel { parent: None, textures: HashMap::new(), elements: None, missing: true },
        };
        let rc = Rc::new(model);
        self.raw.insert(id.to_string(), rc.clone());
        rc
    }

    fn resolve_model(&mut self, id: &str, depth: u8) -> Rc<ResolvedModel> {
        if let Some(m) = self.resolved.get(id) {
            return m.clone();
        }
        if depth > 32 {
            let m = Rc::new(ResolvedModel {
                textures: HashMap::new(),
                elements: Rc::new(Vec::new()),
                missing: true,
            });
            self.resolved.insert(id.to_string(), m.clone());
            return m;
        }
        let raw = self.raw_model(id);
        let mut textures = HashMap::new();
        let mut elements: Rc<Vec<Element>> = Rc::new(Vec::new());
        if let Some(parent) = &raw.parent {
            let p = self.resolve_model(parent, depth + 1);
            textures = p.textures.clone();
            elements = p.elements.clone();
        }
        // Keep raw texture values (#refs intact) until bake time: a child may
        // introduce a texture slot that an inherited #ref depends on.
        for (k, v) in &raw.textures {
            textures.insert(k.clone(), v.clone());
        }
        if let Some(own) = &raw.elements {
            elements = Rc::new(own.clone());
        }
        let m = Rc::new(ResolvedModel {
            textures,
            elements,
            missing: raw.missing,
        });
        self.resolved.insert(id.to_string(), m.clone());
        m
    }

    /// Collision-flag table indexed by block-state id. Collision is approximated
    /// as a full cube for every passable=false block with rendered geometry;
    /// thin shapes (slabs, stairs, fences, ...) therefore collide as full blocks.
    pub fn collision_table(&mut self) -> Vec<bool> {
        let count = self.table.len();
        let mut table = vec![false; count];
        for id in 0..count as u32 {
            let name = self.table.block_name(id).unwrap_or("minecraft:air").to_string();
            let path = name.split(':').nth(1).unwrap_or(&name).to_string();
            if is_passable_block(&path) {
                continue;
            }
            let g = self.state_geometry(id);
            table[id as usize] = g.occluder || !g.quads.is_empty();
        }
        table
    }

    /// Fluid kind table indexed by block-state id: 0 none, 1 water, 2 lava.
    pub fn fluid_table(&self) -> Vec<u8> {
        let count = self.table.len();
        let mut table = vec![0u8; count];
        for id in 0..count as u32 {
            let name = self.table.block_name(id).unwrap_or("minecraft:air").to_string();
            let path = name.split(':').nth(1).unwrap_or(&name);
            table[id as usize] = match path {
                "water" | "bubble_column" | "kelp" | "kelp_plant" | "seagrass" | "tall_seagrass" => 1,
                "lava" => 2,
                _ => 0,
            };
        }
        table
    }

    /// Bake all quads for a global block state id (blockstate variant dispatch).
    pub fn state_geometry(&mut self, state_id: u32) -> Rc<StateGeometry> {
        if let Some(g) = self.geometry.get(&state_id) {
            return g.clone();
        }
        let table = self.table;
        let Some(entry) = table.state(state_id) else {
            let g = Rc::new(StateGeometry::default());
            self.geometry.insert(state_id, g.clone());
            return g;
        };
        let block_name = table.block_name(state_id).unwrap_or("minecraft:air").to_string();
        let key = entry.key.clone();
        let props = parse_props(&key);
        let canon = canonical_variant_key(&key);

        let mut variants: Vec<Variant> = Vec::new();
        if let Some(sj) = self.blockstate_json(&block_name) {
            if let Some(map) = &sj.variants {
                let mut chosen: Option<&Vec<Variant>> = None;
                if let Some(list) = map.get(&canon) {
                    chosen = Some(list);
                } else if let Some(list) = map.get(&key) {
                    chosen = Some(list);
                } else {
                    let mut best_score = 0usize;
                    for (k, list) in map {
                        let kv = parse_props(k);
                        if kv.iter().all(|(pk, pv)| props.get(pk).map_or(false, |a| a == pv)) && kv.len() >= best_score {
                            best_score = kv.len();
                            chosen = Some(list);
                        }
                    }
                }
                if let Some(list) = chosen {
                    if let Some(first) = list.first() {
                        variants.push(first.clone());
                    }
                }
            }
            for part in &sj.multipart {
                if part.when.as_ref().map_or(true, |w| match_when(w, &props)) {
                    if let Some(first) = part.variants.first() {
                        variants.push(first.clone());
                    }
                }
            }
        }

        let mut quads = Vec::new();
        for variant in &variants {
            let model_id = normalize_model_id(&variant.model);
            let resolved = self.resolve_model(&model_id, 0);
            let fallback = missing_cube_elements();
            // Missing models fall back to a missingno cube; existing models with no elements
            // (block entities like chests, fluids rendered procedurally) intentionally draw nothing.
            let elements: &[Element] = if resolved.missing { &fallback } else { &resolved.elements };
            for element in elements.iter() {
                for face in &element.faces {
                    let texture = resolve_final(&face.texture, &resolved.textures, 0);
                    let from = [element.from[0] / 16.0, element.from[1] / 16.0, element.from[2] / 16.0];
                    let to = [element.to[0] / 16.0, element.to[1] / 16.0, element.to[2] / 16.0];
                    let mut verts = face.dir.vertices(from, to);
                    let mut normal = face.dir.normal();
                    if let Some(rot) = &element.rotation {
                        for v in &mut verts {
                            let d = [v[0] - rot.origin[0], v[1] - rot.origin[1], v[2] - rot.origin[2]];
                            let t = rotate_vec(d, rot.axis, rot.angle);
                            *v = [t[0] + rot.origin[0], t[1] + rot.origin[1], t[2] + rot.origin[2]];
                        }
                        normal = rotate_vec(normal, rot.axis, rot.angle);
                    }
                    let uv_rect = face.uv.unwrap_or_else(|| face.dir.default_uv(element.from, element.to));
                    let (min_u, max_u) = (uv_rect[0].min(uv_rect[2]) / 16.0, uv_rect[0].max(uv_rect[2]) / 16.0);
                    let (min_v, max_v) = (uv_rect[1].min(uv_rect[3]) / 16.0, uv_rect[1].max(uv_rect[3]) / 16.0);
                    let shift = face.rotation as usize;
                    let mut uvs = [[0.0f32; 2]; 4];
                    for i in 0..4 {
                        let idx = (i + shift) % 4;
                        let u = if idx == 0 || idx == 1 { min_u } else { max_u };
                        let v = if idx == 0 || idx == 3 { min_v } else { max_v };
                        uvs[i] = [u, v];
                    }
                    // Blockstate rotation: first X, then Y, then Z (Rz * Ry * Rx), about block center.
                    let mut cull_dir = face.cull.map(|d| d.vec());
                    for &(axis, deg) in &[(0u8, variant.x), (1u8, variant.y), (2u8, variant.z)] {
                        let deg = deg.rem_euclid(360) as f32;
                        if deg == 0.0 {
                            continue;
                        }
                        for v in &mut verts {
                            *v = rotate_about_center(*v, axis, deg);
                        }
                        normal = rotate_vec(normal, axis, deg);
                        if let Some(cd) = &mut cull_dir {
                            *cd = rotate_int_dir(*cd, axis, deg);
                        }
                    }
                    quads.push(Quad {
                        positions: verts,
                        uvs,
                        normal,
                        texture,
                        cull: cull_dir,
                        tint: face.tint,
                    });
                }
            }
        }

        // Fluids are rendered procedurally in 26.4 (their JSON models carry no elements),
        // so always replace whatever was baked with our own fluid cube.
        let path = block_name.strip_prefix("minecraft:").unwrap_or(&block_name);
        if let Some(fluid) = fluid_quads(path) {
            quads = fluid;
        }

        let translucent = block_name.contains("water")
            || block_name.contains("portal")
            || block_name.contains("slime")
            || block_name.contains("honey")
            || block_name == "minecraft:ice";
        let full_cube = is_full_cube(&quads);
        let transparent = is_transparent_name(&block_name);
        let occluder = full_cube && !transparent;
        let g = Rc::new(StateGeometry { quads, occluder, full_cube, translucent });
        self.geometry.insert(state_id, g.clone());
        g
    }
}

/// Fallback fluid cube for blocks whose model carries no elements (26.4 renders fluids procedurally).
fn fluid_quads(path: &str) -> Option<Vec<Quad>> {
    let (texture, tint) = if path == "water" || path.starts_with("water_") {
        ("minecraft:block/water_still", 2)
    } else if path == "lava" || path.starts_with("lava_") {
        ("minecraft:block/lava_still", -1)
    } else {
        return None;
    };
    let from = [0.0f32, 0.0, 0.0];
    let to = [16.0f32, 14.0, 16.0];
    let mut quads = Vec::new();
    for dir in [FaceDir::Down, FaceDir::Up, FaceDir::North, FaceDir::South, FaceDir::West, FaceDir::East] {
        let r = dir.default_uv(from, to);
        let (min_u, max_u) = (r[0].min(r[2]) / 16.0, r[0].max(r[2]) / 16.0);
        let (min_v, max_v) = (r[1].min(r[3]) / 16.0, r[1].max(r[3]) / 16.0);
        let mut uvs = [[0.0f32; 2]; 4];
        for i in 0..4 {
            let u = if i == 0 || i == 1 { min_u } else { max_u };
            let v = if i == 0 || i == 3 { min_v } else { max_v };
            uvs[i] = [u, v];
        }
        quads.push(Quad {
            positions: dir.vertices(from, to),
            uvs,
            normal: dir.normal(),
            texture: texture.to_string(),
            cull: Some(dir.vec()),
            tint,
        });
    }
    Some(quads)
}

fn is_transparent_name(name: &str) -> bool {
    const KEYS: [&str; 14] = [
        "glass", "water", "lava", "ice", "leaves", "slime", "honey", "portal", "barrier", "light",
        "frogspawn", "bubble", "air", "structure_void",
    ];
    KEYS.iter().any(|k| name.contains(k))
}

/// True if the quads contain full 1x1 cull faces on all six sides.
fn is_full_cube(quads: &[Quad]) -> bool {
    let mut dirs = [false; 6];
    for q in quads {
        let Some(cull) = q.cull else { continue };
        let idx = match cull {
            [0, -1, 0] => 0,
            [0, 1, 0] => 1,
            [0, 0, -1] => 2,
            [0, 0, 1] => 3,
            [-1, 0, 0] => 4,
            [1, 0, 0] => 5,
            _ => continue,
        };
        let axis = if cull[0] != 0 { 0 } else if cull[1] != 0 { 1 } else { 2 };
        let (a, b) = match axis {
            0 => (1, 2),
            1 => (0, 2),
            _ => (0, 1),
        };
        let mut min_a = f32::INFINITY;
        let mut min_b = f32::INFINITY;
        let mut max_a = f32::NEG_INFINITY;
        let mut max_b = f32::NEG_INFINITY;
        for p in &q.positions {
            min_a = min_a.min(p[a]);
            max_a = max_a.max(p[a]);
            min_b = min_b.min(p[b]);
            max_b = max_b.max(p[b]);
        }
        if (min_a - 0.0).abs() < 0.001 && (max_a - 1.0).abs() < 0.001 && (min_b - 0.0).abs() < 0.001 && (max_b - 1.0).abs() < 0.001 {
            dirs[idx] = true;
        }
    }
    dirs.iter().all(|d| *d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn face_uv_corners_follow_quadrant_shift() {
        let from = [0.0, 0.0, 0.0];
        let to = [16.0, 16.0, 16.0];
        let uv = FaceDir::South.default_uv(from, to);
        assert_eq!(uv, [0.0, 0.0, 16.0, 16.0]);
        let verts = FaceDir::East.vertices([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
        assert_eq!(verts[0], [1.0, 1.0, 1.0]);
    }
}
