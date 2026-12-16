//! 行动生成与结算。真人、离线兜底与 AI 共用同一份合法选项，坐标和手牌编号均按当前局面重新匹配。

use crate::{
    cards::{self, Effect, GOLD, HIDDEN, Mark, Mode},
    mine::{GOALS, Mine, ORIGIN, Pos, Tile},
    state::{Board, Player, Stage, event, private},
};
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use plugin_sdk::{PluginRng, abi::*};
use serde_json::{Map, Value, json};

#[derive(Clone, Debug)]
pub(crate) enum Target {
    Tile(Tile),
    Cell(Pos),
    Seat(usize),
    Repair(usize, Mark),
    Own,
}
#[derive(Clone, Debug)]
pub(crate) enum Move {
    Start(Mode),
    Play(usize, Target),
    Trade(Vec<usize>),
    Clear(Vec<usize>, Mark),
    Gold(u8),
    Steal(Option<usize>),
    Next,
}
#[derive(Clone)]
pub(crate) struct Choice {
    pub key: String,
    pub label: String,
    pub op: Move,
}
impl Choice {
    fn new(key: impl Into<String>, label: impl Into<String>, op: Move) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            op,
        }
    }
}
pub(crate) struct Offer {
    pub id: String,
    pub label: String,
    pub field: String,
    pub card_id: Option<String>,
    pub choices: Vec<Choice>,
}
impl Offer {
    fn new(id: impl Into<String>, label: impl Into<String>, choices: Vec<Choice>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            field: "option".into(),
            card_id: None,
            choices,
        }
    }
    pub(crate) fn action(&self, choice: &Choice) -> GameAction {
        let mut payload = json!({self.field.clone():choice.key});
        if let Some(card) = &self.card_id {
            payload["card_id"] = json!(card);
        }
        GameAction {
            action_type: self.id.clone(),
            payload,
            client_req_id: None,
            expected_phase_seq: None,
        }
    }
    pub(crate) fn into_allowed(self) -> AllowedAction {
        // 点选牌位已生成，把候选字符串直接移入 Schema。矿图变大时避免反复序列化整棵选项树。
        let placement = matches!(
            self.choices.first().map(|c| &c.op),
            Some(Move::Play(_, Target::Tile(_)))
        );
        let mut field_schema = json!({
            "type": "string",
            "title": if placement { "矿道坐标与方向" } else { &self.label },
        });
        if placement {
            field_schema["enum"] = Value::Array(
                self.choices
                    .into_iter()
                    .map(|c| Value::String(c.key))
                    .collect(),
            );
        } else {
            field_schema["oneOf"] = Value::Array(
                self.choices
                    .into_iter()
                    .map(|c| {
                        Value::Object(Map::from_iter([
                            ("const".into(), Value::String(c.key)),
                            ("title".into(), Value::String(c.label)),
                        ]))
                    })
                    .collect(),
            );
        }
        let mut required = vec![Value::String(self.field.clone())];
        let mut props = Map::new();
        props.insert(self.field, field_schema);
        if let Some(card) = self.card_id {
            props.insert(
                "card_id".into(),
                json!({"type":"string","title":"所选手牌","enum":[card]}),
            );
            required.push(Value::String("card_id".into()));
        }
        let mut schema = json!({"type":"object", "additionalProperties":false});
        schema["required"] = Value::Array(required);
        schema["properties"] = Value::Object(props);
        AllowedAction {
            action_type: self.id,
            label: self.label,
            payload_schema: schema,
        }
    }
}

