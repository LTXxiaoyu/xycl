//! 单机配方：从客户端 jar 内原版数据包读取合成、烧炼、切石与锻造台配方及物品标签。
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
    /// 配方书分类：0 建筑、1 红石、2 装备、3 杂项。
    category: u8,
}

#[derive(Clone, Debug)]
struct ShapelessRecipe {
    ingredients: Vec<Ingredient>,
    result: String,
    count: i32,
    category: u8,
}

/// 烹饪站种类：决定可用的烧炼配方（数据包中的 smelting / blasting / smoking）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CookingStation {
    Furnace,
    BlastFurnace,
    Smoker,
    Campfire,
}

/// 烧炼配方（熔炉、高炉或烟熏炉）。
#[derive(Clone, Debug)]
pub struct SmeltingRecipe {
    pub ingredient: Ingredient,
    pub result: String,
    pub count: i32,
    pub cooking_time: i32,
    pub experience: f32,
    pub station: CookingStation,
}

/// 切石机配方：单一原料与结果。
#[derive(Clone, Debug)]
pub struct StonecuttingRecipe {
    pub ingredient: Ingredient,
    pub result: String,
    pub count: i32,
}

/// 锻造台变换配方（模板、基底、 addition 三件原料与结果）。
#[derive(Clone, Debug)]
pub struct SmithingRecipe {
    pub template: Ingredient,
    pub base: Ingredient,
    pub addition: Ingredient,
    pub result: String,
    pub count: i32,
}

#[derive(Clone, Debug)]
pub struct SmithingTrimRecipe {
    pub template: Ingredient,
    pub base: Ingredient,
    pub addition: Ingredient,
    pub pattern: String,
}

/// 染色变换配方（crafting_transmute）：一个输入物品加一个材料变成另一个物品（如染色潜影盒/收纳袋）。
#[derive(Clone, Debug)]
pub struct TransmuteRecipe {
    pub input: Ingredient,
    pub material: Ingredient,
    pub result: String,
    pub count: i32,
}

/// 皮革护甲染色配方（crafting_dye）：一个目标物品加任意数量染料。
#[derive(Clone, Debug)]
pub struct DyeRecipe {
    pub target: Ingredient,
    pub dye: Ingredient,
    pub result: String,
    pub count: i32,
}

/// 药水箭灌注配方（crafting_imbue）：3x3 中心为药水，其余八格为材料。
#[derive(Clone, Debug)]
pub struct ImbueRecipe {
    pub source: Ingredient,
    pub material: Ingredient,
    pub result: String,
    pub count: i32,
}

/// 装饰陶罐配方（crafting_decorated_pot）：十字四格，上/左/右/下分别是 back/left/right/front。
#[derive(Clone, Debug)]
pub struct DecoratedPotRecipe {
    pub back: Ingredient,
    pub left: Ingredient,
    pub right: Ingredient,
    pub front: Ingredient,
    pub result: String,
    pub count: i32,
}

#[derive(Clone, Debug)]
pub struct FireworkRocketRecipe {
    pub shell: Ingredient,
    pub fuel: Ingredient,
    pub star: Ingredient,
    pub result: String,
    pub count: i32,
}

#[derive(Clone, Debug)]
pub struct FireworkStarRecipe {
    pub shapes: Vec<(i32, Ingredient)>,
    pub trail: Ingredient,
    pub twinkle: Ingredient,
    pub fuel: Ingredient,
    pub dye: Ingredient,
    pub result: String,
    pub count: i32,
}

#[derive(Clone, Debug)]
pub struct FireworkStarFadeRecipe {
    pub target: Ingredient,
    pub dye: Ingredient,
    pub result: String,
    pub count: i32,
}

/// 酿造台配方：输入药水 + 原料 → 输出药水。
#[derive(Clone, Debug)]
pub struct BrewingRecipe {
    pub input: String,
    pub input_potion: Option<String>,
    pub reagent: String,
    pub output: String,
    pub output_potion: Option<String>,
}

/// 配方书条目：只暴露放置到合成网格所需的形状与原料。
#[derive(Clone, Debug)]
pub struct BookRecipe {
    pub id: i32,
    /// `shaped` 或 `shapeless`。
    pub kind: &'static str,
    /// 有序配方的宽高；无序配方为 0。
    pub width: i32,
    pub height: i32,
    pub result: String,
    pub count: i32,
    /// 配方书分类：0 建筑、1 红石、2 装备、3 杂项。
    pub category: u8,
    /// 有序配方按 `width * height` 行优先；无序配方为原料列表（逐个占用格子）。
    pub cells: Vec<Option<Ingredient>>,
}

/// 已加载的合成/熔炼配方集合。
#[derive(Default)]
pub struct Recipes {
    shaped: Vec<ShapedRecipe>,
    shapeless: Vec<ShapelessRecipe>,
    smelting: Vec<SmeltingRecipe>,
    stonecutting: Vec<StonecuttingRecipe>,
    smithing: Vec<SmithingRecipe>,
    smithing_trim: Vec<SmithingTrimRecipe>,
    transmute: Vec<TransmuteRecipe>,
    dye: Vec<DyeRecipe>,
    imbue: Vec<ImbueRecipe>,
    decorated_pot: Vec<DecoratedPotRecipe>,
    firework_rocket: Vec<FireworkRocketRecipe>,
    firework_star: Vec<FireworkStarRecipe>,
    firework_star_fade: Vec<FireworkStarFadeRecipe>,
    brewing: Vec<BrewingRecipe>,
    tags: HashMap<String, HashSet<String>>,
}

impl Recipes {
    pub fn shaped_count(&self) -> usize { self.shaped.len() }
    pub fn shapeless_count(&self) -> usize { self.shapeless.len() }
    pub fn smelting_count(&self) -> usize { self.smelting.len() }
    pub fn stonecutting_count(&self) -> usize { self.stonecutting.len() }
    pub fn smithing_count(&self) -> usize { self.smithing.len() }
    pub fn smithing_trim_count(&self) -> usize { self.smithing_trim.len() }
    pub fn transmute_count(&self) -> usize { self.transmute.len() }
    pub fn dye_count(&self) -> usize { self.dye.len() }
    pub fn imbue_count(&self) -> usize { self.imbue.len() }
    pub fn brewing_count(&self) -> usize { self.brewing.len() }
    pub fn decorated_pot_count(&self) -> usize { self.decorated_pot.len() }
    pub fn firework_rocket_count(&self) -> usize { self.firework_rocket.len() }
    pub fn firework_star_count(&self) -> usize { self.firework_star.len() }
    pub fn firework_star_fade_count(&self) -> usize { self.firework_star_fade.len() }
    pub fn firework_rocket_recipes(&self) -> &[FireworkRocketRecipe] { &self.firework_rocket }
    pub fn firework_star_recipes(&self) -> &[FireworkStarRecipe] { &self.firework_star }
    pub fn firework_star_fade_recipes(&self) -> &[FireworkStarFadeRecipe] { &self.firework_star_fade }

    /// Whether `item` is used as the reagent of at least one brewing recipe.
    pub fn is_brewing_reagent(&self, item: &str) -> bool {
        self.brewing.iter().any(|r| r.reagent == item)
    }

    /// Match a brewing recipe for a potion item (with optional potion component) and reagent.
    /// Returns (result item id, result potion id).
    pub fn brew(&self, input: &str, input_potion: Option<&str>, reagent: &str) -> Option<(String, Option<String>)> {
        self.brewing.iter().find(|r| {
            r.input == input && r.reagent == reagent && match (r.input_potion.as_deref(), input_potion) {
                (None, None) => true,
                (Some(a), Some(b)) => a == b,
                _ => false,
            }
        }).map(|r| (r.output.clone(), r.output_potion.clone()))
    }

    /// 判断一个原料是否匹配物品（含标签与候选数组）。
    pub fn ingredient_matches(&self, ingredient: &Ingredient, item: &str) -> bool {
        ingredient.matches(item, &self.tags)
    }

    /// 列出能在 `grid_size x grid_size` 网格中摆放的合成配方（按加载顺序，id 即下标）。
    pub fn book_recipes(&self, grid_size: usize) -> Vec<BookRecipe> {
        let mut out = Vec::new();
        for r in &self.shaped {
            if r.width == 0 || r.height == 0 || r.width > grid_size || r.height > grid_size { continue; }
            out.push(BookRecipe {
                id: out.len() as i32,
                kind: "shaped",
                width: r.width as i32,
                height: r.height as i32,
                result: r.result.clone(),
                count: r.count,
                category: r.category,
                cells: r.pattern.iter().flat_map(|row| row.iter().cloned()).collect(),
            });
        }
        for r in &self.shapeless {
            if r.ingredients.is_empty() || r.ingredients.len() > grid_size * grid_size { continue; }
            out.push(BookRecipe {
                id: out.len() as i32,
                kind: "shapeless",
                width: 0,
                height: 0,
                result: r.result.clone(),
                count: r.count,
                category: r.category,
                cells: r.ingredients.iter().cloned().map(Some).collect(),
            });
        }
        out
    }

    /// 按输入物品寻找第一条匹配的熔炼配方。
    pub fn smelt(&self, item: &str) -> Option<&SmeltingRecipe> {
        self.smelt_at(item, CookingStation::Furnace)
    }

