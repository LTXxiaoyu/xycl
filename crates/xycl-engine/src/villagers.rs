//! Clean-room single-player villager trading: 26.4 trade JSON loader,
//! offer state, restocking/levelling rules and payment matching.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

/// 26.4 job-site blocks mapped to villager professions (PoiTypes).
pub const PROFESSION_BLOCKS: [(&str, &str); 13] = [
    ("armorer", "minecraft:blast_furnace"),
    ("butcher", "minecraft:smoker"),
    ("cartographer", "minecraft:cartography_table"),
    ("cleric", "minecraft:brewing_stand"),
    ("farmer", "minecraft:composter"),
    ("fisherman", "minecraft:barrel"),
    ("fletcher", "minecraft:fletching_table"),
    ("leatherworker", "minecraft:cauldron"),
    ("librarian", "minecraft:lectern"),
    ("mason", "minecraft:stonecutter"),
    ("shepherd", "minecraft:loom"),
    ("toolsmith", "minecraft:smithing_table"),
    ("weaponsmith", "minecraft:grindstone"),
];

pub fn profession_for_block(block: &str) -> Option<&'static str> {
    let short = block.strip_prefix("minecraft:").unwrap_or(block);
    if short == "cauldron" || short == "water_cauldron" || short == "lava_cauldron" || short == "powder_snow_cauldron" {
        return Some("leatherworker");
    }
    PROFESSION_BLOCKS.iter().find(|(_, name)| name.strip_prefix("minecraft:") == Some(short)).map(|(prof, _)| *prof)
}

pub fn job_site_for_profession(profession: &str) -> Option<&'static str> {
    PROFESSION_BLOCKS.iter().find(|(p, _)| *p == profession).map(|(_, b)| *b)
}

fn xorshift(state: &mut u64) -> u64 {
    let mut x = *state;
    if x == 0 { x = 0x9E37_79B9_7F4A_7C15; }
    x ^= x << 13; x ^= x >> 7; x ^= x << 17;
    *state = x;
    x
}

fn strip_ns(id: &str) -> &str { id.strip_prefix("minecraft:").unwrap_or(id) }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TradeOffer {
    pub want: String,
    #[serde(default = "one")]
    pub want_count: i32,
    #[serde(default)]
    pub want2: Option<String>,
    #[serde(default)]
    pub want2_count: i32,
    pub give: String,
    #[serde(default = "one")]
    pub give_count: i32,
    #[serde(default = "four")]
    pub max_uses: i32,
    #[serde(default)]
    pub uses: i32,
    #[serde(default = "one")]
    pub xp: i32,
    #[serde(default)]
    pub price_multiplier: f32,
    #[serde(default)]
    pub demand: i32,
    #[serde(default)]
    pub special_price_diff: i32,
}

fn one() -> i32 { 1 }
fn one_u64() -> u64 { 1 }
fn four() -> i32 { 4 }

