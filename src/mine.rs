//! 矿道连通判定。按出口而非整张牌搜索，使跨桥、独立弯道与死路保留各自的拓扑。

use crate::cards::{self, E, GOLD, HIDDEN, N, Role, S, START, W};
use alloc::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    format,
    string::String,
    vec::Vec,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub(crate) struct Pos(pub i16, pub i16);
pub(crate) const ORIGIN: Pos = Pos(0, 0);
pub(crate) const GOALS: [Pos; 3] = [Pos(8, -2), Pos(8, 0), Pos(8, 2)];
const SIDES: [u8; 4] = [N, E, S, W];

impl Pos {
    pub(crate) fn neighbor(self, dir: u8) -> Self {
        match dir {
            N => Self(self.0, self.1 - 1),
            E => Self(self.0 + 1, self.1),
            S => Self(self.0, self.1 + 1),
            W => Self(self.0 - 1, self.1),
            _ => unreachable!(),
        }
    }
    pub(crate) fn label(self) -> String {
        format!("({},{})", self.0, self.1)
    }
    pub(crate) fn anchor(self) -> String {
        format!("cell:{},{}", self.0, self.1)
    }
    pub(crate) fn distance(self, other: Self) -> i16 {
        (self.0 - other.0).abs() + (self.1 - other.1).abs()
    }
}