    /// 按输入物品和烹饪站种类寻找第一条匹配的烧炼配方。
    pub fn smelt_at(&self, item: &str, station: CookingStation) -> Option<&SmeltingRecipe> {
        self.smelting.iter().find(|r| r.station == station && r.ingredient.matches(item, &self.tags))
    }

    /// 按输入物品返回全部切石机配方（保持数据包加载顺序），每项为 (结果物品, 数量)。
    pub fn stonecut(&self, item: &str) -> Vec<(String, i32)> {
        self.stonecutting
            .iter()
            .filter(|r| r.ingredient.matches(item, &self.tags))
            .map(|r| (r.result.clone(), r.count))
            .collect()
    }

    /// 按模板/基底/addition 匹配第一条锻造台变换配方（三者都需非空）。
    pub fn smith(&self, template: Option<&str>, base: Option<&str>, addition: Option<&str>) -> Option<(String, i32)> {
        let (template, base, addition) = (template?, base?, addition?);
        self.smithing.iter().find(|r| {
            r.template.matches(template, &self.tags)
                && r.base.matches(base, &self.tags)
                && r.addition.matches(addition, &self.tags)
        }).map(|r| (r.result.clone(), r.count))
    }

    pub fn smith_trim(&self, template: Option<&str>, base: Option<&str>, addition: Option<&str>, existing: Option<(&str, &str)>) -> Option<(String, String)> {
        let (template, base, addition) = (template?, base?, addition?);
        let material = trim_material_item(addition)?;
        let r = self.smithing_trim.iter().find(|r| {
            r.template.matches(template, &self.tags)
                && r.base.matches(base, &self.tags)
                && r.addition.matches(addition, &self.tags)
        })?;
        if existing == Some((material, r.pattern.as_str())) {
            return None;
        }
        Some((material.to_string(), r.pattern.clone()))
    }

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
        // 特殊配方（26.4）：药水箭灌注（3x3 满格，中心药水）、染色变换（1 输入 + 1 材料）、皮革护甲染色（1 目标 + 任意染料）。
        if width == 3 && height == 3 && items.len() == 9 {
            for r in &self.imbue {
                if r.source.matches(items[4], &self.tags)
                    && items.iter().enumerate().all(|(i, item)| i == 4 || r.material.matches(item, &self.tags))
                {
                    return Some((r.result.clone(), r.count));
                }
            }
        }
        if items.len() == 2 {
            for r in &self.transmute {
                let input_item = if r.input.matches(items[0], &self.tags) && r.material.matches(items[1], &self.tags) {
                    items[0]
                } else if r.input.matches(items[1], &self.tags) && r.material.matches(items[0], &self.tags) {
                    items[1]
                } else { continue };
                // 结果与输入同物品时原版视为无可变化（如白潜影盒+白染料），不合成。
                if r.result != input_item {
                    return Some((r.result.clone(), r.count));
                }
            }
        }
        if items.len() >= 2 {
            for r in &self.dye {
                for (i, target) in items.iter().enumerate() {
                    if !r.target.matches(target, &self.tags) { continue; }
                    let others_ok = items.iter().enumerate().all(|(j, item)| j == i || r.dye.matches(item, &self.tags));
                    if others_ok {
                        return Some((r.result.clone(), r.count));
                    }
                }
            }
        }
        for r in &self.decorated_pot {
            if self.decorated_pot_decorations_for(r, grid, width, height).is_some() {
                return Some((r.result.clone(), r.count));
            }
        }
        for r in &self.firework_rocket {
            if items.len() < 2 { break; }
            let mut has_shell = false;
            let mut fuel = 0;
            let mut ok = true;
            for item in &items {
                if r.shell.matches(item, &self.tags) {
                    if has_shell { ok = false; break; }
                    has_shell = true;
                } else if r.fuel.matches(item, &self.tags) {
                    fuel += 1;
                    if fuel > 3 { ok = false; break; }
                } else if !r.star.matches(item, &self.tags) {
                    ok = false;
                    break;
                }
            }
            if ok && has_shell && fuel >= 1 {
                return Some((r.result.clone(), r.count));
            }
        }
        if items.len() >= 2 {
            for r in &self.firework_star {
                let mut has_fuel = false;
                let mut has_dye = false;
                let mut has_shape = false;
                let mut has_trail = false;
                let mut has_twinkle = false;
                let mut ok = true;
                for item in &items {
                    if r.twinkle.matches(item, &self.tags) {
                        if has_twinkle { ok = false; break; }
                        has_twinkle = true;
                    } else if r.trail.matches(item, &self.tags) {
                        if has_trail { ok = false; break; }
                        has_trail = true;
                    } else if r.fuel.matches(item, &self.tags) {
                        if has_fuel { ok = false; break; }
                        has_fuel = true;
                    } else if r.dye.matches(item, &self.tags) && firework_dye_tint(item).is_some() {
                        has_dye = true;
                    } else if r.shapes.iter().any(|(_, ing)| ing.matches(item, &self.tags)) {
                        if has_shape { ok = false; break; }
                        has_shape = true;
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok && has_fuel && has_dye {
                    return Some((r.result.clone(), r.count));
                }
            }
            for r in &self.firework_star_fade {
                let mut has_target = false;
                let mut has_dye = false;
                let mut ok = true;
                for item in &items {
                    if r.dye.matches(item, &self.tags) && firework_dye_tint(item).is_some() {
                        has_dye = true;
                    } else if r.target.matches(item, &self.tags) {
                        if has_target { ok = false; break; }
                        has_target = true;
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok && has_target && has_dye {
                    return Some((r.result.clone(), r.count));
                }
            }
        }
        None
    }

    fn decorated_pot_decorations_for(&self, r: &DecoratedPotRecipe, grid: &[Option<String>], width: usize, height: usize) -> Option<[Option<String>; 4]> {
        if width != 3 || height != 3 || grid.len() != 9 { return None; }
        // 十字四格：行优先 0..8 的上中、中左、中右、下中 = back、left、right、front。
        let indices = [1usize, 3, 5, 7];
        if (0..9).any(|i| !indices.contains(&i) && grid[i].is_some()) { return None; }
        let ingredients = [&r.back, &r.left, &r.right, &r.front];
        let mut decorations: [Option<String>; 4] = [None, None, None, None];
        for (k, ingredient) in ingredients.iter().enumerate() {
            let item = grid[indices[k]].as_deref()?;
            if !ingredient.matches(item, &self.tags) { return None; }
            decorations[k] = Some(item.to_string());
        }
        Some(decorations)
    }

    /// 3x3 工作台网格匹配装饰陶罐配方时返回 back/left/right/front 四个装饰物品 id。
    pub fn decorated_pot_decorations(&self, grid: &[Option<String>], width: usize, height: usize) -> Option<[Option<String>; 4]> {
        self.decorated_pot.iter().find_map(|r| self.decorated_pot_decorations_for(r, grid, width, height))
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
        let mut smelting = Vec::new();
        let mut stonecutting = Vec::new();
        let mut smithing = Vec::new();
        let mut smithing_trim = Vec::new();
        let mut transmute = Vec::new();
        let mut dye = Vec::new();
        let mut imbue = Vec::new();
        let mut decorated_pot = Vec::new();
        let mut firework_rocket = Vec::new();
        let mut firework_star = Vec::new();
        let mut firework_star_fade = Vec::new();
        let mut brewing = Vec::new();
        for (_, text) in recipes {
            let Ok(v) = serde_json::from_str::<serde_json::Value>(text) else { continue };
            let kind = v.get("type").and_then(|t| t.as_str()).unwrap_or("").rsplit(':').next().unwrap_or("");
            match kind {
                "crafting_shaped" => { if let Some(r) = parse_shaped(&v) { shaped.push(r); } }
                "crafting_shapeless" => { if let Some(r) = parse_shapeless(&v) { shapeless.push(r); } }
                "smelting" => { if let Some(r) = parse_smelting(&v, CookingStation::Furnace) { smelting.push(r); } }
                "blasting" => { if let Some(r) = parse_smelting(&v, CookingStation::BlastFurnace) { smelting.push(r); } }
                "smoking" => { if let Some(r) = parse_smelting(&v, CookingStation::Smoker) { smelting.push(r); } }
                "campfire_cooking" => { if let Some(r) = parse_smelting(&v, CookingStation::Campfire) { smelting.push(r); } }
                "stonecutting" => {
                    let Some(ingredient) = v.get("ingredient").and_then(ingredient_from_value) else { continue };
                    let Some((result, count)) = parse_result(&v) else { continue };
                    stonecutting.push(StonecuttingRecipe { ingredient, result, count });
                }
                "smithing_transform" => {
                    let (Some(template), Some(base), Some(addition)) = (
                        v.get("template").and_then(ingredient_from_value),
                        v.get("base").and_then(ingredient_from_value),
                        v.get("addition").and_then(ingredient_from_value),
                    ) else { continue };
                    let Some((result, count)) = parse_result(&v) else { continue };
                    smithing.push(SmithingRecipe { template, base, addition, result, count });
                }
                "smithing_trim" => {
                    let (Some(template), Some(base), Some(addition)) = (
                        v.get("template").and_then(ingredient_from_value),
                        v.get("base").and_then(ingredient_from_value),
                        v.get("addition").and_then(ingredient_from_value),
                    ) else { continue };
                    let Some(pattern) = v.get("pattern").and_then(|p| p.as_str()).map(|p| if p.contains(':') { p.to_string() } else { format!("minecraft:{p}") }) else { continue };
                    smithing_trim.push(SmithingTrimRecipe { template, base, addition, pattern });
                }
                "crafting_transmute" => {
                    // 带 add_material_count_to_result 的配方（地图复制）会按材料数增加结果数量并依赖地图组件，本地无法表示，跳过。
                    if v.get("add_material_count_to_result").and_then(|b| b.as_bool()).unwrap_or(false) { continue; }
                    let (Some(input), Some(material)) = (
                        v.get("input").and_then(ingredient_from_value),
                        v.get("material").and_then(ingredient_from_value),
                    ) else { continue };
                    let Some((result, count)) = parse_result(&v) else { continue };
                    transmute.push(TransmuteRecipe { input, material, result, count });
                }
                "crafting_dye" => {
                    let (Some(target), Some(dye_ing)) = (
                        v.get("target").and_then(ingredient_from_value),
                        v.get("dye").and_then(ingredient_from_value),
                    ) else { continue };
                    let Some((result, count)) = parse_result(&v) else { continue };
                    dye.push(DyeRecipe { target, dye: dye_ing, result, count });
                }
                "crafting_imbue" => {
                    let (Some(source), Some(material)) = (
                        v.get("source").and_then(ingredient_from_value),
                        v.get("material").and_then(ingredient_from_value),
                    ) else { continue };
                    let Some((result, count)) = parse_result(&v) else { continue };
                    imbue.push(ImbueRecipe { source, material, result, count });
                }
                "crafting_decorated_pot" => {
                    let (Some(back), Some(left), Some(right), Some(front)) = (
                        v.get("back").and_then(ingredient_from_value),
                        v.get("left").and_then(ingredient_from_value),
                        v.get("right").and_then(ingredient_from_value),
                        v.get("front").and_then(ingredient_from_value),
                    ) else { continue };
                    let Some((result, count)) = parse_result(&v) else { continue };
                    decorated_pot.push(DecoratedPotRecipe { back, left, right, front, result, count });
                }
                "crafting_special_firework_rocket" => {
                    let (Some(shell), Some(fuel), Some(star)) = (
                        v.get("shell").and_then(ingredient_from_value),
                        v.get("fuel").and_then(ingredient_from_value),
                        v.get("star").and_then(ingredient_from_value),
                    ) else { continue };
                    let Some((result, count)) = parse_result(&v) else { continue };
                    firework_rocket.push(FireworkRocketRecipe { shell, fuel, star, result, count });
                }
                "crafting_special_firework_star" => {
                    let (Some(trail), Some(twinkle), Some(fuel), Some(dye_ing)) = (
                        v.get("trail").and_then(ingredient_from_value),
                        v.get("twinkle").and_then(ingredient_from_value),
                        v.get("fuel").and_then(ingredient_from_value),
                        v.get("dye").and_then(ingredient_from_value),
                    ) else { continue };
                    let Some((result, count)) = parse_result(&v) else { continue };
                    let Some(shape_map) = v.get("shapes").and_then(|s| s.as_object()) else { continue };
                    let mut shapes = Vec::new();
                    for (name, value) in shape_map {
                        let Some(shape) = firework_shape_id(name) else { continue };
                        let Some(ing) = ingredient_from_value(value) else { continue };
                        shapes.push((shape, ing));
                    }
                    firework_star.push(FireworkStarRecipe { shapes, trail, twinkle, fuel, dye: dye_ing, result, count });
                }
                "crafting_special_firework_star_fade" => {
                    let (Some(target), Some(dye_ing)) = (
                        v.get("target").and_then(ingredient_from_value),
                        v.get("dye").and_then(ingredient_from_value),
                    ) else { continue };
                    let Some((result, count)) = parse_result(&v) else { continue };
                    firework_star_fade.push(FireworkStarFadeRecipe { target, dye: dye_ing, result, count });
                }
                "brewing" => { if let Some(r) = parse_brewing(&v) { brewing.push(r); } }
                _ => {}
            }
        }
        Recipes { shaped, shapeless, smelting, stonecutting, smithing, smithing_trim, transmute, dye, imbue, decorated_pot, firework_rocket, firework_star, firework_star_fade, brewing, tags: item_tags }
    }
}

pub fn trim_material_item(item: &str) -> Option<&'static str> {
    match item {
        "minecraft:quartz" => Some("minecraft:quartz"),
        "minecraft:iron_ingot" => Some("minecraft:iron"),
        "minecraft:netherite_ingot" => Some("minecraft:netherite"),
        "minecraft:redstone" => Some("minecraft:redstone"),
        "minecraft:copper_ingot" => Some("minecraft:copper"),
        "minecraft:gold_ingot" => Some("minecraft:gold"),
        "minecraft:emerald" => Some("minecraft:emerald"),
        "minecraft:diamond" => Some("minecraft:diamond"),
        "minecraft:lapis_lazuli" => Some("minecraft:lapis"),
        "minecraft:amethyst_shard" => Some("minecraft:amethyst"),
        "minecraft:resin_brick" => Some("minecraft:resin"),
        _ => None,
    }
}

pub fn firework_shape_id(name: &str) -> Option<i32> {
    match name {
        "small_ball" => Some(0),
        "large_ball" => Some(1),
        "star" => Some(2),
        "creeper" => Some(3),
        "burst" => Some(4),
        _ => None,
    }
}

pub fn firework_dye_tint(item: &str) -> Option<i32> {
    const TINTS: [i32; 16] = [
        0xF0F0F0, 15435844, 12801229, 6719955, 14602026, 4312372, 14188952, 0x434343,
        0xABABAB, 2651799, 8073150, 2437522, 5320730, 3887386, 11743532, 0x1E1B1B,
    ];
    const NAMES: [&str; 16] = [
        "white_dye", "orange_dye", "magenta_dye", "light_blue_dye", "yellow_dye", "lime_dye",
        "pink_dye", "gray_dye", "light_gray_dye", "cyan_dye", "purple_dye", "blue_dye",
        "brown_dye", "green_dye", "red_dye", "black_dye",
    ];
    let bare = item.strip_prefix("minecraft:").unwrap_or(item);
    NAMES.iter().position(|n| *n == bare).map(|i| TINTS[i])
}

fn parse_brewing(v: &serde_json::Value) -> Option<BrewingRecipe> {
    let input = v.get("input")?;
    let reagent = v.get("reagent")?.get("item")?.as_str()?.to_string();
    let output = v.get("output")?;
    let input_item = input.get("item")?.as_str()?.to_string();
    let output_item = output.get("id")?.as_str()?.to_string();
    let input_potion = input.get("potion_contents").and_then(|p| p.get("potions")).and_then(|p| p.as_str().or_else(|| p.get(0).and_then(|s| s.as_str()))).map(str::to_string);
    let output_potion = output.get("components").and_then(|c| c.get("minecraft:potion_contents")).and_then(|p| p.get("potion")).and_then(|p| p.as_str()).map(str::to_string);
    Some(BrewingRecipe { input: input_item, input_potion, reagent, output: output_item, output_potion })
}

fn parse_smelting(v: &serde_json::Value, station: CookingStation) -> Option<SmeltingRecipe> {
    let ingredient = ingredient_from_value(v.get("ingredient")?)?;
    let (result, count) = parse_result(v)?;
    let cooking_time = v.get("cookingtime").and_then(|c| c.as_i64()).unwrap_or(200).max(1) as i32;
    let experience = v.get("experience").and_then(|e| e.as_f64()).unwrap_or(0.0) as f32;
    Some(SmeltingRecipe { ingredient, result, count, cooking_time, experience, station })
}

/// 26.4 燃料燃烧时长（物品 cooking_fuel 组件解析后的值；普通熔炉速度倍率为 1）。
pub fn cooking_fuel_ticks(item: &str) -> i32 {
    match item {
        "minecraft:acacia_boat" => 1200,
        "minecraft:acacia_button" => 100,
        "minecraft:acacia_chest_boat" => 1200,
        "minecraft:acacia_door" => 200,
        "minecraft:acacia_fence" => 300,
        "minecraft:acacia_fence_gate" => 300,
        "minecraft:acacia_hanging_sign" => 800,
        "minecraft:acacia_log" => 300,
        "minecraft:acacia_planks" => 300,
        "minecraft:acacia_pressure_plate" => 300,
        "minecraft:acacia_sapling" => 100,
        "minecraft:acacia_shelf" => 300,
        "minecraft:acacia_sign" => 200,
        "minecraft:acacia_slab" => 150,
        "minecraft:acacia_stairs" => 300,
        "minecraft:acacia_trapdoor" => 300,
        "minecraft:acacia_wood" => 300,
        "minecraft:azalea" => 100,
        "minecraft:bamboo" => 50,
        "minecraft:bamboo_block" => 300,
        "minecraft:bamboo_button" => 100,
        "minecraft:bamboo_door" => 200,
        "minecraft:bamboo_fence" => 300,
        "minecraft:bamboo_fence_gate" => 300,
        "minecraft:bamboo_hanging_sign" => 800,
        "minecraft:bamboo_mosaic" => 300,
        "minecraft:bamboo_mosaic_slab" => 150,
        "minecraft:bamboo_mosaic_stairs" => 300,
        "minecraft:bamboo_planks" => 300,
        "minecraft:bamboo_pressure_plate" => 300,
        "minecraft:bamboo_shelf" => 300,
        "minecraft:bamboo_sign" => 200,
        "minecraft:bamboo_slab" => 150,
        "minecraft:bamboo_stairs" => 300,
        "minecraft:bamboo_trapdoor" => 300,
        "minecraft:barrel" => 300,
        "minecraft:birch_boat" => 1200,
        "minecraft:birch_button" => 100,
        "minecraft:birch_chest_boat" => 1200,
        "minecraft:birch_door" => 200,
        "minecraft:birch_fence" => 300,
        "minecraft:birch_fence_gate" => 300,
        "minecraft:birch_hanging_sign" => 800,
        "minecraft:birch_log" => 300,
        "minecraft:birch_planks" => 300,
        "minecraft:birch_pressure_plate" => 300,
        "minecraft:birch_sapling" => 100,
        "minecraft:birch_shelf" => 300,
        "minecraft:birch_sign" => 200,
        "minecraft:birch_slab" => 150,
        "minecraft:birch_stairs" => 300,
        "minecraft:birch_trapdoor" => 300,
        "minecraft:birch_wood" => 300,
        "minecraft:black_banner" => 300,
        "minecraft:black_carpet" => 67,
        "minecraft:black_cushion" => 50,
        "minecraft:black_wool" => 100,
        "minecraft:black_wool_slab" => 50,
        "minecraft:black_wool_stairs" => 100,
        "minecraft:blaze_rod" => 2400,
        "minecraft:blue_banner" => 300,
        "minecraft:blue_carpet" => 67,
        "minecraft:blue_cushion" => 50,
        "minecraft:blue_wool" => 100,
        "minecraft:blue_wool_slab" => 50,
        "minecraft:blue_wool_stairs" => 100,
        "minecraft:bookshelf" => 300,
        "minecraft:bow" => 300,
        "minecraft:bowl" => 100,
        "minecraft:brown_banner" => 300,
        "minecraft:brown_carpet" => 67,
        "minecraft:brown_cushion" => 50,
        "minecraft:brown_wool" => 100,
        "minecraft:brown_wool_slab" => 50,
        "minecraft:brown_wool_stairs" => 100,
        "minecraft:cartography_table" => 300,
        "minecraft:charcoal" => 1600,
        "minecraft:cherry_boat" => 1200,
        "minecraft:cherry_button" => 100,
        "minecraft:cherry_chest_boat" => 1200,
        "minecraft:cherry_door" => 200,
        "minecraft:cherry_fence" => 300,
        "minecraft:cherry_fence_gate" => 300,
        "minecraft:cherry_hanging_sign" => 800,
        "minecraft:cherry_log" => 300,
        "minecraft:cherry_planks" => 300,
        "minecraft:cherry_pressure_plate" => 300,
        "minecraft:cherry_sapling" => 100,
        "minecraft:cherry_shelf" => 300,
        "minecraft:cherry_sign" => 200,
        "minecraft:cherry_slab" => 150,
        "minecraft:cherry_stairs" => 300,
        "minecraft:cherry_trapdoor" => 300,
        "minecraft:cherry_wood" => 300,
        "minecraft:chest" => 300,
        "minecraft:chiseled_bookshelf" => 300,
        "minecraft:coal" => 1600,
        "minecraft:coal_block" => 16000,
        "minecraft:composter" => 300,
        "minecraft:crafting_table" => 300,
        "minecraft:crossbow" => 300,
        "minecraft:cyan_banner" => 300,
        "minecraft:cyan_carpet" => 67,
        "minecraft:cyan_cushion" => 50,
        "minecraft:cyan_wool" => 100,
        "minecraft:cyan_wool_slab" => 50,
        "minecraft:cyan_wool_stairs" => 100,
        "minecraft:dark_oak_boat" => 1200,
        "minecraft:dark_oak_button" => 100,
        "minecraft:dark_oak_chest_boat" => 1200,
        "minecraft:dark_oak_door" => 200,
        "minecraft:dark_oak_fence" => 300,
        "minecraft:dark_oak_fence_gate" => 300,
        "minecraft:dark_oak_hanging_sign" => 800,
        "minecraft:dark_oak_log" => 300,
        "minecraft:dark_oak_planks" => 300,
        "minecraft:dark_oak_pressure_plate" => 300,
        "minecraft:dark_oak_sapling" => 100,
        "minecraft:dark_oak_shelf" => 300,
        "minecraft:dark_oak_sign" => 200,
        "minecraft:dark_oak_slab" => 150,
        "minecraft:dark_oak_stairs" => 300,
        "minecraft:dark_oak_trapdoor" => 300,
        "minecraft:dark_oak_wood" => 300,
        "minecraft:daylight_detector" => 300,
        "minecraft:dead_bush" => 100,
        "minecraft:dried_kelp_block" => 4001,
        "minecraft:fishing_rod" => 300,
        "minecraft:fletching_table" => 300,
        "minecraft:flowering_azalea" => 100,
        "minecraft:gray_banner" => 300,
        "minecraft:gray_carpet" => 67,
        "minecraft:gray_cushion" => 50,
        "minecraft:gray_wool" => 100,
        "minecraft:gray_wool_slab" => 50,
        "minecraft:gray_wool_stairs" => 100,
        "minecraft:green_banner" => 300,
        "minecraft:green_carpet" => 67,
        "minecraft:green_cushion" => 50,
        "minecraft:green_wool" => 100,
        "minecraft:green_wool_slab" => 50,
        "minecraft:green_wool_stairs" => 100,
        "minecraft:jukebox" => 300,
        "minecraft:jungle_boat" => 1200,
        "minecraft:jungle_button" => 100,
        "minecraft:jungle_chest_boat" => 1200,
        "minecraft:jungle_door" => 200,
        "minecraft:jungle_fence" => 300,
        "minecraft:jungle_fence_gate" => 300,
        "minecraft:jungle_hanging_sign" => 800,
        "minecraft:jungle_log" => 300,
        "minecraft:jungle_planks" => 300,
        "minecraft:jungle_pressure_plate" => 300,
        "minecraft:jungle_sapling" => 100,
        "minecraft:jungle_shelf" => 300,
        "minecraft:jungle_sign" => 200,
        "minecraft:jungle_slab" => 150,
        "minecraft:jungle_stairs" => 300,
        "minecraft:jungle_trapdoor" => 300,
        "minecraft:jungle_wood" => 300,
        "minecraft:ladder" => 300,
        "minecraft:lava_bucket" => 20000,
        "minecraft:leaf_litter" => 100,
        "minecraft:lectern" => 300,
        "minecraft:light_blue_banner" => 300,
        "minecraft:light_blue_carpet" => 67,
        "minecraft:light_blue_cushion" => 50,
        "minecraft:light_blue_wool" => 100,
        "minecraft:light_blue_wool_slab" => 50,
        "minecraft:light_blue_wool_stairs" => 100,
        "minecraft:light_gray_banner" => 300,
        "minecraft:light_gray_carpet" => 67,
        "minecraft:light_gray_cushion" => 50,
        "minecraft:light_gray_wool" => 100,
        "minecraft:light_gray_wool_slab" => 50,
        "minecraft:light_gray_wool_stairs" => 100,
        "minecraft:lime_banner" => 300,
        "minecraft:lime_carpet" => 67,
        "minecraft:lime_cushion" => 50,
        "minecraft:lime_wool" => 100,
        "minecraft:lime_wool_slab" => 50,
        "minecraft:lime_wool_stairs" => 100,
        "minecraft:loom" => 300,
        "minecraft:magenta_banner" => 300,
        "minecraft:magenta_carpet" => 67,
        "minecraft:magenta_cushion" => 50,
        "minecraft:magenta_wool" => 100,
        "minecraft:magenta_wool_slab" => 50,
        "minecraft:magenta_wool_stairs" => 100,
        "minecraft:mangrove_boat" => 1200,
        "minecraft:mangrove_button" => 100,
        "minecraft:mangrove_chest_boat" => 1200,
        "minecraft:mangrove_door" => 200,
        "minecraft:mangrove_fence" => 300,
        "minecraft:mangrove_fence_gate" => 300,
        "minecraft:mangrove_hanging_sign" => 800,
        "minecraft:mangrove_log" => 300,
        "minecraft:mangrove_planks" => 300,
        "minecraft:mangrove_pressure_plate" => 300,
        "minecraft:mangrove_propagule" => 100,
        "minecraft:mangrove_roots" => 300,
        "minecraft:mangrove_shelf" => 300,
        "minecraft:mangrove_sign" => 200,
        "minecraft:mangrove_slab" => 150,
        "minecraft:mangrove_stairs" => 300,
        "minecraft:mangrove_trapdoor" => 300,
        "minecraft:mangrove_wood" => 300,
        "minecraft:note_block" => 300,
        "minecraft:oak_boat" => 1200,
        "minecraft:oak_button" => 100,
        "minecraft:oak_chest_boat" => 1200,
        "minecraft:oak_door" => 200,
        "minecraft:oak_fence" => 300,
        "minecraft:oak_fence_gate" => 300,
        "minecraft:oak_hanging_sign" => 800,
        "minecraft:oak_log" => 300,
        "minecraft:oak_planks" => 300,
        "minecraft:oak_pressure_plate" => 300,
        "minecraft:oak_sapling" => 100,
        "minecraft:oak_shelf" => 300,
        "minecraft:oak_sign" => 200,
        "minecraft:oak_slab" => 150,
        "minecraft:oak_stairs" => 300,
        "minecraft:oak_trapdoor" => 300,
        "minecraft:oak_wood" => 300,
        "minecraft:orange_banner" => 300,
        "minecraft:orange_carpet" => 67,
        "minecraft:orange_cushion" => 50,
        "minecraft:orange_wool" => 100,
        "minecraft:orange_wool_slab" => 50,
        "minecraft:orange_wool_stairs" => 100,
        "minecraft:pale_oak_boat" => 1200,
        "minecraft:pale_oak_button" => 100,
        "minecraft:pale_oak_chest_boat" => 1200,
        "minecraft:pale_oak_door" => 200,
        "minecraft:pale_oak_fence" => 300,
        "minecraft:pale_oak_fence_gate" => 300,
        "minecraft:pale_oak_hanging_sign" => 800,
        "minecraft:pale_oak_log" => 300,
        "minecraft:pale_oak_planks" => 300,
        "minecraft:pale_oak_pressure_plate" => 300,
        "minecraft:pale_oak_sapling" => 100,
        "minecraft:pale_oak_shelf" => 300,
        "minecraft:pale_oak_sign" => 200,
        "minecraft:pale_oak_slab" => 150,
        "minecraft:pale_oak_stairs" => 300,
        "minecraft:pale_oak_trapdoor" => 300,
        "minecraft:pale_oak_wood" => 300,
        "minecraft:pink_banner" => 300,
        "minecraft:pink_carpet" => 67,
        "minecraft:pink_cushion" => 50,
        "minecraft:pink_wool" => 100,
        "minecraft:pink_wool_slab" => 50,
        "minecraft:pink_wool_stairs" => 100,
        "minecraft:poplar_boat" => 1200,
        "minecraft:poplar_button" => 100,
        "minecraft:poplar_chest_boat" => 1200,
        "minecraft:poplar_door" => 200,
        "minecraft:poplar_fence" => 300,
        "minecraft:poplar_fence_gate" => 300,
        "minecraft:poplar_hanging_sign" => 800,
        "minecraft:poplar_log" => 300,
        "minecraft:poplar_planks" => 300,
        "minecraft:poplar_pressure_plate" => 300,
        "minecraft:poplar_sapling" => 100,
        "minecraft:poplar_shelf" => 300,
        "minecraft:poplar_sign" => 200,
        "minecraft:poplar_slab" => 150,
        "minecraft:poplar_stairs" => 300,
        "minecraft:poplar_trapdoor" => 300,
        "minecraft:poplar_wood" => 300,
        "minecraft:purple_banner" => 300,
        "minecraft:purple_carpet" => 67,
        "minecraft:purple_cushion" => 50,
        "minecraft:purple_wool" => 100,
        "minecraft:purple_wool_slab" => 50,
        "minecraft:purple_wool_stairs" => 100,
        "minecraft:red_banner" => 300,
        "minecraft:red_carpet" => 67,
        "minecraft:red_cushion" => 50,
        "minecraft:red_wool" => 100,
        "minecraft:red_wool_slab" => 50,
        "minecraft:red_wool_stairs" => 100,
        "minecraft:scaffolding" => 50,
        "minecraft:short_dry_grass" => 100,
        "minecraft:smithing_table" => 300,
        "minecraft:spruce_boat" => 1200,
        "minecraft:spruce_button" => 100,
        "minecraft:spruce_chest_boat" => 1200,
        "minecraft:spruce_door" => 200,
        "minecraft:spruce_fence" => 300,
        "minecraft:spruce_fence_gate" => 300,
        "minecraft:spruce_hanging_sign" => 800,
        "minecraft:spruce_log" => 300,
        "minecraft:spruce_planks" => 300,
        "minecraft:spruce_pressure_plate" => 300,
        "minecraft:spruce_sapling" => 100,
        "minecraft:spruce_shelf" => 300,
        "minecraft:spruce_sign" => 200,
        "minecraft:spruce_slab" => 150,
        "minecraft:spruce_stairs" => 300,
        "minecraft:spruce_trapdoor" => 300,
        "minecraft:spruce_wood" => 300,
        "minecraft:stick" => 100,
        "minecraft:stripped_acacia_log" => 300,
        "minecraft:stripped_acacia_wood" => 300,
        "minecraft:stripped_bamboo_block" => 300,
        "minecraft:stripped_birch_log" => 300,
        "minecraft:stripped_birch_wood" => 300,
        "minecraft:stripped_cherry_log" => 300,
        "minecraft:stripped_cherry_wood" => 300,
        "minecraft:stripped_dark_oak_log" => 300,
        "minecraft:stripped_dark_oak_wood" => 300,
        "minecraft:stripped_jungle_log" => 300,
        "minecraft:stripped_jungle_wood" => 300,
        "minecraft:stripped_mangrove_log" => 300,
        "minecraft:stripped_mangrove_wood" => 300,
        "minecraft:stripped_oak_log" => 300,
        "minecraft:stripped_oak_wood" => 300,
        "minecraft:stripped_pale_oak_log" => 300,
        "minecraft:stripped_pale_oak_wood" => 300,
        "minecraft:stripped_poplar_log" => 300,
        "minecraft:stripped_poplar_wood" => 300,
        "minecraft:stripped_spruce_log" => 300,
        "minecraft:stripped_spruce_wood" => 300,
        "minecraft:tall_dry_grass" => 100,
        "minecraft:trapped_chest" => 300,
        "minecraft:white_banner" => 300,
        "minecraft:white_carpet" => 67,
        "minecraft:white_cushion" => 50,
        "minecraft:white_wool" => 100,
        "minecraft:white_wool_slab" => 50,
        "minecraft:white_wool_stairs" => 100,
        "minecraft:wooden_axe" => 200,
        "minecraft:wooden_hoe" => 200,
        "minecraft:wooden_pickaxe" => 200,
        "minecraft:wooden_shovel" => 200,
        "minecraft:wooden_spear" => 200,
        "minecraft:wooden_sword" => 200,
        "minecraft:yellow_banner" => 300,
        "minecraft:yellow_carpet" => 67,
        "minecraft:yellow_cushion" => 50,
        "minecraft:yellow_wool" => 100,
        "minecraft:yellow_wool_slab" => 50,
        "minecraft:yellow_wool_stairs" => 100,
        _ => 0,
    }
}

fn parse_result(v: &serde_json::Value) -> Option<(String, i32)> {
    let r = v.get("result")?;
    let id = r.get("id").or_else(|| r.get("item"))?.as_str()?.to_string();
    let count = r.get("count").and_then(|c| c.as_i64()).unwrap_or(1);
    if count <= 0 { return None; }
    Some((id, count as i32))
}

/// 26.4 常见食物的饥饿值（`FoodProperties.nutrition`，单机简化用法）。
pub fn food_nutrition(item: &str) -> Option<i32> {
    let nutrition = match item {
        "minecraft:apple" => 4,
        "minecraft:baked_potato" => 5,
        "minecraft:beef" => 3,
        "minecraft:beetroot" => 1,
        "minecraft:beetroot_soup" => 6,
        "minecraft:bread" => 5,
        "minecraft:carrot" => 3,
        "minecraft:chicken" => 2,
        "minecraft:chorus_fruit" => 4,
        "minecraft:cod" => 2,
        "minecraft:cooked_beef" => 8,
        "minecraft:cooked_chicken" => 6,
        "minecraft:cooked_cod" => 5,
        "minecraft:cooked_mutton" => 6,
        "minecraft:cooked_porkchop" => 8,
        "minecraft:cooked_rabbit" => 5,
        "minecraft:cooked_salmon" => 6,
        "minecraft:cookie" => 2,
        "minecraft:dried_kelp" => 1,
        "minecraft:enchanted_golden_apple" => 4,
        "minecraft:golden_apple" => 4,
        "minecraft:golden_carrot" => 6,
        "minecraft:honey_bottle" => 6,
        "minecraft:melon_slice" => 2,
        "minecraft:mushroom_stew" => 6,
        "minecraft:mutton" => 2,
        "minecraft:glow_berries" => 2,
        "minecraft:poisonous_potato" => 2,
        "minecraft:porkchop" => 3,
        "minecraft:potato" => 1,
        "minecraft:pufferfish" => 1,
        "minecraft:pumpkin_pie" => 8,
        "minecraft:rabbit" => 3,
        "minecraft:rabbit_stew" => 10,
        "minecraft:rotten_flesh" => 4,
        "minecraft:salmon" => 2,
        "minecraft:spider_eye" => 2,
        "minecraft:suspicious_stew" => 6,
        "minecraft:sweet_berries" => 2,
        "minecraft:tropical_fish" => 1,
        _ => return None,
    };
    Some(nutrition)
}

pub fn food_saturation(item: &str) -> Option<f32> {
    let modifier = match item {
        "minecraft:apple" => 0.3,
        "minecraft:baked_potato" => 0.6,
        "minecraft:beef" => 0.3,
        "minecraft:beetroot" => 0.6,
        "minecraft:beetroot_soup" => 0.6,
        "minecraft:bread" => 0.6,
        "minecraft:carrot" => 0.6,
        "minecraft:chicken" => 0.3,
        "minecraft:chorus_fruit" => 0.3,
        "minecraft:cod" => 0.1,
        "minecraft:cooked_beef" => 0.8,
        "minecraft:cooked_chicken" => 0.6,
        "minecraft:cooked_cod" => 0.6,
        "minecraft:cooked_mutton" => 0.8,
        "minecraft:cooked_porkchop" => 0.8,
        "minecraft:cooked_rabbit" => 0.6,
        "minecraft:cooked_salmon" => 0.8,
        "minecraft:cookie" => 0.1,
        "minecraft:dried_kelp" => 0.3,
        "minecraft:enchanted_golden_apple" => 1.2,
        "minecraft:golden_apple" => 1.2,
        "minecraft:golden_carrot" => 1.2,
        "minecraft:honey_bottle" => 0.1,
        "minecraft:melon_slice" => 0.3,
        "minecraft:mushroom_stew" => 0.6,
        "minecraft:mutton" => 0.3,
        "minecraft:glow_berries" => 0.1,
        "minecraft:poisonous_potato" => 0.3,
        "minecraft:porkchop" => 0.3,
        "minecraft:potato" => 0.3,
        "minecraft:pufferfish" => 0.1,
        "minecraft:pumpkin_pie" => 0.3,
        "minecraft:rabbit" => 0.3,
        "minecraft:rabbit_stew" => 0.6,
        "minecraft:rotten_flesh" => 0.1,
        "minecraft:salmon" => 0.1,
        "minecraft:spider_eye" => 0.8,
        "minecraft:suspicious_stew" => 0.6,
        "minecraft:sweet_berries" => 0.1,
        "minecraft:tropical_fish" => 0.1,
        _ => return None,
    };
    Some(food_nutrition(item)? as f32 * modifier * 2.0)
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
    let category = recipe_category(v);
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
    Some(ShapedRecipe { width, height, pattern, result, count, category })
}

fn parse_shapeless(v: &serde_json::Value) -> Option<ShapelessRecipe> {
    let (result, count) = parse_result(v)?;
    let category = recipe_category(v);
    let list = v.get("ingredients")?.as_array()?;
    if list.is_empty() || list.len() > 9 { return None; }
    let ingredients: Vec<Ingredient> = list.iter().map(ingredient_from_value).collect::<Option<Vec<_>>>()?;
    Some(ShapelessRecipe { ingredients, result, count, category })
}

/// 26.4 配方 JSON 的 `category` 字符串；缺省为杂项。
fn recipe_category(v: &serde_json::Value) -> u8 {
    match v.get("category").and_then(|c| c.as_str()) {
        Some("building") => 0,
        Some("redstone") => 1,
        Some("equipment") => 2,
        _ => 3,
    }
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
    fn decorated_pot_recipes_carry_their_four_decorations() {
        let path = Path::new("D:/启动器工作区/minecraft-26.4/client.jar");
        if !path.is_file() { return; }
        let r = load_from_jar(path).expect("load jar");
        assert_eq!(r.decorated_pot_count(), 1, "decorated pot special recipe");
        let heart = "minecraft:heart_pottery_sherd";
        let angler = "minecraft:angler_pottery_sherd";
        let g = grid(3, &[None, Some(heart), None, Some("minecraft:brick"), None, Some("minecraft:brick"), None, Some(angler), None]);
        assert_eq!(r.match_grid(&g, 3, 3), Some(("minecraft:decorated_pot".to_string(), 1)));
        assert_eq!(
            r.decorated_pot_decorations(&g, 3, 3),
            Some([
                Some(heart.to_string()),
                Some("minecraft:brick".to_string()),
                Some("minecraft:brick".to_string()),
                Some(angler.to_string()),
            ])
        );
        // 四块红砖十字的有型配方产出默认全砖装饰的陶罐。
        let bricks = grid(3, &[None, Some("minecraft:brick"), None, Some("minecraft:brick"), None, Some("minecraft:brick"), None, Some("minecraft:brick"), None]);
        assert_eq!(r.match_grid(&bricks, 3, 3), Some(("minecraft:decorated_pot".to_string(), 1)));
        let brick = Some("minecraft:brick".to_string());
        assert_eq!(r.decorated_pot_decorations(&bricks, 3, 3), Some([brick.clone(), brick.clone(), brick.clone(), brick]));
        // 不足四个装饰的网格不匹配特殊配方。
        let missing = grid(3, &[None, Some(heart), None, None, None, None, None, Some(angler), None]);
        assert!(r.decorated_pot_decorations(&missing, 3, 3).is_none());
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
        assert!(r.smelting_count() > 70, "smelting={}", r.smelting_count());
        let iron = r.smelt("minecraft:raw_iron").expect("smelt raw iron");
        assert_eq!(iron.result, "minecraft:iron_ingot");
        assert_eq!(iron.count, 1);
        assert_eq!(iron.cooking_time, 200);
        assert!((iron.experience - 0.7).abs() < 1e-4);
        assert_eq!(r.smelt("minecraft:oak_log").map(|s| s.result.as_str()), Some("minecraft:charcoal"));
        assert_eq!(r.smelt("minecraft:stone").map(|s| s.result.as_str()), Some("minecraft:smooth_stone"));
        assert!(r.smithing_count() >= 12, "smithing={}", r.smithing_count());
        assert_eq!(
            r.smith(Some("minecraft:netherite_upgrade_smithing_template"), Some("minecraft:diamond_axe"), Some("minecraft:netherite_ingot")),
            Some(("minecraft:netherite_axe".to_string(), 1))
        );
        assert!(r.smith(Some("minecraft:netherite_upgrade_smithing_template"), Some("minecraft:oak_planks"), Some("minecraft:netherite_ingot")).is_none());
        // 特殊配方：染色变换（跳过依赖材料数量加成的 map_cloning）、皮革染色、药水箭灌注。
        assert_eq!(r.transmute_count(), 32, "transmute={}", r.transmute_count());
        assert_eq!(r.dye_count(), 6);
        assert_eq!(r.imbue_count(), 1);
        assert_eq!(planks(grid(2, &[Some("minecraft:white_shulker_box"), Some("minecraft:black_dye"), None, None])), Some(("minecraft:black_shulker_box".to_string(), 1)));
        assert_eq!(planks(grid(2, &[Some("minecraft:leather_boots"), Some("minecraft:red_dye"), None, None])), Some(("minecraft:leather_boots".to_string(), 1)));
        let arrows = grid(3, &[Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:lingering_potion"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow")]);
        assert_eq!(r.match_grid(&arrows, 3, 3), Some(("minecraft:tipped_arrow".to_string(), 8)));
        assert!(r.smelt("minecraft:diamond").is_none());
        // 配方书条目：2x2 列表只含适配 2x2 的有序配方与最多 4 原料的无序配方；3x3 列表更长。
        let book2 = r.book_recipes(2);
        let book3 = r.book_recipes(3);
        assert!(book2.len() > 300, "book2={}", book2.len());
        assert!(book3.len() > book2.len(), "book3={} book2={}", book3.len(), book2.len());
        assert!(book2.iter().all(|b| b.kind == "shapeless" || (b.width <= 2 && b.height <= 2)));
        assert!(book2.iter().all(|b| !b.cells.is_empty()));
        assert!(book2.iter().enumerate().all(|(i, b)| b.id == i as i32));
        assert!(book2.iter().any(|b| b.result == "minecraft:oak_planks" && b.cells.len() == 1));
        assert!(book3.iter().any(|b| b.result == "minecraft:crafting_table" && b.width == 2 && b.height == 2));
        assert!(book3.iter().any(|b| b.result == "minecraft:iron_pickaxe" && b.width == 3 && b.height == 3));
        assert!(!book2.iter().any(|b| b.result == "minecraft:iron_pickaxe"));
        assert_eq!(book2.iter().find(|b| b.result == "minecraft:oak_planks").map(|b| b.category), Some(0));
        assert_eq!(book2.iter().find(|b| b.result == "minecraft:redstone_torch").map(|b| b.category), Some(1));
        assert_eq!(book3.iter().find(|b| b.result == "minecraft:iron_pickaxe").map(|b| b.category), Some(2));
        assert_eq!(book3.iter().find(|b| b.result == "minecraft:bread").map(|b| b.category), Some(3));
        assert_eq!(cooking_fuel_ticks("minecraft:coal"), 1600);
        assert_eq!(cooking_fuel_ticks("minecraft:coal_block"), 16000);
        assert_eq!(cooking_fuel_ticks("minecraft:oak_planks"), 300);
        assert_eq!(cooking_fuel_ticks("minecraft:bamboo"), 50);
        assert_eq!(cooking_fuel_ticks("minecraft:lava_bucket"), 20000);
        assert_eq!(cooking_fuel_ticks("minecraft:white_wool"), 100);
        assert_eq!(cooking_fuel_ticks("minecraft:white_carpet"), 67);
        assert_eq!(cooking_fuel_ticks("minecraft:white_banner"), 300);
        assert_eq!(cooking_fuel_ticks("minecraft:oak_boat"), 1200);
        assert_eq!(cooking_fuel_ticks("minecraft:stone"), 0);
    }

    #[test]
    fn food_nutrition_table_matches_common_foods() {
        assert_eq!(food_nutrition("minecraft:cooked_beef"), Some(8));
        assert_eq!(food_nutrition("minecraft:bread"), Some(5));
        assert_eq!(food_nutrition("minecraft:rotten_flesh"), Some(4));
        assert_eq!(food_nutrition("minecraft:rabbit_stew"), Some(10));
        assert_eq!(food_nutrition("minecraft:golden_apple"), Some(4));
        assert_eq!(food_nutrition("minecraft:stone"), None);
        assert_eq!(food_nutrition("minecraft:oak_planks"), None);
    }

    #[test]
    fn smelting_matches_ingredients_and_tags() {
        let recipes = vec![
            ("a.json".to_string(), r##"{"type":"minecraft:smelting","ingredient":"minecraft:iron_ore","result":{"id":"minecraft:iron_ingot"},"cookingtime":100,"experience":0.5}"##.to_string()),
            ("b.json".to_string(), r##"{"type":"minecraft:smelting","ingredient":"#minecraft:oak_logs","result":{"id":"minecraft:charcoal","count":2}}"##.to_string()),
        ];
        let tags = vec![("data/minecraft/tags/item/oak_logs.json".to_string(), r##"{"values":["minecraft:oak_log"]}"##.to_string())];
        let r = Recipes::from_json(&recipes, &tags);
        assert_eq!(r.smelting_count(), 2);
        let a = r.smelt("minecraft:iron_ore").unwrap();
        assert_eq!((a.result.as_str(), a.count, a.cooking_time), ("minecraft:iron_ingot", 1, 100));
        let b = r.smelt("minecraft:oak_log").unwrap();
        assert_eq!((b.result.as_str(), b.count, b.cooking_time), ("minecraft:charcoal", 2, 200));
        assert!(r.smelt("minecraft:stone").is_none());
    }

    #[test]
    fn blasting_and_smoking_recipes_are_kept_per_station() {
        let recipes = vec![
            ("a.json".to_string(), r##"{"type":"minecraft:smelting","ingredient":"minecraft:raw_iron","result":{"id":"minecraft:iron_ingot"},"cookingtime":200}"##.to_string()),
            ("b.json".to_string(), r##"{"type":"minecraft:blasting","ingredient":"minecraft:raw_iron","result":{"id":"minecraft:iron_ingot"},"cookingtime":100}"##.to_string()),
            ("c.json".to_string(), r##"{"type":"minecraft:smoking","ingredient":"minecraft:beef","result":{"id":"minecraft:cooked_beef"},"cookingtime":100}"##.to_string()),
        ];
        let r = Recipes::from_json(&recipes, &[]);
        assert_eq!(r.smelting_count(), 3);
        assert_eq!(r.smelt("minecraft:raw_iron").map(|s| (s.cooking_time, s.station)), Some((200, CookingStation::Furnace)));
        assert!(r.smelt("minecraft:beef").is_none());
        assert_eq!(r.smelt_at("minecraft:raw_iron", CookingStation::BlastFurnace).map(|s| s.cooking_time), Some(100));
        assert!(r.smelt_at("minecraft:raw_iron", CookingStation::Smoker).is_none());
        assert_eq!(r.smelt_at("minecraft:beef", CookingStation::Smoker).map(|s| (s.result.as_str(), s.cooking_time)), Some(("minecraft:cooked_beef", 100)));
        assert!(r.smelt_at("minecraft:beef", CookingStation::BlastFurnace).is_none());
    }

    #[test]
    fn smithing_transform_matches_template_base_and_addition() {
        let recipes = vec![
            ("a.json".to_string(), r##"{"type":"minecraft:smithing_transform","template":"minecraft:netherite_upgrade_smithing_template","base":"minecraft:diamond_axe","addition":"#minecraft:netherite_tool_materials","result":{"id":"minecraft:netherite_axe"}}"##.to_string()),
            ("b.json".to_string(), r##"{"type":"minecraft:smithing_trim","template":"minecraft:bolt_armor_trim_smithing_template","base":"#minecraft:trimmable_armor","addition":"#minecraft:trim_materials","pattern":"minecraft:bolt"}"##.to_string()),
        ];
        let tags = vec![("data/minecraft/tags/item/netherite_tool_materials.json".to_string(), r##"{"values":["minecraft:netherite_ingot"]}"##.to_string())];
        let r = Recipes::from_json(&recipes, &tags);
        assert_eq!(r.smithing_count(), 1, "trim recipes are not transforms");
        assert_eq!(
            r.smith(Some("minecraft:netherite_upgrade_smithing_template"), Some("minecraft:diamond_axe"), Some("minecraft:netherite_ingot")),
            Some(("minecraft:netherite_axe".to_string(), 1))
        );
        assert!(r.smith(Some("minecraft:netherite_upgrade_smithing_template"), Some("minecraft:diamond_sword"), Some("minecraft:netherite_ingot")).is_none());
        assert!(r.smith(Some("minecraft:netherite_upgrade_smithing_template"), Some("minecraft:diamond_axe"), Some("minecraft:iron_ingot")).is_none());
        assert!(r.smith(None, Some("minecraft:diamond_axe"), Some("minecraft:netherite_ingot")).is_none());
    }

    #[test]
    fn special_recipes_transmute_dye_and_imbue() {
        let recipes = vec![
            ("t.json".to_string(), r##"{"type":"minecraft:crafting_transmute","input":"#minecraft:shulker_boxes","material":"minecraft:black_dye","result":{"id":"minecraft:black_shulker_box"}}"##.to_string()),
            ("skip.json".to_string(), r##"{"type":"minecraft:crafting_transmute","input":"minecraft:filled_map","material":"minecraft:paper","result":{"id":"minecraft:filled_map"},"material_count":{"min":1,"max":8},"add_material_count_to_result":true}"##.to_string()),
            ("d.json".to_string(), r##"{"type":"minecraft:crafting_dye","target":"minecraft:leather_boots","dye":"#minecraft:dyes","result":{"id":"minecraft:leather_boots"}}"##.to_string()),
            ("i.json".to_string(), r##"{"type":"minecraft:crafting_imbue","source":"minecraft:lingering_potion","material":"minecraft:arrow","result":{"id":"minecraft:tipped_arrow","count":8}}"##.to_string()),
        ];
        let tags = vec![
            ("data/minecraft/tags/item/shulker_boxes.json".to_string(), r##"{"values":["minecraft:white_shulker_box"]}"##.to_string()),
            ("data/minecraft/tags/item/dyes.json".to_string(), r##"{"values":["minecraft:black_dye","minecraft:red_dye"]}"##.to_string()),
        ];
        let r = Recipes::from_json(&recipes, &tags);
        assert_eq!((r.transmute_count(), r.dye_count(), r.imbue_count()), (1, 1, 1));
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:white_shulker_box"), Some("minecraft:black_dye"), None, None]), 2, 2), Some(("minecraft:black_shulker_box".to_string(), 1)));
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:black_dye"), Some("minecraft:white_shulker_box"), None, None]), 2, 2), Some(("minecraft:black_shulker_box".to_string(), 1)));
        // 输入不匹配材料（染料颜色不符）或只有染料时不能合成。
        assert!(r.match_grid(&grid(2, &[Some("minecraft:white_shulker_box"), Some("minecraft:red_dye"), None, None]), 2, 2).is_none());
        assert!(r.match_grid(&grid(2, &[Some("minecraft:black_dye"), Some("minecraft:black_dye"), None, None]), 2, 2).is_none());
        // 染色：一个目标 + 至少一个染料；两个目标不合法。
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:leather_boots"), Some("minecraft:red_dye"), None, None]), 2, 2), Some(("minecraft:leather_boots".to_string(), 1)));
        assert!(r.match_grid(&grid(2, &[Some("minecraft:leather_boots"), Some("minecraft:leather_boots"), Some("minecraft:red_dye"), None]), 2, 2).is_none());
        // 灌注：3x3 满格，中心药水，其余箭。
        let arrows = grid(3, &[Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:lingering_potion"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow")]);
        assert_eq!(r.match_grid(&arrows, 3, 3), Some(("minecraft:tipped_arrow".to_string(), 8)));
        assert!(r.match_grid(&grid(2, &[Some("minecraft:arrow"), Some("minecraft:lingering_potion"), None, None]), 2, 2).is_none());
        let missing_corner = grid(3, &[None, Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:lingering_potion"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow"), Some("minecraft:arrow")]);
        assert!(r.match_grid(&missing_corner, 3, 3).is_none());
    }

    #[test]
    fn firework_special_recipes_parse_and_match() {
        let recipes = vec![
            ("rocket.json".to_string(), r##"{"type":"minecraft:crafting_special_firework_rocket","fuel":"minecraft:gunpowder","result":{"count":3,"id":"minecraft:firework_rocket"},"shell":"minecraft:paper","star":"minecraft:firework_star"}"##.to_string()),
            ("star.json".to_string(), r##"{"type":"minecraft:crafting_special_firework_star","dye":"#minecraft:dyes","fuel":"minecraft:gunpowder","result":{"id":"minecraft:firework_star"},"shapes":{"burst":"minecraft:feather","creeper":"#minecraft:skulls","large_ball":"minecraft:fire_charge","star":"minecraft:gold_nugget"},"trail":"minecraft:diamond","twinkle":"minecraft:glowstone_dust"}"##.to_string()),
            ("fade.json".to_string(), r##"{"type":"minecraft:crafting_special_firework_star_fade","dye":"#minecraft:dyes","result":{"id":"minecraft:firework_star"},"target":"minecraft:firework_star"}"##.to_string()),
        ];
        let tags = vec![
            ("data/minecraft/tags/item/dyes.json".to_string(), r##"{"values":["minecraft:red_dye","minecraft:blue_dye"]}"##.to_string()),
            ("data/minecraft/tags/item/skulls.json".to_string(), r##"{"values":["minecraft:creeper_head"]}"##.to_string()),
        ];
        let r = Recipes::from_json(&recipes, &tags);
        assert_eq!((r.firework_rocket_count(), r.firework_star_count(), r.firework_star_fade_count()), (1, 1, 1));
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:paper"), Some("minecraft:gunpowder"), None, None]), 2, 2), Some(("minecraft:firework_rocket".to_string(), 3)));
        assert_eq!(r.match_grid(&grid(3, &[Some("minecraft:gunpowder"), Some("minecraft:paper"), Some("minecraft:gunpowder"), Some("minecraft:gunpowder"), Some("minecraft:firework_star"), None, None, None, None]), 3, 3), Some(("minecraft:firework_rocket".to_string(), 3)));
        assert!(r.match_grid(&grid(3, &[Some("minecraft:gunpowder"), Some("minecraft:paper"), Some("minecraft:gunpowder"), Some("minecraft:gunpowder"), Some("minecraft:gunpowder"), None, None, None, None]), 3, 3).is_none());
        assert!(r.match_grid(&grid(2, &[Some("minecraft:paper"), Some("minecraft:paper"), None, None]), 2, 2).is_none());
        assert!(r.match_grid(&grid(2, &[Some("minecraft:paper"), Some("minecraft:gunpowder"), Some("minecraft:gunpowder"), Some("minecraft:gunpowder")]), 2, 2).is_some());
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:gunpowder"), Some("minecraft:red_dye"), None, None]), 2, 2), Some(("minecraft:firework_star".to_string(), 1)));
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:gunpowder"), Some("minecraft:creeper_head"), Some("minecraft:blue_dye"), None]), 2, 2), Some(("minecraft:firework_star".to_string(), 1)));
        assert!(r.match_grid(&grid(2, &[Some("minecraft:gunpowder"), Some("minecraft:creeper_head"), Some("minecraft:blue_dye"), Some("minecraft:feather")]), 2, 2).is_none());
        assert!(r.match_grid(&grid(2, &[Some("minecraft:gunpowder"), Some("minecraft:gunpowder"), Some("minecraft:red_dye"), None]), 2, 2).is_none());
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:firework_star"), Some("minecraft:red_dye"), Some("minecraft:blue_dye"), None]), 2, 2), Some(("minecraft:firework_star".to_string(), 1)));
        assert!(r.match_grid(&grid(2, &[Some("minecraft:firework_star"), Some("minecraft:firework_star"), Some("minecraft:red_dye"), None]), 2, 2).is_none());
    }

    #[test]
    fn real_jar_firework_recipes_use_vanilla_tags() {
        let path = Path::new("D:/启动器工作区/minecraft-26.4/client.jar");
        if !path.is_file() { return; }
        let r = load_from_jar(path).expect("load jar");
        assert_eq!((r.firework_rocket_count(), r.firework_star_count(), r.firework_star_fade_count()), (1, 1, 1));
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:paper"), Some("minecraft:gunpowder"), None, None]), 2, 2), Some(("minecraft:firework_rocket".to_string(), 3)));
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:gunpowder"), Some("minecraft:creeper_head"), Some("minecraft:red_dye"), None]), 2, 2), Some(("minecraft:firework_star".to_string(), 1)));
        assert_eq!(r.match_grid(&grid(2, &[Some("minecraft:firework_star"), Some("minecraft:lime_dye"), None, None]), 2, 2), Some(("minecraft:firework_star".to_string(), 1)));
    }

    #[test]
    fn smithing_trim_matches_template_armor_material_and_rejects_same_trim() {
        let recipes = vec![("trim.json".to_string(), r##"{"type":"minecraft:smithing_trim","template":"minecraft:sentry_armor_trim_smithing_template","base":"#minecraft:trimmable_armor","addition":"#minecraft:trim_materials","pattern":"minecraft:sentry"}"##.to_string())];
        let tags = vec![
            ("data/minecraft/tags/item/trimmable_armor.json".to_string(), r##"{"values":["minecraft:iron_chestplate"]}"##.to_string()),
            ("data/minecraft/tags/item/trim_materials.json".to_string(), r##"{"values":["minecraft:diamond","minecraft:redstone","minecraft:iron_ingot","minecraft:stick"]}"##.to_string()),
        ];
        let r = Recipes::from_json(&recipes, &tags);
        assert_eq!(r.smithing_trim_count(), 1);
        assert_eq!(r.smithing_count(), 0);
        assert_eq!(r.smith_trim(Some("minecraft:sentry_armor_trim_smithing_template"), Some("minecraft:iron_chestplate"), Some("minecraft:diamond"), None), Some(("minecraft:diamond".to_string(), "minecraft:sentry".to_string())));
        assert_eq!(r.smith_trim(Some("minecraft:sentry_armor_trim_smithing_template"), Some("minecraft:iron_chestplate"), Some("minecraft:redstone"), Some(("minecraft:iron", "minecraft:sentry"))), Some(("minecraft:redstone".to_string(), "minecraft:sentry".to_string())));
        assert!(r.smith_trim(Some("minecraft:sentry_armor_trim_smithing_template"), Some("minecraft:iron_chestplate"), Some("minecraft:diamond"), Some(("minecraft:diamond", "minecraft:sentry"))).is_none());
        assert!(r.smith_trim(Some("minecraft:bolt_armor_trim_smithing_template"), Some("minecraft:iron_chestplate"), Some("minecraft:diamond"), None).is_none());
        assert!(r.smith_trim(Some("minecraft:sentry_armor_trim_smithing_template"), Some("minecraft:oak_planks"), Some("minecraft:diamond"), None).is_none());
        assert!(r.smith_trim(Some("minecraft:sentry_armor_trim_smithing_template"), Some("minecraft:iron_chestplate"), Some("minecraft:stick"), None).is_none());
        assert!(r.smith_trim(None, Some("minecraft:iron_chestplate"), Some("minecraft:diamond"), None).is_none());
        assert_eq!(trim_material_item("minecraft:resin_brick"), Some("minecraft:resin"));
        assert_eq!(trim_material_item("minecraft:lapis_lazuli"), Some("minecraft:lapis"));
        assert_eq!(trim_material_item("minecraft:stick"), None);
    }

    #[test]
    fn real_jar_smithing_trim_recipes_cover_all_patterns() {
        let path = Path::new("D:/启动器工作区/minecraft-26.4/client.jar");
        if !path.is_file() { return; }
        let r = load_from_jar(path).expect("load jar");
        assert_eq!(r.smithing_trim_count(), 18, "trim={}", r.smithing_trim_count());
        assert_eq!(r.smith_trim(Some("minecraft:sentry_armor_trim_smithing_template"), Some("minecraft:diamond_chestplate"), Some("minecraft:redstone"), None), Some(("minecraft:redstone".to_string(), "minecraft:sentry".to_string())));
        assert_eq!(r.smith_trim(Some("minecraft:bolt_armor_trim_smithing_template"), Some("minecraft:netherite_boots"), Some("minecraft:copper_ingot"), None), Some(("minecraft:copper".to_string(), "minecraft:bolt".to_string())));
        assert!(r.smith_trim(Some("minecraft:bolt_armor_trim_smithing_template"), Some("minecraft:diamond_sword"), Some("minecraft:diamond"), None).is_none());
        assert!(r.smith_trim(Some("minecraft:bolt_armor_trim_smithing_template"), Some("minecraft:diamond_boots"), Some("minecraft:stick"), None).is_none());
        assert!(r.smith_trim(Some("minecraft:netherite_upgrade_smithing_template"), Some("minecraft:netherite_boots"), Some("minecraft:copper_ingot"), None).is_none());
        assert_eq!(r.smith_trim(Some("minecraft:sentry_armor_trim_smithing_template"), Some("minecraft:diamond_chestplate"), Some("minecraft:redstone"), Some(("minecraft:redstone", "minecraft:sentry"))), None);
    }
}
