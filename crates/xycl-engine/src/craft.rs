//! 单机合成配方：从客户端 jar 内原版数据包读取 crafting_shaped / crafting_shapeless 配方与物品标签。
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

/// 配方原料：物品、物品标签或候选数组。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ingredient {
    Item(String),
    Tag(String),
    Any(Vec<Ingredient>),
}

impl Ingredient {
    fn matches(&self, item: &str, tags: &HashMap<String, HashSet<String>>) -> bool {
        match self {
            Ingredient::Item(id) => id == item,
            Ingredient::Tag(name) => tags.get(name).map_or(false, |set| set.contains(item)),
            Ingredient::Any(list) => list.iter().any(|i| i.matches(item, tags)),
        }
    }
}

#[derive(Clone, Debug)]
struct ShapedRecipe {
    width: usize,
    height: usize,
    /// 行优先；None 表示该格必须为空。
    pattern: Vec<Vec<Option<Ingredient>>>,
    result: String,
    count: i32,
}

#[derive(Clone, Debug)]
struct ShapelessRecipe {
    ingredients: Vec<Ingredient>,
    result: String,
    count: i32,
}

/// 已加载的合成配方集合。
#[derive(Default)]
pub struct Recipes {
    shaped: Vec<ShapedRecipe>,
    shapeless: Vec<ShapelessRecipe>,
    tags: HashMap<String, HashSet<String>>,
}

impl Recipes {
    pub fn shaped_count(&self) -> usize { self.shaped.len() }
    pub fn shapeless_count(&self) -> usize { self.shapeless.len() }

    /// 在工作台网格（行优先，`width * height` 个格）中匹配第一个配方，返回 (物品 id, 数量)。
    pub fn match_grid(&self, grid: &[Option<String>], width: usize, height: usize) -> Option<(String, i32)> {
        if grid.len() != width * height { return None; }
        for r in &self.shaped {
            if self.match_shaped(r, grid, width, height) {
                return Some((r.result.clone(), r.count));
            }
        }
        let items: Vec<&str> = grid.iter().filter_map(|c| c.as_deref()).collect();
        for r in &self.shapeless {
            if items.len() == r.ingredients.len() && self.match_shapeless(&r.ingredients, &items) {
                return Some((r.result.clone(), r.count));
            }
        }
        None
    }

    fn match_shaped(&self, r: &ShapedRecipe, grid: &[Option<String>], width: usize, height: usize) -> bool {
        if r.width == 0 || r.height == 0 || r.width > width || r.height > height { return false; }
        for oy in 0..=(height - r.height) {
            for ox in 0..=(width - r.width) {
                for mirrored in [false, true] {
                    let mut ok = true;
                    for gy in 0..height {
                        for gx in 0..width {
                            let cell = grid[gy * width + gx].as_deref();
                            let inside = gx >= ox && gx < ox + r.width && gy >= oy && gy < oy + r.height;
                            if inside {
                                let px = if mirrored { r.width - 1 - (gx - ox) } else { gx - ox };
                                let ing = &r.pattern[gy - oy][px];
                                match (ing, cell) {
                                    (Some(i), Some(item)) => if !i.matches(item, &self.tags) { ok = false; },
                                    (Some(_), None) => ok = false,
                                    (None, Some(_)) => ok = false,
                                    (None, None) => {}
                                }
                            } else if cell.is_some() {
                                ok = false;
                            }
                            if !ok { break; }
                        }
                        if !ok { break; }
                    }
                    if ok { return true; }
                }
            }
        }
        false
    }

    fn match_shapeless(&self, ingredients: &[Ingredient], items: &[&str]) -> bool {
        let mut used = vec![false; ingredients.len()];
        fn rec(i: usize, ingredients: &[Ingredient], items: &[&str], used: &mut [bool], tags: &HashMap<String, HashSet<String>>) -> bool {
            if i == items.len() { return true; }
            for j in 0..ingredients.len() {
                if !used[j] && ingredients[j].matches(items[i], tags) {
                    used[j] = true;
                    if rec(i + 1, ingredients, items, used, tags) { return true; }
                    used[j] = false;
                }
            }
            false
        }
        rec(0, ingredients, items, &mut used, &self.tags)
    }