impl TradeOffer {
    /// MerchantOffer.getCostA: base + max(0, floor(base * demand * priceMultiplier)) + specialPriceDiff, clamped to 1..64.
    pub fn adjusted_want(&self) -> i32 {
        let base = self.want_count;
        let extra = (base as f64 * self.demand as f64 * self.price_multiplier as f64).floor() as i32;
        (base + extra.max(0) + self.special_price_diff).clamp(1, 64)
    }
    pub fn out_of_stock(&self) -> bool { self.uses >= self.max_uses }
    pub fn update_demand(&mut self) {
        self.demand = (self.demand + self.uses - (self.max_uses - self.uses)).max(0);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TradeTemplate {
    pub want: String, pub want_count: i32,
    pub want2: Option<String>, pub want2_count: i32,
    pub give: String, pub give_count: i32,
    pub max_uses: i32, pub xp: i32, pub price_multiplier: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TradeSetResolved {
    pub amount: usize,
    pub allow_duplicates: bool,
    pub templates: Vec<TradeTemplate>,
}

#[derive(Clone, Debug, Default)]
pub struct TradeData {
    /// Keyed by "<profession>/<level>".
    pub sets: HashMap<String, TradeSetResolved>,
}

fn parse_cost(v: &Value) -> Option<(String, i32)> {
    let o = v.as_object()?;
    let id = o.get("id")?.as_str()?;
    let count = match o.get("count") { None => 1, Some(c) => c.as_i64()? as i32 };
    if !id.starts_with("minecraft:") || count < 1 { return None; }
    Some((id.to_string(), count))
}

fn parse_template(v: &Value) -> Option<TradeTemplate> {
    let o = v.as_object()?;
    // Modifier/predicate-driven trades are skipped; simple wants/gives trades are supported.
    if o.contains_key("given_item_modifier") || o.contains_key("merchant_predicate") || o.contains_key("double_trade_price_enchantments") { return None; }
    let (want, want_count) = parse_cost(o.get("wants")?)?;
    let (want2, want2_count) = match o.get("additional_wants") { None => (None, 0), Some(v) => { let (a, b) = parse_cost(v)?; (Some(a), b) } };
    let g = o.get("gives")?.as_object()?;
    let give = g.get("id")?.as_str()?.to_string();
    if !give.starts_with("minecraft:") { return None; }
    let give_count = match g.get("count") { None => 1, Some(c) => c.as_i64()? as i32 };
    if give_count < 1 { return None; }
    let max_uses = match o.get("max_uses") { None => 4, Some(c) => c.as_i64()? as i32 };
    let xp = match o.get("xp") { None => 1, Some(c) => c.as_i64()? as i32 };
    let price_multiplier = o.get("reputation_discount").and_then(Value::as_f64).unwrap_or(0.0) as f32;
    Some(TradeTemplate { want, want_count, want2, want2_count, give, give_count, max_uses: max_uses.max(1), xp: xp.max(0), price_multiplier: price_multiplier.max(0.0) })
}

impl TradeOffer {
    pub fn from_template(t: &TradeTemplate) -> Self {
        Self {
            want: t.want.clone(), want_count: t.want_count,
            want2: t.want2.clone(), want2_count: t.want2_count,
            give: t.give.clone(), give_count: t.give_count,
            max_uses: t.max_uses, uses: 0, xp: t.xp,
            price_multiplier: t.price_multiplier, demand: 0, special_price_diff: 0,
        }
    }
}

fn push_id(id: &str, tags: &HashMap<String, Vec<String>>, out: &mut Vec<String>) {
    if let Some(tag) = id.strip_prefix('#') {
        if let Some(values) = tags.get(strip_ns(tag)) {
            for v in values { push_id(v, tags, out); }
        }
    } else {
        out.push(strip_ns(id).to_string());
    }
}

fn collect_ids(v: &Value, tags: &HashMap<String, Vec<String>>, out: &mut Vec<String>) {
    match v {
        Value::String(s) => push_id(s, tags, out),
        Value::Array(a) => for item in a { collect_ids(item, tags, out); },
        Value::Object(o) => if let Some(id) = o.get("id").and_then(Value::as_str) { push_id(id, tags, out); },
        _ => {}
    }
}

impl TradeData {
    /// Build trade data from raw (path relative to data/minecraft/, JSON text) entries.
    pub fn from_json(entries: &[(String, String)]) -> Self {
        let mut templates: HashMap<String, TradeTemplate> = HashMap::new();
        let mut tags: HashMap<String, Vec<String>> = HashMap::new();
        let mut raw_sets: Vec<(String, String)> = Vec::new();
        let mut tag_values: Vec<(String, Value)> = Vec::new();
        for (path, text) in entries {
            if let Some(rest) = path.strip_prefix("villager_trade/").and_then(|p| p.strip_suffix(".json")) {
                if let Ok(v) = serde_json::from_str::<Value>(text) {
                    if let Some(t) = parse_template(&v) { templates.insert(rest.to_string(), t); }
                }
            } else if let Some(rest) = path.strip_prefix("trade_set/").and_then(|p| p.strip_suffix(".json")) {
                let rest = strip_ns(rest);
                let parts: Vec<&str> = rest.split('/').collect();
                if parts.len() == 2 {
                    if let Some(level) = parts[1].strip_prefix("level_") {
                        raw_sets.push((format!("{}/{}", parts[0], level), text.clone()));
                    } else {
                        raw_sets.push((rest.to_string(), text.clone()));
                    }
                }
            } else if let Some(rest) = path.strip_prefix("tags/villager_trade/").and_then(|p| p.strip_suffix(".json")) {
                if let Ok(v) = serde_json::from_str::<Value>(text) { tag_values.push((rest.to_string(), v)); }
            }
        }
        for (key, v) in tag_values {
            let mut ids = Vec::new();
            if let Some(values) = v.get("values") { collect_ids(values, &tags, &mut ids); }
            tags.insert(key, ids);
        }
        let mut sets = HashMap::new();
        for (key, text) in raw_sets {
            let Ok(v) = serde_json::from_str::<Value>(&text) else { continue; };
            let amount = v.get("amount").and_then(Value::as_i64).unwrap_or(1).max(0) as usize;
            let allow_duplicates = v.get("allow_duplicates").and_then(Value::as_bool).unwrap_or(false);
            let mut ids = Vec::new();
            if let Some(trades) = v.get("trades") { collect_ids(trades, &tags, &mut ids); }
            let mut seen = std::collections::HashSet::new();
            let templates: Vec<TradeTemplate> = ids.into_iter().filter(|id| seen.insert(id.clone())).filter_map(|id| templates.get(&id).cloned()).collect();
            sets.insert(key, TradeSetResolved { amount, allow_duplicates, templates });
        }
        Self { sets }
    }

    pub fn load_from_jar(path: &Path) -> Result<Self, String> {
        let file = std::fs::File::open(path).map_err(|e| format!("打开客户端 jar 失败: {e}"))?;
        let mut zip = zip::ZipArchive::new(file).map_err(|e| format!("读取客户端 jar 失败: {e}"))?;
        let mut entries: Vec<(String, String)> = Vec::new();
        for i in 0..zip.len() {
            let Ok(mut entry) = zip.by_index(i) else { continue; };
            let name = entry.name().to_string();
            let is_trade = name.starts_with("data/minecraft/villager_trade/") || name.starts_with("data/minecraft/trade_set/") || name.starts_with("data/minecraft/tags/villager_trade/");
            if !is_trade || !name.ends_with(".json") { continue; }
            let mut text = String::new();
            if entry.read_to_string(&mut text).is_ok() {
                entries.push((name.trim_start_matches("data/minecraft/").to_string(), text));
            }
        }
        Ok(Self::from_json(&entries))
    }

    pub fn roll_offers(&self, profession: &str, level: i32, rng: &mut u64) -> Vec<TradeOffer> {
        let key = format!("{profession}/{level}");
        let Some(set) = self.sets.get(&key) else { return Vec::new(); };
        let mut pool = set.templates.clone();
        let mut out = Vec::new();
        let mut attempts = 0usize;
        while out.len() < set.amount && attempts < set.amount.saturating_mul(8) + 8 && !pool.is_empty() {
            attempts += 1;
            let idx = (xorshift(rng) as usize) % pool.len();
            let t = if set.allow_duplicates { pool[idx].clone() } else { pool.remove(idx) };
            out.push(TradeOffer::from_template(&t));
        }
        out
    }
}

/// 26.4 VillagerData NEXT_LEVEL_XP_THRESHOLDS: cumulative XP required to reach the next level from `level`.
pub fn xp_to_next_level(level: i32) -> i32 {
    match level { 1 => 10, 2 => 70, 3 => 150, 4 => 250, _ => i32::MAX }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LocalVillager {
    #[serde(default)]
    pub profession: Option<String>,
    #[serde(default = "one")]
    pub level: i32,
    #[serde(default)]
    pub xp: i32,
    #[serde(default)]
    pub offers: Vec<TradeOffer>,
    #[serde(default)]
    pub last_restock: u64,
    #[serde(default)]
    pub restocks_today: i32,
    #[serde(default = "one_u64")]
    pub rng: u64,
}

impl Default for LocalVillager {
    fn default() -> Self {
        Self { profession: None, level: 1, xp: 0, offers: Vec::new(), last_restock: 0, restocks_today: 0, rng: 0x9E37_79B9_7F4A_7C15 }
    }
}

impl LocalVillager {
    pub fn new() -> Self { Self::default() }

    pub fn assign_profession(&mut self, profession: &str, data: &TradeData, seed: u64) {
        self.profession = Some(profession.to_string());
        self.level = 1; self.xp = 0; self.restocks_today = 0; self.last_restock = 0;
        self.rng = seed.max(1).wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        self.offers = data.roll_offers(profession, 1, &mut self.rng);
    }

    /// Restock at most twice per 12000-tick window and only when an offer has been used.
    pub fn maybe_restock(&mut self, game_time: u64) -> bool {
        if self.profession.is_none() { return false; }
        if self.last_restock == 0 {
            self.last_restock = game_time;
            self.restocks_today = 0;
        } else if game_time.saturating_sub(self.last_restock) > 12000 {
            self.last_restock = game_time;
            self.restocks_today = 0;
        }
        let allowed = self.restocks_today == 0 || (self.restocks_today < 2 && game_time.saturating_sub(self.last_restock) > 2400);
        if allowed && self.offers.iter().any(|o| o.uses > 0) {
            for o in &mut self.offers { o.update_demand(); o.uses = 0; }
            self.last_restock = game_time;
            self.restocks_today += 1;
            true
        } else {
            false
        }
    }

    /// Record a completed trade: increment uses, add xp and append the next level's offers on level-up.
    pub fn complete_trade(&mut self, index: usize, data: &TradeData, game_time: u64) -> bool {
        let Some(offer) = self.offers.get(index).cloned() else { return false; };
        if offer.out_of_stock() { return false; }
        self.maybe_restock(game_time);
        let Some(offer) = self.offers.get(index).cloned() else { return false; };
        if offer.out_of_stock() { return false; }
        if let Some(o) = self.offers.get_mut(index) { o.uses += 1; }
        self.xp = self.xp.saturating_add(offer.xp.max(0));
        let Some(profession) = self.profession.clone() else { return true; };
        while self.level < 5 && self.xp >= xp_to_next_level(self.level) {
            self.level += 1;
            let mut added = data.roll_offers(&profession, self.level, &mut self.rng);
            self.offers.append(&mut added);
        }
        true
    }
}

/// For a pair of payment stacks, return the count to consume from each slot when both
/// costA (adjusted), optional costB are satisfied in either slot order; None when the
/// selected offer cannot be paid or is out of stock.
pub fn match_payments(offer: &TradeOffer, pay: &[Option<(&str, i32)>; 2]) -> Option<[i32; 2]> {
    if offer.out_of_stock() { return None; }
    let cost_a = offer.adjusted_want();
    for order in 0..2 {
        let (i, j) = if order == 0 { (0usize, 1usize) } else { (1usize, 0usize) };
        let ok_a = pay[i].map(|(id, c)| id == offer.want && c >= cost_a).unwrap_or(false);
        if !ok_a { continue; }
        let ok_b = match &offer.want2 {
            None => true,
            Some(w) => pay[j].map(|(id, c)| id == w && c >= offer.want2_count).unwrap_or(false),
        };
        if ok_b {
            let mut used = [0i32; 2];
            used[i] = cost_a;
            if offer.want2.is_some() { used[j] = offer.want2_count; }
            return Some(used);
        }
    }
    None
}

pub fn trade_list_json(villager: &LocalVillager, revision: u64, container: i32, friendly: &dyn Fn(&str) -> String) -> String {
    let cost = |id: &str, count: i32| serde_json::json!({
        "id": id, "name": friendly(id), "count": count,
    });
    let offers: Vec<Value> = villager.offers.iter().map(|o| serde_json::json!({
        "costA": cost(&o.want, o.want_count),
        "costB": o.want2.as_ref().map(|w| cost(w, o.want2_count)),
        "result": { "id": o.give, "name": friendly(&o.give), "count": o.give_count },
        "outOfStock": o.out_of_stock(),
        "uses": o.uses, "maxUses": o.max_uses, "xp": o.xp,
        "demand": o.demand, "specialPriceDiff": o.special_price_diff,
        "priceMultiplier": o.price_multiplier,
        "adjustedCostA": o.adjusted_want(),
    })).collect();
    serde_json::json!({
        "revision": revision,
        "total": offers.len(),
        "container": container,
        "level": villager.level,
        "villagerXp": villager.xp,
        "showProgress": villager.level < 5,
        "canRestock": villager.offers.iter().any(|o| o.uses > 0),
        "offers": offers,
    }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> TradeData {
        let entries = vec![
            ("villager_trade/farmer/1/potato_emerald.json".to_string(), r#"{"gives":{"id":"minecraft:emerald"},"max_uses":16,"reputation_discount":0.05,"wants":{"count":26,"id":"minecraft:potato"},"xp":2}"#.to_string()),
            ("villager_trade/farmer/1/wheat_emerald.json".to_string(), r#"{"gives":{"id":"minecraft:emerald"},"max_uses":16,"reputation_discount":0.05,"wants":{"count":20,"id":"minecraft:wheat"},"xp":2}"#.to_string()),
            ("villager_trade/farmer/1/emerald_bread.json".to_string(), r#"{"gives":{"count":6,"id":"minecraft:bread"},"max_uses":16,"reputation_discount":0.05,"wants":{"count":1,"id":"minecraft:emerald"},"xp":1}"#.to_string()),
            ("villager_trade/farmer/1/complex.json".to_string(), r#"{"gives":{"id":"minecraft:emerald"},"wants":{"count":1,"id":"minecraft:potato"},"given_item_modifier":[{"type":"minecraft:set_random_dyes"}]}"#.to_string()),
            ("tags/villager_trade/farmer/level_1.json".to_string(), r#"{"values":["minecraft:farmer/1/potato_emerald","minecraft:farmer/1/wheat_emerald","minecraft:farmer/1/emerald_bread","minecraft:farmer/1/complex"]}"#.to_string()),
            ("trade_set/farmer/level_1.json".to_string(), r##"{"amount":2,"trades":"#minecraft:farmer/level_1"}"##.to_string()),
        ];
        TradeData::from_json(&entries)
    }

    #[test]
    fn simple_trades_load_skip_modifiers_and_roll_without_duplicates() {
        let d = data();
        assert_eq!(d.sets.get("farmer/1").map(|s| s.templates.len()), Some(3));
        let mut rng = 42u64;
        let offers = d.roll_offers("farmer", 1, &mut rng);
        assert_eq!(offers.len(), 2);
        assert_ne!(offers[0].want, offers[1].want);
        assert!(offers.iter().all(|o| o.give == "minecraft:emerald" || o.give == "minecraft:bread"));
    }

    #[test]
    fn price_matching_handles_both_slots_and_second_cost() {
        let a = TradeOffer { want: "minecraft:emerald".into(), want_count: 1, want2: Some("minecraft:book".into()), want2_count: 1, give: "minecraft:enchanted_book".into(), give_count: 1, max_uses: 12, uses: 0, xp: 5, price_multiplier: 0.2, demand: 0, special_price_diff: 0 };
        let p0 = Some(("minecraft:emerald", 2));
        let p1 = Some(("minecraft:book", 3));
        assert_eq!(match_payments(&a, &[p0, p1]), Some([1, 1]));
        assert_eq!(match_payments(&a, &[p1, p0]), Some([1, 1]));
        assert_eq!(match_payments(&a, &[p0, Some(("minecraft:book", 0))]), None);
        let b = TradeOffer { want2: None, want_count: 26, ..a.clone() };
        assert_eq!(match_payments(&b, &[Some(("minecraft:emerald", 30)), None]), Some([26, 0]));
    }

    #[test]
    fn demand_changes_price_and_restock_resets_uses() {
        let mut o = TradeOffer { want: "minecraft:potato".into(), want_count: 10, want2: None, want2_count: 0, give: "minecraft:emerald".into(), give_count: 1, max_uses: 16, uses: 0, xp: 2, price_multiplier: 0.05, demand: 0, special_price_diff: 0 };
        assert_eq!(o.adjusted_want(), 10);
        o.demand = 20; o.uses = 10;
        assert_eq!(o.adjusted_want(), 20); // 10 + floor(10*20*0.05)=20
        o.uses = 16; assert!(o.out_of_stock());
        o.update_demand(); assert_eq!(o.demand, 36); // 20 + uses(16) - (max_uses(16) - uses(16))
        let mut v = LocalVillager { profession: Some("farmer".into()), offers: vec![o], ..LocalVillager::default() };
        assert!(v.maybe_restock(100));
        assert_eq!(v.offers[0].uses, 0);
        assert!(!v.maybe_restock(110)); // lower bound 2400 ticks after restock
    }

    #[test]
    fn trades_level_up_append_offers_and_json_has_online_fields() {
        let d = data();
        let mut v = LocalVillager::new();
        v.assign_profession("farmer", &d, 7);
        assert_eq!(v.level, 1);
        let idx = 0;
        let want = v.offers[idx].want.clone();
        let cost = v.offers[idx].adjusted_want();
        let pay = [Some((want.as_str(), cost)), None];
        assert!(match_payments(&v.offers[idx], &pay).is_some());
        let mut v2 = v.clone();
        v2.xp = 9;
        assert!(v2.complete_trade(idx, &d, 50));
        assert_eq!(v2.level, 2); // 9 + xp (1 or 2) >= 10
        assert_eq!(v2.offers.len(), 2); // level 2 has no set in synthetic data
        let json = trade_list_json(&v2, 3, 0, &|id| id.to_string());
        let parsed: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["revision"], 3);
        assert_eq!(parsed["level"], 2);
        assert!(parsed["offers"][0]["costA"].get("id").is_some());
        assert_eq!(parsed["offers"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn jar_trade_data_loads_simple_farmer_offers() {
        let path = Path::new("D:/启动器工作区/minecraft-26.4/client.jar");
        if !path.is_file() { return; }
        let d = TradeData::load_from_jar(path).expect("load jar");
        let mut rng = 12345u64;
        let offers = d.roll_offers("farmer", 1, &mut rng);
        assert_eq!(offers.len(), 2);
        assert!(!offers[0].want.is_empty());
        assert!(d.sets.keys().filter(|k| k.ends_with("/1")).count() >= 10);
    }
}
