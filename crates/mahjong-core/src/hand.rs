//! 手牌视图与副露类型。
//!
//! 算法层统一以 `HandView`（暗手计数 + 副露列表）为输入，牌局状态机在 M2 复用该结构。

use serde::{Deserialize, Serialize};

use crate::tile::{Tile, TileCounts};

/// 副露类型：碰 / 点杠（明杠）/ 暗杠 / 补杠。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeldKind {
    Peng,
    GangMing,
    GangAn,
    GangBu,
}

impl MeldKind {
    pub fn is_gang(self) -> bool {
        !matches!(self, MeldKind::Peng)
    }
}

/// 一组副露。逻辑上始终占一组面子（3 张或 4 张）。
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Meld {
    pub kind: MeldKind,
    pub tile: Tile,
}

impl Meld {
    pub fn new(kind: MeldKind, tile: Tile) -> Self {
        Meld { kind, tile }
    }

    pub fn is_gang(&self) -> bool {
        self.kind.is_gang()
    }

    /// 该副露实际占用的牌张数（碰 3 张，杠 4 张）。
    pub fn tile_count(&self) -> u8 {
        if self.kind.is_gang() {
            4
        } else {
            3
        }
    }

    /// 该副露包含的所有牌（展示 / 可见牌计数用）。
    pub fn tiles(&self) -> impl Iterator<Item = Tile> {
        let n = self.tile_count();
        std::iter::repeat(self.tile).take(n as usize)
    }
}

/// 一手牌（暗手计数 + 副露）。
///
/// 逻辑层永远以 `concealed` 的牌种计数为准，展示时再展开排序。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandView {
    pub concealed: TileCounts,
    pub melds: Vec<Meld>,
}

impl HandView {
    pub fn new(concealed: TileCounts, melds: Vec<Meld>) -> Self {
        HandView { concealed, melds }
    }

    pub fn from_concealed(concealed: TileCounts) -> Self {
        HandView {
            concealed,
            melds: Vec::new(),
        }
    }

    /// 副露组数（每组占一个面子位，杠也算一组）。
    pub fn meld_count(&self) -> u8 {
        self.melds.len() as u8
    }

    /// 手牌结构张数：暗手 + 每组副露按 3 张折算。
    /// 13 表示等待/待打状态，14 表示摸牌后待打（或已和牌）。
    pub fn structural_tiles(&self) -> u16 {
        self.concealed.total() + self.meld_count() as u16 * 3
    }

    /// 手牌实际牌张数（含杠多出的第 4 张）。
    pub fn physical_tiles(&self) -> u16 {
        self.concealed.total()
            + self.melds.iter().map(|m| m.tile_count() as u16).sum::<u16>()
    }

    /// 是否拥有任意杠（贵阳捉鸡的"通行证"）。
    pub fn has_gang(&self) -> bool {
        self.melds.iter().any(|m| m.is_gang())
    }

    /// 全局可见牌计数（己方暗手 + 己方副露的实体牌）。
    pub fn visible_counts(&self) -> TileCounts {
        let mut visible = self.concealed;
        for meld in &self.melds {
            for t in meld.tiles() {
                visible.add(t);
            }
        }
        visible
    }

    /// 所有牌种（暗手 + 副露），按牌种输出，便于牌型检测。
    pub fn all_kinds(&self) -> impl Iterator<Item = Tile> + '_ {
        (0..crate::tile::KIND_COUNT as u8)
            .map(Tile)
            .filter(move |&t| self.concealed.count(t) > 0 || self.melds.iter().any(|m| m.tile == t))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tile::TileCounts;

    #[test]
    fn structural_and_physical_tiles_differ_by_gang_extra_tile() {
        let counts = TileCounts::of(&[Tile(0), Tile(1), Tile(2), Tile(3)]);
        let hand = HandView::new(
            counts,
            vec![
                Meld::new(MeldKind::Peng, Tile(4)),
                Meld::new(MeldKind::GangAn, Tile(5)),
            ],
        );
        assert_eq!(hand.meld_count(), 2);
        assert_eq!(hand.structural_tiles(), 4 + 6);
        assert_eq!(hand.physical_tiles(), 4 + 3 + 4);
        assert!(hand.has_gang());
        assert_eq!(hand.visible_counts().count(Tile(5)), 4);
        assert_eq!(hand.visible_counts().count(Tile(4)), 3);
    }
}