    /// 从 `(文件名, JSON 文本)` 列表构建：配方路径需以 `data/` 开头，标签路径需包含 `/tags/item/`。
    pub fn from_json(recipes: &[(String, String)], tags: &[(String, String)]) -> Recipes {
        let item_tags = parse_tags(tags);
        let mut shaped = Vec::new();
        let mut shapeless = Vec::new();
        for (_, text) in recipes {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { continue };
            let kind = v.get("type").and_then(|t| t.as_str()).unwrap_or("").rsplit(':').next().unwrap_or("");
            match kind {
                "crafting_shaped" => { if let Some(r) = parse_shaped(&v) { shaped.push(r); } }
                "crafting_shapeless" => { if let Some(r) = parse_shapeless(&v) { shapeless.push(r); } }
                _ => {}
            }
        }
        Recipes { shaped, shapeless, tags: item_tags }
    }
}

fn parse_result(v: &serde_json::Value) -> Option<(String, i32)> {
    let r = v.get("result")?;
    let id = r.get("id").or_else(|| r.get("item"))?.as_str()?.to_string();
    let count = r.get("count").and_then(|c| c.as_i64()).unwrap_or(1);
    if count <= 0 { return None; }
    Some((id, count as i32))
}

fn ingredient_from_value(v: &serde_json::Value) -> Option<Ingredient> {
    match v {
        serde_json::Value::String(s) => Some(if let Some(tag) = s.strip_prefix('#') {
            Ingredient::Tag(tag.to_string())
        } else {
            Ingredient::Item(s.clone())
        }),
        serde_json::Value::Array(list) => {
            let items: Vec<Ingredient> = list.iter().filter_map(ingredient_from_value).collect();
            if items.is_empty() { None } else { Some(Ingredient::Any(items)) }
        }
        serde_json::Value::Object(map) => {
            if let Some(tag) = map.get("tag").and_then(|t| t.as_str()) {
                Some(Ingredient::Tag(tag.strip_prefix('#').unwrap_or(tag).to_string()))
            } else {
                map.get("item").and_then(|t| t.as_str()).map(|s| Ingredient::Item(s.to_string()))
            }
        }
        _ => None,
    }
}

fn parse_shaped(v: &serde_json::Value) -> Option<ShapedRecipe> {
    let (result, count) = parse_result(v)?;
    let key = v.get("key")?.as_object()?;
    let rows: Vec<&str> = v.get("pattern")?.as_array()?.iter().filter_map(|r| r.as_str()).collect();
    let height = rows.len();
    if height == 0 { return None; }
    let width = rows.iter().map(|r| r.chars().count()).max()?;
    if width == 0 || width > 3 || height > 3 { return None; }
    let mut pattern = vec![vec![None; width]; height];
    for (y, row) in rows.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            if ch == ' ' { continue; }
            let ing = key.get(&ch.to_string()).and_then(ingredient_from_value)?;
            pattern[y][x] = Some(ing);
        }
    }
    Some(ShapedRecipe { width, height, pattern, result, count })
}

fn parse_shapeless(v: &serde_json::Value) -> Option<ShapelessRecipe> {
    let (result, count) = parse_result(v)?;
    let list = v.get("ingredients")?.as_array()?;
    if list.is_empty() || list.len() > 9 { return None; }
    let ingredients: Vec<Ingredient> = list.iter().map(ingredient_from_value).collect::<Option<Vec<_>>>()?;
    Some(ShapelessRecipe { ingredients, result, count })
}

enum RawTagEntry {
    Item(String),
    Tag(String),
    Remove(String),
}

