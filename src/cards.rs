//! 牌表与坑道图例。面号对应中文存档的 CardID，实体手牌另在发牌时编号。

use alloc::{format, string::String, vec::Vec};
use serde::{Deserialize, Serialize};

pub(crate) const START: u16 = 2529;
pub(crate) const GOLD: u16 = 2805;
pub(crate) const ROCK_NE: u16 = 2903;
pub(crate) const ROCK_NW: u16 = 2704;
pub(crate) const HIDDEN: u16 = 0;
pub(crate) const N: u8 = 1;
pub(crate) const E: u8 = 2;
pub(crate) const S: u8 = 4;
pub(crate) const W: u8 = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Mode {
    Base,
    Expansion,
}

impl Mode {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Base => "基础版",
            Self::Expansion => "二代扩展",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    Miner,
    Saboteur,
    Blue,
    Green,
    Boss,
    Profiteer,
    Geologist,
}

pub(crate) fn role(face: u16) -> Role {
    match face {
        2411..=2416 => Role::Miner,
        2417..=2420 | 2626..=2628 => Role::Saboteur,
        2621 => Role::Blue,
        2622 => Role::Boss,
        2623 => Role::Geologist,
        2624 => Role::Green,
        2625 => Role::Profiteer,
        _ => unreachable!("无此身份牌"),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Mark {
    Cart,
    Lamp,
    Pick,
    Trap,
    Theft,
}

impl Mark {
    pub(crate) fn face(self) -> u16 {
        match self {
            Self::Cart => 200,
            Self::Lamp => 201,
            Self::Pick => 202,
            Self::Trap => 1901,
            Self::Theft => 1904,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    Path,
    Block(Mark),
    Repair(&'static [Mark]),
    Collapse,
    Map,
    Spy,
    Hat,
    Swap,
    Theft,
}

pub(crate) fn effect(face: u16) -> Effect {
    use Mark::*;
    match face {
        200 => Effect::Block(Cart),
        201 => Effect::Block(Lamp),
        202 => Effect::Block(Pick),
        203 => Effect::Repair(&[Pick]),
        204 => Effect::Repair(&[Cart]),
        205 => Effect::Repair(&[Lamp]),
        206 => Effect::Repair(&[Lamp, Cart]),
        207 => Effect::Repair(&[Pick, Lamp]),
        208 => Effect::Repair(&[Pick, Cart]),
        209 | 1900 => Effect::Collapse,
        210 => Effect::Map,
        1901 => Effect::Block(Trap),
        1902 => Effect::Repair(&[Theft]),
        1903 => Effect::Repair(&[Trap]),
        1904 => Effect::Theft,
        1905 => Effect::Spy,
        1906 => Effect::Hat,
        1907 => Effect::Swap,
        _ => Effect::Path,
    }
}

/// 每个非零掩码表示一段独立连通的坑道，单出口表示死路。
pub(crate) fn passages(face: u16) -> [u8; 4] {
    const ALL: u8 = N | E | S | W;
    match face {
        START | GOLD | 214..=218 | 1917 => [ALL, 0, 0, 0],
        ROCK_NW => [N | W, 0, 0, 0],
        ROCK_NE => [N | E, 0, 0, 0],
        211..=213 | 1915 => [N | S, 0, 0, 0],
        219 | 1924 | 1930 => [W, 0, 0, 0],
        220..=221 | 1914 | 1918 => [E | W, 0, 0, 0],
        222 | 226..=227 | 1929 => [N | E | S, 0, 0, 0],
        223..=224 => [N | S | W, 0, 0, 0],
        225 => [E, W, 0, 0],
        228 => [E, S, W, 0],
        229 => [N, E, W, 0],
        230 | 1922 | 1931 => [S, 0, 0, 0],
        231..=233 | 235 => [N | E | W, 0, 0, 0],
        234 | 1925 | 1933 => [E | S | W, 0, 0, 0],
        236 => [N, S, 0, 0],
        237 => [N, S, W, 0],
        238 => [E, S, 0, 0],
        239 => [S, W, 0, 0],
        240..=241 | 244 | 1932 => [N | E, 0, 0, 0],
        242 | 245 | 1916 => [S | W, 0, 0, 0],
        243 | 247 | 1928 => [E | S, 0, 0, 0],
        246 | 1921 => [N | W, 0, 0, 0],
        1908 => [N | S, E | W, 0, 0],
        1909 => [N | E, S, 0, 0],
        1910 => [N | E, S | W, 0, 0],
        1911 => [N | W, S | E, 0, 0],
        1912 => [E | W, N, S, 0],
        1913 => [S | E, N, 0, 0],
        1919 => [E | W, S, 0, 0],
        1920 | 1926 => [N | S, E, 0, 0],
        1923 => [N | S | W, E, 0, 0],
        1927 => [N | S, E, W, 0],
        _ => [0; 4],
    }
}

pub(crate) fn ladder(face: u16) -> bool {
    matches!(face, 1921 | 1922 | 1924 | 1932)
}
pub(crate) fn crystal(face: u16) -> bool {
    matches!(face, 1917 | 1919 | 1923 | 1925 | 1929..=1931 | 1933)
}
pub(crate) fn door(face: u16) -> Option<Role> {
    match face {
        1914..=1916 => Some(Role::Blue),
        1918 | 1920 | 1928 => Some(Role::Green),
        _ => None,
    }
}
pub(crate) fn asset(face: u16, reversed: bool) -> String {
    if face == HIDDEN {
        return "goal_back".into();
    }
    if reversed {
        format!("f{face}_r")
    } else {
        format!("f{face}")
    }
}

pub(crate) fn name(face: u16) -> &'static str {
    match face {
        200 => "破坏矿车",
        201 => "打破矿灯",
        202 => "折断矿镐",
        203 => "修理矿镐",
        204 => "修理矿车",
        205 => "修理矿灯",
        206 => "修理灯或车",
        207 => "修理镐或灯",
        208 => "修理镐或车",
        209 | 1900 => "塌方",
        210 => "藏宝图",
        1901 => "陷阱",
        1902 => "打小手",
        1903 => "解放",
        1904 => "偷窃",
        1905 => "侦查",
        1906 => "交换帽子",
        1907 => "交换手牌",
        START => "矿井入口",
        GOLD => "金矿",
        ROCK_NE | ROCK_NW => "石头",
        HIDDEN => "未知终点",
        2411..=2416 => "好矮人",
        2417..=2420 | 2626..=2628 => "坏矮人",
        2621 => "蓝方好矮人",
        2622 => "工头",
        2623 => "地质学家",
        2624 => "绿色好矮人",
        2625 => "奸商",
        3000 => "一块黄金",
        3001 => "两块黄金",
        3002 => "三块黄金",
        1908 => "立交桥",
        1910..=1911 => "双弯道",
        f if ladder(f) => "梯道",
        f if crystal(f) => "水晶坑道",
        f if door(f) == Some(Role::Blue) => "蓝门",
        f if door(f) == Some(Role::Green) => "绿门",
        211..=213 | 220..=221 => "直道",
        214..=218 => "十字路口",
        222..=224 | 226..=227 | 231..=235 => "三岔路",
        240..=247 => "弯道",
        1909 | 1912..=1913 | 1926..=1927 => "带岔口的坑道",
        _ => "断头路",
    }
}

pub(crate) fn detail(face: u16) -> String {
    if (211..=247).contains(&face)
        || (1908..=1933).contains(&face)
        || matches!(face, START | GOLD | ROCK_NE | ROCK_NW)
    {
        let groups: Vec<String> = passages(face)
            .into_iter()
            .filter(|&g| g != 0)
            .map(|g| {
                [(N, "上"), (E, "右"), (S, "下"), (W, "左")]
                    .into_iter()
                    .filter(|(dir, _)| g & dir != 0)
                    .map(|(_, s)| s)
                    .collect::<Vec<_>>()
                    .join("—")
            })
            .collect();
        let note = if ladder(face) {
            "；与起点互通，不能紧邻终点"
        } else if crystal(face) {
            "；可见水晶 +1"
        } else if door(face).is_some() {
            "；结算时仅同色矿队可通过"
        } else {
            ""
        };
        return format!("正放：{}{note}", groups.join(" / "));
    }
    match face {
        200..=202 => "放到另一席面前，使其无法铺路；同一工具不能重复损坏。",
        203..=208 => "移除一席面前的一件匹配的损坏工具。",
        209 | 1900 => "移除一格已有坑道。起点与三个终点受保护。",
        210 => "私看一张仍暗置的终点牌。",
        1901 => "困住另一席，使其不能铺路、分金或偷金。",
        1902 => "移除一席面前的偷窃。",
        1903 => "移除一席面前的陷阱。",
        1904 => "放在自己面前，轮末可以偷一块黄金。",
        1905 => "私看另一席的当前身份。",
        1906 => "指定一席（可选自己），暗弃身份，换未发的一张。",
        1907 => "与另一席交换全部余牌，由对方补一张。",
        _ => name(face),
    }
    .into()
}

/// 按存档牌堆的实物数量展开；相同画面的重复牌在发出时分别编号。
pub(crate) fn draw_pile(mode: Mode) -> Vec<u16> {
    let mut deck = Vec::with_capacity(118);
    for face in 200..=247 {
        let count = match face {
            200..=202 | 209 => 3,
            203..=205 | 212 | 220 | 246 => 2,
            210 => 6,
            _ => 1,
        };
        deck.extend(core::iter::repeat_n(face, count));
    }
    if mode == Mode::Expansion {
        for face in 1900..=1933 {
            let count = match face {
                1901 | 1902 | 1925 => 3,
                1903 | 1904 => 4,
                1905..=1908 | 1913 => 2,
                _ => 1,
            };
            deck.extend(core::iter::repeat_n(face, count));
        }
    }
    deck
}

pub(crate) fn role_pile(mode: Mode, n: usize) -> Vec<u16> {
    if mode == Mode::Expansion {
        return alloc::vec![
            2621, 2621, 2621, 2621, 2624, 2624, 2624, 2624, 2622, 2623, 2623, 2625, 2626, 2627,
            2628
        ];
    }
    let bad = match n {
        3 | 4 => 1,
        5 | 6 => 2,
        7..=9 => 3,
        _ => 4,
    };
    let mut roles = alloc::vec![2411, 2411, 2412, 2413, 2414, 2415, 2416];
    roles.truncate(n + 1 - bad);
    roles.extend((2417..=2420).take(bad));
    roles
}
