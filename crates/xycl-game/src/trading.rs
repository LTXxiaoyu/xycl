//! 26.4 villager trading state: ClientboundMerchantOffersPacket.
//!
//! Field order follows the 26.4 network format: container id, offer list,
//! villager level, villager xp, show-progress and can-restock flags.

use crate::error::{Error, Result};
use crate::io::Reader;
use crate::items::{read_item_cost, read_item_stack, ItemStack};

const MAX_OFFERS: i32 = 4096;

/// ItemCost: item holder id plus the required stack count (components are skipped).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemCost {
    pub item_id: i32,
    pub count: i32,
}

/// One villager trade offer, including the server-side price adjustments.
#[derive(Clone, Debug, PartialEq)]
pub struct MerchantOffer {
    pub cost_a: ItemCost,
    pub result: ItemStack,
    pub cost_b: Option<ItemCost>,
    pub out_of_stock: bool,
    pub uses: i32,
    pub max_uses: i32,
    pub xp: i32,
    pub special_price_diff: i32,
    pub price_multiplier: f32,
    pub demand: i32,
}

impl MerchantOffer {
    /// First ingredient count after the server's special price adjustment (clamped at 1).
    pub fn cost_a_with_discount(&self) -> i32 {
        (self.cost_a.count + self.special_price_diff).max(1)
    }
}

/// Decoded ClientboundMerchantOffersPacket.
#[derive(Clone, Debug, PartialEq)]
pub struct MerchantOffers {
    pub container_id: i32,
    pub offers: Vec<MerchantOffer>,
    pub villager_level: i32,
    pub villager_xp: i32,
    pub show_progress: bool,
    pub can_restock: bool,
}

pub fn decode_merchant_offers(r: &mut Reader<'_>) -> Result<MerchantOffers> {
    let container_id = r.read_varint()?;
    let count = r.read_varint()?;
    if !(0..=MAX_OFFERS).contains(&count) {
        return Err(Error::Protocol(format!("bad merchant offer count {count}")));
    }
    let mut offers = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let (a_item, a_count) = read_item_cost(r)?;
        let result = read_item_stack(r)?;
        let cost_b = if r.read_bool()? {
            let (b_item, b_count) = read_item_cost(r)?;
            Some(ItemCost { item_id: b_item, count: b_count })
        } else {
            None
        };
        let out_of_stock = r.read_bool()?;
        let uses = r.read_i32()?;
        let max_uses = r.read_i32()?;
        let xp = r.read_i32()?;
        let special_price_diff = r.read_i32()?;
        let price_multiplier = r.read_f32()?;
        let demand = r.read_i32()?;
        offers.push(MerchantOffer {
            cost_a: ItemCost { item_id: a_item, count: a_count },
            result,
            cost_b,
            out_of_stock,
            uses,
            max_uses,
            xp,
            special_price_diff,
            price_multiplier,
            demand,
        });
    }
    let villager_level = r.read_varint()?;
    let villager_xp = r.read_varint()?;
    let show_progress = r.read_bool()?;
    let can_restock = r.read_bool()?;
    Ok(MerchantOffers { container_id, offers, villager_level, villager_xp, show_progress, can_restock })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::Writer;

    fn cost(w: &mut Writer, item: i32, count: i32) {
        w.varint(item);
        w.varint(count);
        w.varint(0);
    }

    fn offer(w: &mut Writer, a: (i32, i32), sell: (i32, i32), b: Option<(i32, i32)>, exhausted: bool) {
        cost(w, a.0, a.1);
        w.varint(sell.1);
        w.varint(sell.0);
        w.varint(0);
        w.varint(0);
        match b {
            Some((item, count)) => { w.bool(true); cost(w, item, count); }
            None => w.bool(false),
        }
        w.bool(exhausted);
        w.i32(1);
        w.i32(12);
        w.i32(5);
        w.i32(-2);
        w.f32(0.05);
        w.i32(4);
    }

    #[test]
    fn merchant_offers_decodes_costs_and_flags() {
        let mut w = Writer::new();
        w.varint(7);
        w.varint(2);
        offer(&mut w, (5, 3), (10, 1), None, false);
        offer(&mut w, (5, 5), (11, 2), Some((12, 1)), true);
        w.varint(3);
        w.varint(45);
        w.bool(true);
        w.bool(false);
        let buf = w.into_vec();
        let mut r = Reader::new(&buf);
        let offers = decode_merchant_offers(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        assert_eq!(offers.container_id, 7);
        assert_eq!(offers.offers.len(), 2);
        let first = &offers.offers[0];
        assert_eq!(first.cost_a, ItemCost { item_id: 5, count: 3 });
        assert_eq!(first.result, ItemStack { item_id: 10, count: 1, ..ItemStack::default() });
        assert_eq!(first.cost_b, None);
        assert!(!first.out_of_stock);
        assert_eq!((first.uses, first.max_uses, first.xp), (1, 12, 5));
        assert_eq!(first.special_price_diff, -2);
        assert_eq!(first.price_multiplier, 0.05);
        assert_eq!(first.demand, 4);
        assert_eq!(first.cost_a_with_discount(), 1);
        let second = &offers.offers[1];
        assert_eq!(second.cost_a, ItemCost { item_id: 5, count: 5 });
        assert_eq!(second.result, ItemStack { item_id: 11, count: 2, ..ItemStack::default() });
        assert_eq!(second.cost_b, Some(ItemCost { item_id: 12, count: 1 }));
        assert!(second.out_of_stock);
        assert_eq!(offers.villager_level, 3);
        assert_eq!(offers.villager_xp, 45);
        assert!(offers.show_progress);
        assert!(!offers.can_restock);
    }

    #[test]
    fn merchant_offers_rejects_absurd_count() {
        let mut w = Writer::new();
        w.varint(7);
        w.varint(100_000);
        let buf = w.into_vec();
        let mut r = Reader::new(&buf);
        let err = decode_merchant_offers(&mut r).unwrap_err().to_string();
        assert!(err.contains("bad merchant offer count"), "{err}");
    }
}