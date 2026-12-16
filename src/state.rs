//! 对局状态与轮次结算。牌库、未发身份、黄金面额及私看记录只保存在权威状态中。

use crate::{
    cards::{self, GOLD, HIDDEN, Mark, Mode, ROCK_NE, ROCK_NW, Role, START},
    mine::{GOALS, Mine, ORIGIN, Tile},
};
use alloc::{
    collections::BTreeMap,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use plugin_sdk::{PluginRng, abi::*};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Card {
    pub id: String,
    pub face: u16,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Player {
    pub seat: PlayerSeatView,
    pub role_face: u16,
    pub hand: Vec<Card>,
    pub marks: Vec<Mark>,
    pub gold: u16,
    pub maps: [Option<u16>; 3],
    pub inspected: BTreeMap<usize, u16>,
}
impl Player {
    pub(crate) fn can_build(&self) -> bool {
        self.marks.iter().all(|mark| *mark == Mark::Theft)
    }
    pub(crate) fn role(&self) -> Role {
        cards::role(self.role_face)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Stage {
    Setup,
    Dig,
    Draft,
    Steal,
    Rest,
    Over,
}
impl Stage {
    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Setup => "setup",
            Self::Dig => "dig",
            Self::Draft => "draft",
            Self::Steal => "steal",
            Self::Rest => "rest",
            Self::Over => "over",
        }
    }
    pub(crate) fn roles_open(self) -> bool {
        !matches!(self, Self::Setup | Self::Dig)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Board {
    pub room: String,
    pub players: Vec<Player>,
    pub mode: Mode,
    pub stage: Stage,
    pub round: u32,
    pub turn: usize,
    pub last_digger: usize,
    pub summary: String,
    pub tiles: Vec<Tile>,
    pub goals: [u16; 3],
    pub deck: Vec<u16>,
    pub unused_roles: Vec<u16>,
    pub discarded: u16,
    pub next_id: u16,
    pub gold_deck: Vec<u8>,
    pub draft: Vec<u8>,
    pub last_thief: Option<usize>,
    pub thieves: Vec<usize>,
    pub stealable: Vec<u16>,
}

pub(crate) fn event(actor: Option<&str>, kind: &str, payload: Value) -> NewEvent {
    NewEvent {
        event_type: kind.into(),
        actor_id: actor.map(str::to_string),
        payload,
        visibility: VisibilityScope::Public,
    }
}
pub(crate) fn private(actor: &str, kind: &str, payload: Value) -> NewEvent {
    NewEvent {
        event_type: kind.into(),
        actor_id: Some(actor.into()),
        payload,
        visibility: VisibilityScope::Players {
            targets: vec![actor.into()],
        },
    }
}

impl Board {
    pub(crate) fn new(room: String, seats: Vec<PlayerSeatView>) -> Self {
        let players = seats
            .into_iter()
            .map(|seat| Player {
                seat,
                role_face: 0,
                hand: vec![],
                marks: vec![],
                gold: 0,
                maps: [None; 3],
                inspected: BTreeMap::new(),
            })
            .collect();
        Self {
            room,
            players,
            mode: Mode::Base,
            stage: Stage::Setup,
            round: 0,
            turn: 0,
            last_digger: 0,
            summary: "由首席选择本局规则。每局开采三轮。".into(),
            tiles: vec![],
            goals: [HIDDEN; 3],
            deck: vec![],
            unused_roles: vec![],
            discarded: 0,
            next_id: 0,
            gold_deck: vec![],
            draft: vec![],
            last_thief: None,
            thieves: vec![],
            stealable: vec![],
        }
    }
    pub(crate) fn actor(&self) -> &str {
        &self.players[self.turn].seat.actor_id
    }
    pub(crate) fn phase(&self) -> Phase {
        Phase {
            name: self.stage.id().into(),
            round_num: self.round,
            floor_mode: FloorMode::Sequential,
            active_speaker_id: (self.stage != Stage::Over).then(|| self.actor().into()),
        }
    }
    pub(crate) fn deal(&mut self, rng: &mut impl PluginRng, events: &mut Vec<NewEvent>) {
        let n = self.players.len();
        if self.round == 0 && self.mode == Mode::Base {
            for (v, count) in [(1, 16), (2, 8), (3, 4)] {
                self.gold_deck.extend(core::iter::repeat_n(v, count));
            }
            rng.shuffle(&mut self.gold_deck);
        }
        self.turn = if self.round == 0 {
            0
        } else {
            (self.last_digger + 1) % n
        };
        self.round += 1;
        self.stage = Stage::Dig;
        self.tiles = vec![Tile::new(ORIGIN, START)];
        self.tiles.extend(GOALS.map(|pos| Tile::new(pos, HIDDEN)));
        self.goals = [GOLD, ROCK_NE, ROCK_NW];
        rng.shuffle(&mut self.goals);
        self.deck = cards::draw_pile(self.mode);
        rng.shuffle(&mut self.deck);
        if self.mode == Mode::Expansion {
            self.deck.truncate(self.deck.len() - 10);
        }
        self.unused_roles = cards::role_pile(self.mode, n);
        rng.shuffle(&mut self.unused_roles);
        self.last_thief = None;
        self.thieves.clear();
        self.stealable.clear();
        self.draft.clear();
        self.next_id = 0;
        self.discarded = 0;
        let count = match (self.mode, n) {
            (Mode::Base, 6..=7) => 5,
            (Mode::Base, 8..) => 4,
            _ => 6,
        };
        for i in 0..n {
            let p = &mut self.players[i];
            p.role_face = self.unused_roles.pop().expect("身份牌足够");
            p.hand.clear();
            p.marks.clear();
            p.inspected.clear();
            p.maps = [None; 3];
            events.push(private(
                &p.seat.actor_id,
                "identity_dealt",
                json!({"face":p.role_face}),
            ));
            self.draw(i, count, events);
        }
        self.summary = format!(
            "第 {} 轮开矿，{} 先行。",
            self.round, self.players[self.turn].seat.display_name
        );
        events.push(event(
            None,
            "round_started",
            json!({"summary":self.summary,"round":self.round}),
        ));
    }

    pub(crate) fn draw(&mut self, who: usize, count: usize, events: &mut Vec<NewEvent>) {
        let mut ids = Vec::new();
        for _ in 0..count {
            let Some(face) = self.deck.pop() else { break };
            self.next_id += 1;
            let id = format!("r{}-c{}", self.round, self.next_id);
            ids.push(id.clone());
            self.players[who].hand.push(Card { id, face });
        }
        if !ids.is_empty() {
            events.push(private(
                &self.players[who].seat.actor_id,
                "cards_received",
                json!({"card_ids":ids}),
            ));
        }
    }

    pub(crate) fn after_turn(
        &mut self,
        found: bool,
        events: &mut Vec<NewEvent>,
    ) -> Result<(), AbiError> {
        self.last_digger = self.turn;
        let n = self.players.len();
        if !found
            && let Some(next) = (1..=n)
                .map(|d| (self.turn + d) % n)
                .find(|&i| !self.players[i].hand.is_empty())
        {
            self.turn = next;
            return Ok(());
        }
        self.summary = if found {
            "金矿已连通，亮出本轮身份。"
        } else {
            "手牌耗尽，矿道未通，亮出本轮身份。"
        }
        .into();
        let roles: Vec<_> = self
            .players
            .iter()
            .map(|p| json!({"seat":p.seat.seat_no,"role":p.role_face}))
            .collect();
        events.push(event(
            None,
            "round_revealed",
            json!({"summary":self.summary,"roles":roles,"found":found}),
        ));
        if self.mode == Mode::Base {
            self.base_rewards(found, events)?;
        } else {
            self.expansion_rewards(found, events);
        }
        Ok(())
    }

    fn base_rewards(&mut self, found: bool, events: &mut Vec<NewEvent>) -> Result<(), AbiError> {
        if found {
            let count = self
                .players
                .iter()
                .filter(|p| p.role() == Role::Miner)
                .count();
            if self.gold_deck.len() < count {
                return Err(AbiError::new("gold_supply", "金牌堆数量异常"));
            }
            self.draft = self.gold_deck.split_off(self.gold_deck.len() - count);
            self.stage = Stage::Draft;
            if self.players[self.turn].role() != Role::Miner {
                self.previous_miner();
            }
            return Ok(());
        }
        let bad = self
            .players
            .iter()
            .filter(|p| p.role() == Role::Saboteur)
            .count();
        let reward = match bad {
            1 => 4,
            2 | 3 => 3,
            4 => 2,
            _ => 0,
        };
        for i in 0..self.players.len() {
            if self.players[i].role() == Role::Saboteur {
                take_nuggets(&mut self.gold_deck, reward)?;
                self.credit(i, reward as u16, events);
            }
        }
        self.finish_round(events);
        Ok(())
    }
    fn previous_miner(&mut self) {
        let n = self.players.len();
        self.turn = (1..=n)
            .map(|d| (self.turn + n - d) % n)
            .find(|&i| self.players[i].role() == Role::Miner)
            .expect("分金时有好矮人");
    }
    pub(crate) fn pick_gold(&mut self, value: u8, events: &mut Vec<NewEvent>) {
        let index = self
            .draft
            .iter()
            .position(|&v| v == value)
            .expect("选项来自本轮分金池");
        self.draft.remove(index);
        self.credit(self.turn, value as u16, events);
        events.push(event(
            Some(self.actor()),
            "gold_chosen",
            json!({"summary":"已暗取一张金牌。"}),
        ));
        if self.draft.is_empty() {
            self.finish_round(events);
        } else {
            self.previous_miner();
        }
    }

    fn credit(&mut self, i: usize, amount: u16, events: &mut Vec<NewEvent>) {
        self.players[i].gold += amount;
        events.push(private(
            &self.players[i].seat.actor_id,
            "gold_received",
            json!({"amount":amount,"total":self.players[i].gold}),
        ));
    }

    fn expansion_rewards(&mut self, found: bool, events: &mut Vec<NewEvent>) {
        let mine = Mine::new(&self.tiles);
        let blue = found && mine.reaches_gold(Role::Blue);
        let green = found && mine.reaches_gold(Role::Green);
        let geologists = self
            .players
            .iter()
            .filter(|p| p.role() == Role::Geologist)
            .count()
            .max(1);
        let crystals = self.tiles.iter().filter(|t| cards::crystal(t.face)).count();
        // 中文存档按各队是否有可通行路线分金；陷阱排除该席，工具损坏不影响资格。
        let wins: Vec<bool> = self
            .players
            .iter()
            .map(|p| {
                !p.marks.contains(&Mark::Trap)
                    && match p.role() {
                        Role::Blue => blue,
                        Role::Green => green,
                        Role::Boss => found,
                        Role::Profiteer => true,
                        Role::Saboteur => !found,
                        Role::Geologist | Role::Miner => false,
                    }
            })
            .collect();
        let count = wins.iter().filter(|&&won| won).count();
        let share = 6u16.saturating_sub(count as u16).max(1);
        for (i, won) in wins.into_iter().enumerate() {
            let p = &self.players[i];
            let amount = if p.marks.contains(&Mark::Trap) {
                0
            } else if p.role() == Role::Geologist {
                (crystals / geologists) as u16
            } else if won {
                match p.role() {
                    Role::Boss => share.saturating_sub(1),
                    Role::Profiteer => share.saturating_sub(2),
                    _ => share,
                }
            } else {
                0
            };
            self.credit(i, amount, events);
        }
        if let Some(first) = self.last_thief {
            let n = self.players.len();
            self.thieves = (0..n)
                .map(|d| (first + d) % n)
                .filter(|&i| {
                    self.players[i].marks.contains(&Mark::Theft)
                        && !self.players[i].marks.contains(&Mark::Trap)
                })
                .rev()
                .collect();
            self.stealable = self.players.iter().map(|p| p.gold).collect();
        }
        self.next_thief(events);
    }
    fn next_thief(&mut self, events: &mut Vec<NewEvent>) {
        while let Some(who) = self.thieves.pop() {
            if self
                .stealable
                .iter()
                .enumerate()
                .any(|(i, &gold)| i != who && gold > 0)
            {
                self.turn = who;
                self.stage = Stage::Steal;
                return;
            }
        }
        self.finish_round(events);
    }
    pub(crate) fn steal(&mut self, target: Option<usize>, events: &mut Vec<NewEvent>) {
        if let Some(i) = target {
            self.stealable[i] -= 1;
            self.players[i].gold -= 1;
            self.players[self.turn].gold += 1;
            events.push(event(
                Some(self.actor()),
                "gold_stolen",
                json!({"target":self.players[i].seat.actor_id,"summary":"偷走一块黄金。"}),
            ));
        }
        self.next_thief(events);
    }
    fn finish_round(&mut self, events: &mut Vec<NewEvent>) {
        self.turn = (self.last_digger + 1) % self.players.len();
        self.stage = if self.round == 3 {
            Stage::Over
        } else {
            Stage::Rest
        };
        self.summary = format!(
            "第 {} 轮分金完毕。{}",
            self.round,
            if self.stage == Stage::Over {
                "三轮总分已揭晓。"
            } else {
                "下一轮重新分配身份与手牌。"
            }
        );
        events.push(event(
            None,
            "round_settled",
            json!({"summary":self.summary}),
        ));
    }
    pub(crate) fn victory(&self) -> Option<VictoryResult> {
        if self.stage != Stage::Over {
            return None;
        }
        let best = self.players.iter().map(|p| p.gold).max()?;
        let winners: Vec<_> = self.players.iter().filter(|p| p.gold == best).collect();
        Some(VictoryResult {
            winning_teams: vec![],
            winner_ids: winners.iter().map(|p| p.seat.actor_id.clone()).collect(),
            reason: "三轮累计黄金最多".into(),
            summary: format!(
                "{} 以 {} 块黄金获胜。",
                winners
                    .iter()
                    .map(|p| p.seat.display_name.as_str())
                    .collect::<Vec<_>>()
                    .join("、"),
                best
            ),
        })
    }
}

/// 从金牌堆中找零，保持剩余牌的相对顺序与三轮累计牌量。
fn take_nuggets(bank: &mut Vec<u8>, value: u8) -> Result<(), AbiError> {
    for threes in (0..=value / 3).rev() {
        let rest = value - 3 * threes;
        for twos in (0..=rest / 2).rev() {
            let mut need = [0, rest - 2 * twos, twos, threes];
            if (1..=3)
                .all(|v| bank.iter().filter(|&&f| f as usize == v).count() >= need[v] as usize)
            {
                bank.retain(|&v| {
                    let n = &mut need[v as usize];
                    if *n == 0 {
                        true
                    } else {
                        *n -= 1;
                        false
                    }
                });
                return Ok(());
            }
        }
    }
    Err(AbiError::new("gold_supply", "金牌堆无法支付本次金块"))
}