/// 解析 `data/<ns>/tags/item/<path>.json`，支持 `#` 标签引用与 `remove`，循环展开至不动点。
fn parse_tags(tags: &[(String, String)]) -> HashMap<String, HashSet<String>> {
    let mut raw: HashMap<String, Vec<RawTagEntry>> = HashMap::new();
    for (path, text) in tags {
        let Some(rest) = path.strip_prefix("data/").and_then(|s| s.strip_suffix(".json")) else { continue };
        let mut parts = rest.split('/');
        let (Some(ns), Some("tags"), Some("item"), Some(name)) = (parts.next(), parts.next(), parts.next(), parts.next()) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { continue };
        let mut entries = Vec::new();
        for value in v.get("values").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
            let id = match value {
                serde_json::Value::String(s) => Some(s.as_str()),
                serde_json::Value::Object(m) => m.get("id").and_then(|i| i.as_str()),
                _ => None,
            };
            if let Some(id) = id {
                if let Some(tag) = id.strip_prefix('#') { entries.push(RawTagEntry::Tag(tag.to_string())); }
                else { entries.push(RawTagEntry::Item(id.to_string())); }
            }
        }
        for value in v.get("remove").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
            let id = match value {
                serde_json::Value::String(s) => Some(s.as_str()),
                serde_json::Value::Object(m) => m.get("id").and_then(|i| i.as_str()),
                _ => None,
            };
            if let Some(id) = id { entries.push(RawTagEntry::Remove(id.to_string())); }
        }
        raw.insert(format!("{ns}:{name}"), entries);
    }
    let mut resolved: HashMap<String, HashSet<String>> = HashMap::new();
    for _ in 0..64 {
        let mut updates: Vec<(String, HashSet<String>)> = Vec::new();
        for (key, entries) in &raw {
            let old = resolved.get(key).cloned().unwrap_or_default();
            let mut next = old.clone();
            for e in entries {
                match e {
                    RawTagEntry::Item(id) => { next.insert(id.clone()); }
                    RawTagEntry::Tag(t) => { if let Some(other) = resolved.get(t) { next.extend(other.iter().cloned()); } }
                    RawTagEntry::Remove(id) => {
                        if let Some(t) = id.strip_prefix('#') {
                            if let Some(other) = resolved.get(t) { next.retain(|i| !other.contains(i)); }
                            next.remove(id);
                        } else { next.remove(id); }
                    }
                }
            }
            if next != old { updates.push((key.clone(), next)); }
        }
        if updates.is_empty() { break; }
        for (k, v) in updates { resolved.insert(k, v); }
    }
    resolved
}