impl Board {
    /// 只在需要生成该席位行动时枚举边界；验证单个动作时跳过无关牌型。
    pub(crate) fn offers(&self, only: Option<&str>) -> Vec<Offer> {
        let mut out = Vec::new();
        let want = |id: &str| only.is_none_or(|key| key == id);
        let p = &self.players[self.turn];
        match self.stage {
            Stage::Setup if want("choose_mode") => {
                let mut choices = vec![];
                if (3..=10).contains(&self.players.len()) {
                    choices.push(Choice::new("base", "基础版", Move::Start(Mode::Base)));
                }
                choices.push(Choice::new(
                    "expansion",
                    "二代扩展",
                    Move::Start(Mode::Expansion),
                ));
                out.push(Offer::new("choose_mode", "选择版本", choices));
            }
            Stage::Dig => {
                let mine = Mine::new(&self.tiles);
                let mut frontier = None;
                let goals = mine.hidden_goals();
                for (slot, card) in p.hand.iter().enumerate() {
                    let id = format!("play_{}", slot + 1);
                    if !want(&id) {
                        continue;
                    }
                    let mut choices = vec![];
                    match cards::effect(card.face) {
                        Effect::Path if p.can_build() => {
                            let mut tiles = Mine::placements(
                                frontier.get_or_insert_with(|| mine.borders()),
                                card.face,
                            );
                            // 兜底只读取首选格，其余合法落点保留坐标顺序供玩家查找。
                            let nearest = |t: &Tile| {
                                goals.iter().map(|g| t.pos.distance(*g)).min().unwrap_or(0)
                            };
                            if let Some(distance) = tiles.iter().map(nearest).min()
                                && let Some((best, _)) = tiles
                                    .iter()
                                    .enumerate()
                                    .filter(|(_, t)| nearest(t) == distance)
                                    .min_by_key(|(_, t)| t.priority(&goals))
                            {
                                tiles[..=best].rotate_right(1);
                            }
                            for t in tiles {
                                let label = format!(
                                    "{} · {}",
                                    t.pos.label(),
                                    if t.flipped { "倒放" } else { "正放" }
                                );
                                choices.push(Choice::new(
                                    label.clone(),
                                    label,
                                    Move::Play(slot, Target::Tile(t)),
                                ));
                            }
                        }
                        Effect::Map | Effect::Collapse => {
                            let map = cards::effect(card.face) == Effect::Map;
                            for t in &self.tiles {
                                if (map && t.face == HIDDEN)
                                    || (!map && t.pos != ORIGIN && !GOALS.contains(&t.pos))
                                {
                                    choices.push(Choice::new(
                                        format!("{},{}", t.pos.0, t.pos.1),
                                        format!("{} {}", cards::name(t.face), t.pos.label()),
                                        Move::Play(slot, Target::Cell(t.pos)),
                                    ));
                                }
                            }
                        }
                        Effect::Theft if !p.marks.contains(&Mark::Theft) => {
                            choices.push(Choice::new(
                                "self",
                                "放到自己面前",
                                Move::Play(slot, Target::Own),
                            ));
                        }
                        Effect::Repair(marks) => {
                            for (i, other) in self.players.iter().enumerate() {
                                for &mark in marks.iter().filter(|m| other.marks.contains(m)) {
                                    choices.push(Choice::new(
                                        format!("{}:{}", other.seat.seat_no, mark.face()),
                                        format!(
                                            "{} · 移除{}",
                                            other.seat.display_name,
                                            cards::name(mark.face())
                                        ),
                                        Move::Play(slot, Target::Repair(i, mark)),
                                    ));
                                }
                            }
                        }
                        effect => {
                            for (i, other) in self.players.iter().enumerate() {
                                let legal = match effect {
                                    Effect::Block(mark) => {
                                        i != self.turn && !other.marks.contains(&mark)
                                    }
                                    Effect::Spy | Effect::Swap => i != self.turn,
                                    Effect::Hat => !self.unused_roles.is_empty(),
                                    _ => false,
                                };
                                if legal {
                                    choices.push(Choice::new(
                                        other.seat.seat_no.to_string(),
                                        other.seat.display_name.clone(),
                                        Move::Play(slot, Target::Seat(i)),
                                    ));
                                }
                            }
                        }
                    }
                    if !choices.is_empty() {
                        out.push(Offer {
                            id,
                            label: format!("打出{}（手牌 {}）", cards::name(card.face), slot + 1),
                            field: format!("to_{}", slot + 1),
                            card_id: Some(card.id.clone()),
                            choices,
                        });
                    }
                }
                // 同一回合的合法铺路优先放到列表前端，通向暗置终点的最近格在前。
                out.sort_by_key(|offer| match &offer.choices[0].op {
                    Move::Play(_, Target::Tile(t)) => (
                        0,
                        goals.iter().map(|g| t.pos.distance(*g)).min().unwrap_or(0),
                    ),
                    _ => (1, 0),
                });
                if want("discard") {
                    let max = if self.mode == Mode::Base { 1 } else { 3 };
                    out.push(Offer::new(
                        "discard",
                        "暗弃并补牌",
                        hand_choices(p, 1, max, None),
                    ));
                }
                if self.mode == Mode::Expansion && p.hand.len() >= 2 {
                    for &mark in &p.marks {
                        let id = format!("remove_{}", mark.face());
                        if want(&id) {
                            out.push(Offer::new(
                                id,
                                format!("弃两张，移除{}", cards::name(mark.face())),
                                hand_choices(p, 2, 2, Some(mark)),
                            ));
                        }
                    }
                }
            }
            Stage::Draft if want("choose_gold") => {
                let choices = (1..=3)
                    .rev()
                    .filter(|v| self.draft.contains(v))
                    .map(|v| Choice::new(v.to_string(), format!("{v} 块黄金"), Move::Gold(v)))
                    .collect();
                out.push(Offer::new("choose_gold", "暗取一张金牌", choices));
            }
            Stage::Steal if want("take_gold") => {
                let mut choices: Vec<_> = self
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != self.turn && self.stealable[*i] > 0)
                    .map(|(i, p)| {
                        Choice::new(
                            p.seat.seat_no.to_string(),
                            p.seat.display_name.clone(),
                            Move::Steal(Some(i)),
                        )
                    })
                    .collect();
                choices.push(Choice::new("pass", "放弃偷窃", Move::Steal(None)));
                out.push(Offer::new("take_gold", "偷取一块黄金", choices));
            }
            Stage::Rest if want("next_round") => out.push(Offer::new(
                "next_round",
                "开始下一轮",
                vec![Choice::new("deal", "重新发牌", Move::Next)],
            )),
            _ => {}
        }
        out
    }
    pub(crate) fn resolve(&self, actor: &str, action: &GameAction) -> Result<Move, AbiError> {
        let error = |msg: &str| AbiError::new("illegal_action", msg);
        if self.stage == Stage::Over || actor != self.actor() {
            return Err(error("尚未轮到该席位行动"));
        }
        let offers = self.offers(Some(&action.action_type));
        let offer = offers
            .first()
            .ok_or_else(|| error("当前阶段、手牌或工具状态不允许此动作"))?;
        let fields = action
            .payload
            .as_object()
            .ok_or_else(|| error("动作参数应为对象"))?;
        if fields.len() != 1 + usize::from(offer.card_id.is_some())
            || action.payload.get("card_id").and_then(Value::as_str) != offer.card_id.as_deref()
        {
            return Err(error("请使用当前手牌与动作声明中的字段"));
        }
        let key = fields.get(&offer.field).and_then(Value::as_str);
        offer
            .choices
            .iter()
            .find(|c| Some(c.key.as_str()) == key)
            .map(|c| c.op.clone())
            .ok_or_else(|| error("所选坐标、方向、手牌组合或目标在当前局面不可用"))
    }
    pub(crate) fn fallback(&self, actor: &str) -> Option<GameAction> {
        if actor != self.actor() || self.stage == Stage::Over {
            return None;
        }
        let offers = self.offers(None);
        let offer = offers.first()?;
        Some(offer.action(offer.choices.first()?))
    }
    pub(crate) fn apply(
        &mut self,
        op: Move,
        rng: &mut impl PluginRng,
    ) -> Result<Vec<NewEvent>, AbiError> {
        let mut events = Vec::new();
        match op {
            Move::Start(mode) => {
                self.mode = mode;
                self.deal(rng, &mut events);
            }
            Move::Next => self.deal(rng, &mut events),
            Move::Gold(v) => self.pick_gold(v, &mut events),
            Move::Steal(to) => self.steal(to, &mut events),
            Move::Play(slot, target) => self.play(slot, target, &mut events)?,
            Move::Trade(slots) => self.discard(slots, None, &mut events)?,
            Move::Clear(slots, mark) => self.discard(slots, Some(mark), &mut events)?,
        }
        Ok(events)
    }

    fn discard(
        &mut self,
        slots: Vec<usize>,
        mark: Option<Mark>,
        events: &mut Vec<NewEvent>,
    ) -> Result<(), AbiError> {
        let who = self.turn;
        let n = slots.len();
        let mut ids = Vec::new();
        for slot in slots.into_iter().rev() {
            ids.push(self.players[who].hand.remove(slot).id);
        }
        let p = &mut self.players[who];
        if let Some(m) = mark {
            p.marks.retain(|x| *x != m);
            self.discarded += 1;
        }
        self.discarded += n as u16;
        self.summary = match mark {
            Some(m) => format!(
                "{} 暗弃两张，移除{}。",
                p.seat.display_name,
                cards::name(m.face())
            ),
            None => format!("{} 暗弃 {} 张牌。", p.seat.display_name, n),
        };
        events.push(private(&p.seat.actor_id, "tracked", json!({"ids":ids})));
        events.push(event(
            Some(&p.seat.actor_id),
            "discarded",
            json!({"count":n,"summary":self.summary}),
        ));
        self.draw(who, if mark.is_some() { 1 } else { n }, events);
        self.after_turn(false, events)
    }

    fn play(
        &mut self,
        slot: usize,
        target: Target,
        events: &mut Vec<NewEvent>,
    ) -> Result<(), AbiError> {
        let who = self.turn;
        let card = self.players[who].hand.remove(slot);
        let face = card.face;
        let actor = self.actor().to_string();
        let mut recipient = who;
        let mut found = false;
        let mut aim = None;
        let mut exposed = vec![];
        let mut landing = "discard".to_string();
        let mut art = cards::asset(face, false);
        let effect = cards::effect(face);
        events.push(private(&actor, "tracked", json!({"ids":[card.id]})));
        match (effect, target) {
            (Effect::Path, Target::Tile(t)) => {
                aim = Some(t.pos.label());
                landing = t.pos.anchor();
                art = cards::asset(face, t.flipped);
                self.tiles.push(t);
                exposed = Mine::reveal(&mut self.tiles, &self.goals);
                found = exposed.iter().any(|g| g.face == GOLD);
            }
            (Effect::Map, Target::Cell(pos)) => {
                let index = GOALS
                    .iter()
                    .position(|g| *g == pos)
                    .expect("地图目标为终点");
                self.players[who].maps[index] = Some(self.goals[index]);
                aim = Some(pos.label());
                events.push(private(
                    &actor,
                    "inspected",
                    json!({"face":self.goals[index],"place":pos,"summary":"已查明该终点"}),
                ));
                self.discarded += 1;
            }
            (Effect::Collapse, Target::Cell(pos)) => {
                self.tiles.retain(|t| t.pos != pos);
                self.discarded += 2;
                aim = Some(pos.label());
            }
            (Effect::Theft, Target::Own) => {
                self.players[who].marks.push(Mark::Theft);
                self.last_thief = Some(who);
                landing = format!("seat:{actor}");
            }
            (Effect::Repair(_), Target::Repair(i, mark)) => {
                self.players[i].marks.retain(|&m| m != mark);
                aim = Some(format!(
                    "{} · 移除{}",
                    self.players[i].seat.display_name,
                    cards::name(mark.face())
                ));
                self.discarded += 2;
            }
            (effect, Target::Seat(i)) => {
                aim = Some(self.players[i].seat.display_name.clone());
                match effect {
                    Effect::Block(mark) => {
                        self.players[i].marks.push(mark);
                        landing = format!("seat:{}", self.players[i].seat.actor_id);
                    }
                    Effect::Spy => {
                        let role = self.players[i].role_face;
                        self.players[who].inspected.insert(i, role);
                        events.push(private(&actor,"inspected",json!({"face":role,"target":self.players[i].seat.actor_id,"summary":"已查明该席身份"})));
                        self.discarded += 1;
                    }
                    Effect::Hat => {
                        let next = self.unused_roles.pop().expect("换帽时有剩余身份");
                        self.players[i].role_face = next;
                        for p in &mut self.players {
                            p.inspected.remove(&i);
                        }
                        events.push(private(
                            &self.players[i].seat.actor_id,
                            "identity_dealt",
                            json!({"face":next}),
                        ));
                        self.discarded += 1;
                    }
                    Effect::Swap => {
                        let mine = core::mem::take(&mut self.players[who].hand);
                        self.players[who].hand =
                            core::mem::replace(&mut self.players[i].hand, mine);
                        for seat in [i, who] {
                            let p = &self.players[seat];
                            events.push(private(
                                &p.seat.actor_id,
                                "hand_received",
                                json!({"card_ids":p.hand.iter().map(|c|&c.id).collect::<Vec<_>>()}),
                            ));
                        }
                        recipient = i;
                        self.discarded += 1;
                    }
                    _ => unreachable!("目标由合法牌型生成"),
                }
            }
            _ => unreachable!("结算与选项共用目标类型"),
        }
        self.summary = format!(
            "{} 打出{}{}。",
            self.players[who].seat.display_name,
            cards::name(face),
            aim.map(|x| format!(" · {x}")).unwrap_or_default()
        );
        events.push(event(
            Some(&actor),
            "card_played",
            json!({"asset":art,"landing":landing,"summary":self.summary}),
        ));
        for t in exposed {
            events.push(event(Some(&actor),"goal_opened",json!({"asset":cards::asset(t.face,t.flipped),"landing":t.pos.anchor(),"summary":cards::name(t.face)})));
        }
        if !found {
            self.draw(recipient, 1, events);
        }
        self.after_turn(found, events)
    }
}

fn hand_choices(p: &Player, min: usize, max: usize, mark: Option<Mark>) -> Vec<Choice> {
    fn visit(
        p: &Player,
        min: usize,
        max: usize,
        mark: Option<Mark>,
        start: usize,
        slots: &mut Vec<usize>,
        out: &mut Vec<Choice>,
    ) {
        if slots.len() >= min {
            let key = slots
                .iter()
                .map(|i| (i + 1).to_string())
                .collect::<Vec<_>>()
                .join(",");
            let label = slots
                .iter()
                .map(|&i| format!("{} {}", i + 1, cards::name(p.hand[i].face)))
                .collect::<Vec<_>>()
                .join("、");
            let op = match mark {
                Some(m) => Move::Clear(slots.clone(), m),
                None => Move::Trade(slots.clone()),
            };
            out.push(Choice::new(key, label, op));
        }
        if slots.len() < max {
            for i in start..p.hand.len() {
                slots.push(i);
                visit(p, min, max, mark, i + 1, slots, out);
                slots.pop();
            }
        }
    }
    let mut choices = vec![];
    visit(p, min, max, mark, 0, &mut vec![], &mut choices);
    choices
}
