//! 牌编码。
//!
//! 规则：0..=8 万（一..九）、9..=17 筒、18..=26 条、27..=30 风、31..=33 箭。
//! 贵阳捉鸡仅使用 0..=26 共 27 种数牌（108 张）。

use serde::{Deserialize, Serialize};

/// 全部牌种数（27 数牌 + 7 字牌；本期扩展位）。
pub const KIND_COUNT: usize = 34;
/// 数牌种数（万/筒/条各 9 种）。
pub const SUITED_KINDS: usize = 27;
/// 每种牌的张数。
pub const TILE_COPIES: u8 = 4;

/// 幺鸡 = 1 条。
pub const YAO_JI: Tile = Tile(18);
/// 乌骨鸡 = 8 筒。
pub const WU_GU_JI: Tile = Tile(16);

/// 牌。值越小排序越靠前（万 < 筒 < 条 < 风 < 箭）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tile(pub u8);

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Suit {
    Wan,
    Tong,
    Tiao,
    Honor,
}

impl Suit {
    pub const fn as_str(self) -> &'static str {
        match self {
            Suit::Wan => "wan",
            Suit::Tong => "tong",
            Suit::Tiao => "tiao",
            Suit::Honor => "honor",
        }
    }
}

impl Tile {
    /// 由花色序号（0=万,1=筒,2=条）与点数（1..=9）构造。
    pub const fn from_suited(suit_index: u8, rank: u8) -> Tile {
        Tile(suit_index * 9 + (rank - 1))
    }

    pub const fn suit(self) -> Suit {
        match self.0 {
            0..=8 => Suit::Wan,
            9..=17 => Suit::Tong,
            18..=26 => Suit::Tiao,
            _ => Suit::Honor,
        }
    }

    /// 点数 1..=9（数牌）。
    pub const fn rank(self) -> u8 {
        self.0 % 9 + 1
    }

    /// 花色序号 0..=2（字牌返回 3）。
    pub const fn suit_index(self) -> u8 {
        self.0 / 9
    }

    pub const fn is_suited(self) -> bool {
        self.0 < SUITED_KINDS as u8
    }

    pub const fn is_terminal(self) -> bool {
        self.is_suited() && (self.rank() == 1 || self.rank() == 9)
    }

    pub const fn is_yao_ji(self) -> bool {
        self.0 == YAO_JI.0
    }

    pub const fn is_wu_gu_ji(self) -> bool {
        self.0 == WU_GU_JI.0
    }

    /// 中文名，如 "三万"、"一条"。
    pub fn label(self) -> String {
        const NUM: [&str; 9] = ["一", "二", "三", "四", "五", "六", "七", "八", "九"];
        if self.is_suited() {
            let suit = match self.suit() {
                Suit::Wan => "万",
                Suit::Tong => "筒",
                Suit::Tiao => "条",
                Suit::Honor => unreachable!(),
            };
            format!("{}{}", NUM[(self.rank() - 1) as usize], suit)
        } else {
            match self.0 {
                27 => "东风".into(),
                28 => "南风".into(),
                29 => "西风".into(),
                30 => "北风".into(),
                31 => "红中".into(),
                32 => "发财".into(),
                33 => "白板".into(),
                _ => format!("未知({})", self.0),
            }
        }
    }
}

/// 花色中文名（按 `suit_index`）：万 / 筒 / 条，字牌归为「字」。
/// 统一入口，避免各模块各写一份花色名表。
pub fn suit_name(suit_index: u8) -> &'static str {
    match suit_index {
        0 => "万",
        1 => "筒",
        2 => "条",
        _ => "字",
    }
}

/// 手牌/桌面计数（按牌种计数，固定长度数组，拷贝廉价）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TileCounts(pub [u8; KIND_COUNT]);

impl Default for TileCounts {
    fn default() -> Self {
        TileCounts([0; KIND_COUNT])
    }
}

impl TileCounts {
    pub fn of(tiles: &[Tile]) -> Self {
        let mut c = Self::default();
        for &t in tiles {
            c.add(t);
        }
        c
    }

    pub fn add(&mut self, t: Tile) {
        self.0[t.0 as usize] += 1;
    }

    pub fn remove(&mut self, t: Tile) {
        debug_assert!(self.0[t.0 as usize] > 0);
        self.0[t.0 as usize] -= 1;
    }

    pub fn count(&self, t: Tile) -> u8 {
        self.0[t.0 as usize]
    }

    pub fn total(&self) -> u16 {
        self.0.iter().map(|&n| n as u16).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encode_and_decode_suited_tiles() {
        assert_eq!(Tile(0).suit(), Suit::Wan);
        assert_eq!(Tile(0).rank(), 1);
        assert_eq!(Tile(8).rank(), 9);
        assert_eq!(Tile(9).suit(), Suit::Tong);
        assert_eq!(Tile(26).suit(), Suit::Tiao);
        assert_eq!(Tile(26).rank(), 9);
        assert!(Tile(26).is_suited());
        assert!(!Tile(27).is_suited());
        assert_eq!(Tile::from_suited(2, 1), YAO_JI);
        assert_eq!(Tile::from_suited(1, 8), WU_GU_JI);
    }

    #[test]
    fn chinese_labels() {
        assert_eq!(Tile::from_suited(0, 3).label(), "三万");
        assert_eq!(YAO_JI.label(), "一条");
        assert_eq!(WU_GU_JI.label(), "八筒");
        assert_eq!(Tile(31).label(), "红中");
    }

    #[test]
    fn chicken_tile_flags() {
        assert!(Tile(18).is_yao_ji());
        assert!(Tile(16).is_wu_gu_ji());
        assert!(!Tile(17).is_wu_gu_ji());
    }

    #[test]
    fn counts_roundtrip() {
        let tiles = [Tile(0), Tile(0), Tile(8), YAO_JI];
        let mut c = TileCounts::of(&tiles);
        assert_eq!(c.total(), 4);
        assert_eq!(c.count(Tile(0)), 2);
        c.remove(Tile(0));
        assert_eq!(c.count(Tile(0)), 1);
        assert_eq!(c.count(YAO_JI), 1);
    }
}