fn reverse(ports: u8) -> u8 {
    ((ports << 2) | (ports >> 2)) & 15
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tile {
    pub pos: Pos,
    pub face: u16,
    pub flipped: bool,
}
impl Tile {
    pub(crate) fn new(pos: Pos, face: u16) -> Self {
        Self {
            pos,
            face,
            flipped: false,
        }
    }
    fn groups(self) -> [u8; 4] {
        let g = cards::passages(self.face);
        if self.flipped { g.map(reverse) } else { g }
    }
    pub(crate) fn priority(self, goals: &BTreeSet<Pos>) -> (i16, i16, bool, Pos) {
        let through = self
            .groups()
            .into_iter()
            .filter(|g| g.count_ones() > 1)
            .fold(0, |a, b| a | b);
        let distance = goals
            .iter()
            .map(|g| self.pos.distance(*g))
            .min()
            .unwrap_or(0);
        let next = SIDES
            .into_iter()
            .filter(|d| through & d != 0)
            .flat_map(|d| goals.iter().map(move |g| self.pos.neighbor(d).distance(*g)))
            .min()
            .unwrap_or(99);
        (distance, next, self.flipped, self.pos)
    }
    fn ports(self) -> u8 {
        self.groups().iter().fold(0, |a, b| a | b)
    }
}

#[derive(Default)]
pub(crate) struct Border {
    fixed: u8,
    openings: u8,
    live: u8,
    goal_neighbor: bool,
    path_neighbor: bool,
}
pub(crate) struct Mine {
    tiles: BTreeMap<Pos, Tile>,
}
impl Mine {
    pub(crate) fn new(tiles: &[Tile]) -> Self {
        Self {
            tiles: tiles.iter().map(|t| (t.pos, *t)).collect(),
        }
    }

    /// 入口与所有梯子均可作为起点。只在轮末判定矿队胜负时按门色限制通行。
    pub(crate) fn reachable(&self, team: Option<Role>) -> BTreeMap<Pos, u8> {
        let mut live = BTreeMap::<Pos, u8>::new();
        let mut queue = VecDeque::new();
        for t in self
            .tiles
            .values()
            .filter(|t| t.face == START || cards::ladder(t.face))
        {
            queue.push_back((t.pos, t.ports()));
        }
        while let Some((pos, inlets)) = queue.pop_front() {
            let Some(tile) = self.tiles.get(&pos) else {
                continue;
            };
            if team.is_some() && cards::door(tile.face).is_some_and(|color| Some(color) != team) {
                continue;
            }
            let opened = tile
                .groups()
                .into_iter()
                .filter(|g| g & inlets != 0)
                .fold(0, |a, b| a | b);
            if opened == 0 {
                continue;
            }
            let seen = live.entry(pos).or_default();
            let fresh = opened & !*seen;
            *seen |= fresh;
            for dir in SIDES {
                if fresh & dir != 0 {
                    queue.push_back((pos.neighbor(dir), reverse(dir)));
                }
            }
        }
        live
    }

    /// 为同一手牌的所有候选落点共用一次搜索，暗置终点不暴露其边缘形状。
    pub(crate) fn borders(&self) -> BTreeMap<Pos, Border> {
        let live = self.reachable(None);
        let mut frontier = BTreeMap::<Pos, Border>::new();
        for tile in self.tiles.values() {
            let ports = tile.ports();
            let reached = live.get(&tile.pos).copied().unwrap_or(0);
            let goal = GOALS.contains(&tile.pos);
            for dir in SIDES {
                let pos = tile.pos.neighbor(dir);
                if self.tiles.contains_key(&pos) {
                    continue;
                }
                let edge = frontier.entry(pos).or_default();
                let toward = reverse(dir);
                edge.goal_neighbor |= goal;
                edge.path_neighbor |= !goal;
                if tile.face == HIDDEN {
                    continue;
                }
                edge.fixed |= toward;
                if ports & dir != 0 {
                    edge.openings |= toward;
                }
                if reached & dir != 0 {
                    edge.live |= toward;
                }
            }
        }
        frontier
    }

    /// 仅根据公开边界解释两种方向的接口，不读取暗置终点牌面。
    pub(crate) fn orientation(frontier: &BTreeMap<Pos, Border>, face: u16, flipped: bool) -> (u8,u8) {
        let ports = Tile {pos:ORIGIN, face, flipped}.ports();
        let reason = if !frontier.values().any(|edge| ports & edge.fixed == edge.openings) {1}
            else if frontier.values().any(|edge| Self::fits(edge, face, ports)) {0}
            else if cards::ladder(face) {2} else {3};
        (ports, reason)
    }

    fn fits(edge: &Border, face: u16, ends: u8) -> bool {
        ends & edge.fixed == edge.openings && if cards::ladder(face) {
            edge.path_neighbor && !edge.goal_neighbor
        } else { ends & edge.live != 0 }
    }

    pub(crate) fn placements(frontier: &BTreeMap<Pos, Border>, face: u16) -> Vec<Tile> {
        let mut options = Vec::new();
        let upright = Tile::new(ORIGIN, face);
        let ports = upright.ports();
        for (&pos, edge) in frontier {
            for flipped in [false, true] {
                let ends = if flipped { reverse(ports) } else { ports };
                if Self::fits(edge, face, ends) {
                    options.push(Tile { pos, face, flipped });
                }
            }
        }
        options
    }

    /// 翻开可从入口到达的终点。石头优先朝向实际来路，再尽量匹配其余相邻牌。
    pub(crate) fn reveal(tiles: &mut [Tile], hidden: &[u16; 3]) -> Vec<Tile> {
        let mut exposed = Vec::new();
        loop {
            let mine = Self::new(tiles);
            let live = mine.reachable(None);
            let mut changed = false;
            for (i, &pos) in GOALS.iter().enumerate() {
                let Some(tile) = tiles.iter_mut().find(|t| t.pos == pos && t.face == HIDDEN) else {
                    continue;
                };
                let incoming = SIDES
                    .into_iter()
                    .filter(|&d| live.get(&pos.neighbor(d)).copied().unwrap_or(0) & reverse(d) != 0)
                    .fold(0, |a, b| a | b);
                if incoming == 0 {
                    continue;
                }
                tile.face = hidden[i];
                let fit = |ports: u8| {
                    let matches = SIDES
                        .into_iter()
                        .filter(|&d| {
                            mine.tiles.get(&pos.neighbor(d)).is_some_and(|t| {
                                t.face != HIDDEN
                                    && (ports & d != 0) == (t.ports() & reverse(d) != 0)
                            })
                        })
                        .count();
                    ((ports & incoming).count_ones(), matches)
                };
                let ports = tile.ports();
                tile.flipped = fit(reverse(ports)) > fit(ports);
                exposed.push(*tile);
                changed = true;
            }
            if !changed {
                return exposed;
            }
        }
    }

    pub(crate) fn reaches_gold(&self, team: Role) -> bool {
        let live = self.reachable(Some(team));
        self.tiles
            .values()
            .any(|t| t.face == GOLD && live.contains_key(&t.pos))
    }
    pub(crate) fn hidden_goals(&self) -> BTreeSet<Pos> {
        self.tiles
            .values()
            .filter(|t| t.face == HIDDEN)
            .map(|t| t.pos)
            .collect()
    }
}