/// 从客户端 jar 读取原版合成配方与物品标签。
pub fn load_from_jar(path: &Path) -> Result<Recipes, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("打开客户端 jar 失败: {e}"))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("读取客户端 jar 失败: {e}"))?;
    let mut recipes: Vec<(String, String)> = Vec::new();
    let mut tags: Vec<(String, String)> = Vec::new();
    for i in 0..zip.len() {
        let Ok(mut entry) = zip.by_index(i) else { continue };
        let name = entry.name().to_string();
        let is_recipe = name.starts_with("data/minecraft/recipe/") && name.ends_with(".json");
        let is_tag = name.starts_with("data/minecraft/tags/item/") && name.ends_with(".json");
        if !is_recipe && !is_tag { continue; }
        let mut text = String::new();
        if entry.read_to_string(&mut text).is_ok() {
            if is_recipe { recipes.push((name, text)); } else { tags.push((name, text)); }
        }
    }
    Ok(Recipes::from_json(&recipes, &tags))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiny() -> Recipes {
        let recipes = vec![
            ("data/minecraft/recipe/stick.json".to_string(), r##"{"type":"minecraft:crafting_shaped","key":{"#":"#minecraft:planks"},"pattern":["#","#"],"result":{"count":4,"id":"minecraft:stick"}}"##.to_string()),
            ("data/minecraft/recipe/oak_planks.json".to_string(), r##"{"type":"minecraft:crafting_shapeless","ingredients":["#minecraft:oak_logs"],"result":{"count":4,"id":"minecraft:oak_planks"}}"##.to_string()),
            ("data/minecraft/recipe/torch.json".to_string(), r##"{"type":"minecraft:crafting_shaped","key":{"X":["minecraft:coal","minecraft:charcoal"],"#":"minecraft:stick"},"pattern":["X","#"],"result":{"count":4,"id":"minecraft:torch"}}"##.to_string()),
        ];
        let tags = vec![
            ("data/minecraft/tags/item/planks.json".to_string(), r##"{"values":["minecraft:oak_planks","#minecraft:wood_planks"]}"##.to_string()),
            ("data/minecraft/tags/item/wood_planks.json".to_string(), r##"{"values":["minecraft:birch_planks"]}"##.to_string()),
            ("data/minecraft/tags/item/oak_logs.json".to_string(), r##"{"values":["minecraft:oak_log","minecraft:oak_wood"]}"##.to_string()),
        ];
        Recipes::from_json(&recipes, &tags)
    }

    fn grid(w: usize, cells: &[Option<&str>]) -> Vec<Option<String>> {
        assert_eq!(cells.len(), w * w);
        cells.iter().map(|c| c.map(|s| s.to_string())).collect()
    }

    #[test]
    fn shaped_matches_offsets_tags_and_mirror() {
        let r = tiny();
        // 两根竖直木板（标签解析覆盖 #minecraft:planks -> #minecraft:wood_planks -> birch_planks）
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:oak_planks"), None, Some("minecraft:oak_planks"), None]), 2, 2).unwrap(), ("minecraft:stick".to_string(), 4));
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:birch_planks"), None, Some("minecraft:birch_planks"), None]), 2, 2).unwrap(), ("minecraft:stick".to_string(), 4));
        // 偏移到右侧列
        assert_eq!(r.match_grid(&grid(2, &[None, Some("minecraft:oak_planks"), None, Some("minecraft:oak_planks")]), 2, 2).unwrap().0, "minecraft:stick");
        // 单根木板不能合成木棍
        assert!(r.match_grid(&grid(2, &[Some("minecraft:oak_planks"), None, None, None]), 2, 2).is_none());
        // 水平镜像：["##","# "] 镜像后匹配 ["##"," #"]
        let mirror = Recipes::from_json(&[("m.json".to_string(), r###"{"type":"minecraft:crafting_shaped","key":{"#":"minecraft:oak_planks"},"pattern":["##","# "],"result":{"id":"minecraft:oak_sign"}}"###.to_string())], &[]);
        assert!(mirror.match_grid(&grid(2, &[Some("minecraft:oak_planks"), Some("minecraft:oak_planks"), Some("minecraft:oak_planks"), None]), 2, 2).is_some());
        assert_eq!(mirror.match_grid(&grid(2, &[Some("minecraft:oak_planks"), Some("minecraft:oak_planks"), None, Some("minecraft:oak_planks")]), 2, 2).map(|r| r.0), Some("minecraft:oak_sign".to_string()));
    }

    #[test]
    fn shapeless_is_order_independent() {
        let recipes = vec![("r.json".to_string(), r##"{"type":"minecraft:crafting_shapeless","ingredients":["minecraft:coal","minecraft:stick"],"result":{"id":"minecraft:torch"}}"##.to_string())];
        let r = Recipes::from_json(&recipes, &[]);
        assert_eq!(r.match_grid(&[Some("minecraft:stick".into()), Some("minecraft:coal".into())], 2, 1), Some(("minecraft:torch".to_string(), 1)));
        assert_eq!(r.match_grid(&[Some("minecraft:stick".into()), None], 2, 1), None);
    }

    #[test]
    fn empty_grid_matches_nothing() {
        let r = tiny();
        assert!(r.match_grid(&grid(2, &[None, None, None, None]), 2, 2).is_none());
        assert!(r.match_grid(&[], 0, 0).is_none());
    }

    #[test]
    fn real_jar_recipes_match_common_crafts() {
        let path = Path::new("D:/启动器工作区/minecraft-26.4/client.jar");
        if !path.is_file() { return; }
        let r = load_from_jar(path).expect("load jar");
        assert!(r.shaped_count() > 800, "shaped={}", r.shaped_count());
        assert!(r.shapeless_count() > 300, "shapeless={}", r.shapeless_count());
        let planks = |g: Vec<Option<String>>| r.match_grid(&g, 2, 2);
        assert_eq!(planks(grid(2, &[Some("minecraft:oak_log"), None, None, None])), Some(("minecraft:oak_planks".to_string(), 4)));
        assert_eq!(planks(grid(2, &[Some("minecraft:oak_planks"), None, Some("minecraft:oak_planks"), None])), Some(("minecraft:stick".to_string(), 4)));
        assert_eq!(planks(grid(2, &[Some("minecraft:oak_planks"); 4])), Some(("minecraft:crafting_table".to_string(), 1)));
        assert_eq!(planks(grid(2, &[Some("minecraft:coal"), None, Some("minecraft:stick"), None])), Some(("minecraft:torch".to_string(), 4)));
    }
}
