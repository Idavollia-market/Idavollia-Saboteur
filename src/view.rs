//! 矿图、席位、手牌与私密笔记的逐视角投影。未揭终点在所有公开表面只使用同一牌背。

use crate::{
    actions::{Choice, Move, Offer, Target},
    cards::{self, HIDDEN, Mark, Mode},
    mine::{GOALS, ORIGIN, Tile},
    state::{Board, Stage},
};
use alloc::{
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use plugin_sdk::abi::*;
use serde_json::{Value, json};

fn card(art: String, label: String) -> TableCard {
    TableCard {
        asset_id: art,
        alt: label.clone(),
        caption: Some(label),
        detail: None,
        detail_placement: None,
        face_down: false,
        instance_id: None,
        pick: None,
    }
}
fn zone(
    id: impl Into<String>,
    slot: TableSlot,
    label: impl Into<String>,
    cards: Vec<TableCard>,
) -> TableZone {
    TableZone {
        id: id.into(),
        slot,
        label: label.into(),
        cards,
        when_field: None,
        count: None,
        order_field: None,
        drops: None,
        tokens: None,
    }
}

fn mine_card(t: &Tile) -> TableCard {
    let mut c = card(
        cards::asset(t.face, t.flipped),
        format!("{} {}", t.pos.label(), cards::name(t.face)),
    );
    c.detail = Some(orientation(*t));
    c.instance_id = Some(t.pos.anchor());
    c.face_down = t.face == HIDDEN;
    c
}
fn pick(
    offer: &Offer,
    field: &str,
    value: &str,
    primary: bool,
    requires: Vec<String>,
) -> TablePick {
    TablePick {
        action_type: offer.id.clone(),
        field: field.into(),
        value: json!(value),
        primary,
        requires,
        target_ids: vec![],
        await_drop: None,
        hint: None,
        confirm: Some(true),
    }
}

// 一手牌可能对应数百个合法坐标。大列表由标准操作栏的有标题选项完整呈现；
// 沙盒始终直接点矿图，小列表才另外投影成标准牌桌上的逐张候选牌。
fn table_choices(offer: &Offer) -> bool {
    offer.id != "discard" && !offer.id.starts_with("remove_") && offer.choices.len() <= 24
}

impl Board {
    fn mine_seat(&self, v: &ViewerContext) -> Option<usize> {
        if v.access != ViewerAccess::Player {
            return None;
        }
        self.players
            .iter()
            .position(|p| p.seat.actor_id == v.viewer_id)
    }
    fn public(&self) -> Value {
        let rows: Vec<_> = self
            .players
            .iter()
            .map(|p| {
                let marks: Vec<_> = p.marks.iter().map(|m| m.face()).collect();
                let mut row = json!({"count": p.hand.len(), "marks": marks});
                if self.stage.roles_open() {
                    row["role"] = json!(p.role_face);
                }
                if self.stage == Stage::Over {
                    row["score"] = json!(p.gold);
                }
                row
            })
            .collect();
        // 免装房客也从裁剪投影获得中文阶段名。
        let phase_label = match self.stage {
            Stage::Setup => "选择版本",
            Stage::Dig => "开采矿道",
            Stage::Draft => "挑选金牌",
            Stage::Steal => "轮末偷窃",
            Stage::Rest => "轮间结算",
            Stage::Over => "三轮总分",
        };
        json!({
            "phase_label": phase_label, "summary": self.summary,
            "mode": (self.stage != Stage::Setup).then(|| self.mode.name()),
            "tiles": self.tiles, "seats": rows, "draw": self.deck.len(), "discard": self.discarded,
        })
    }
    fn secrets(&self, i: usize) -> Value {
        let p = &self.players[i];
        let hand: Vec<_> = p
            .hand
            .iter()
            .map(|c| json!({"card_id":c.id,"face":c.face}))
            .collect();
        let inspections: Vec<_> = p
            .inspected
            .iter()
            .map(|(&j, &face)| json!({"seat":self.players[j].seat.seat_no,"face":face}))
            .collect();
        let mut data = json!({"role":p.role_face,"hand":hand,"gold":p.gold,"maps":p.maps,"inspected":inspections});
        if self.stage == Stage::Draft && self.turn == i {
            data["draft"] = json!(self.draft);
        }
        data
    }
    fn private_for(&self, who: Option<usize>, privileged: bool) -> Value {
        if let Some(i) = who {
            return self.secrets(i);
        }
        if privileged {
            return json!({"all_players":(0..self.players.len()).map(|i|self.secrets(i)).collect::<Vec<_>>(),"goals":self.goals});
        }
        json!({})
    }
    fn drawer(&self, i: usize) -> Vec<SecretEntry> {
        let p = &self.players[i];
        let mut entries = vec![SecretEntry {
            label: format!("{} · 本轮身份", p.seat.display_name),
            content: format!("{}，目前持有 {} 块黄金。", cards::name(p.role_face), p.gold),
            asset_id: Some(cards::asset(p.role_face, false)),
        }];
        for (j, face) in p
            .maps
            .iter()
            .enumerate()
            .filter_map(|(j, v)| v.map(|f| (j, f)))
        {
            entries.push(SecretEntry {
                label: format!("藏宝图 {}", GOALS[j].label()),
                content: cards::name(face).into(),
                asset_id: Some(cards::asset(face, false)),
            });
        }
        for (&j, &face) in &p.inspected {
            entries.push(SecretEntry {
                label: format!("侦查 · {}", self.players[j].seat.display_name),
                content: cards::name(face).into(),
                asset_id: Some(cards::asset(face, false)),
            });
        }
        entries
    }
    pub(crate) fn context(&self, viewer: &ViewerContext) -> Value {
        let who = self.mine_seat(viewer);
        let privileged = matches!(
            viewer.access,
            ViewerAccess::GameMaster
                | ViewerAccess::AuthorizedSpectator
                | ViewerAccess::AuthorizedReplay
        );
        let mut v = json!({"phase":self.stage.id(),"round_num":self.round,"viewer_id":viewer.viewer_id,
            "public_state":self.public(),"private_state":self.private_for(who,privileged)});
        if let Some(i) = who {
            let p = &self.players[i];
            if p.role_face != 0 {
                v["role_name"] = json!(cards::name(p.role_face));
            }
            v["hand_guide"] = json!(
                p.hand
                    .iter()
                    .map(|c| format!(
                        "{} {} · {}",
                        c.id,
                        cards::name(c.face),
                        cards::detail(c.face)
                    ))
                    .collect::<Vec<_>>()
            );
            v["tunnels"] = json!(
                self.tiles
                    .iter()
                    .map(|t| format!(
                        "{} {} {}",
                        t.pos.label(),
                        cards::name(t.face),
                        orientation(*t)
                    ))
                    .collect::<Vec<_>>()
            );
        }
        v
    }
    pub(crate) fn project(&self, viewer: ViewerContext) -> ProjectedView {
        let who = self.mine_seat(&viewer);
        let privileged = matches!(
            viewer.access,
            ViewerAccess::GameMaster
                | ViewerAccess::AuthorizedSpectator
                | ViewerAccess::AuthorizedReplay
        );
        let offers = if who == Some(self.turn) {
            self.offers(None)
        } else {
            vec![]
        };
        let mut ui = vec![UiDirective::NamedSandboxPanel {
            panel_id: "mine".into(),
        }];
        // 开采期在矿图下方并排摆放补给与标准操作。结算时撤掉补给，保留矿图。
        let mut row = Vec::new();
        if self.stage == Stage::Dig {
            row.push(UiDirective::NamedSandboxPanel {
                panel_id: "supplies".into(),
            });
        }
        if !offers.is_empty() {
            row.push(UiDirective::ActionBar);
        }
        if !row.is_empty() {
            ui.push(UiDirective::Row { children: row });
        }
        ui.push(self.table(who, &offers));
        if self.stage != Stage::Setup && (who.is_some() || privileged) {
            let entries = if let Some(i) = who {
                self.drawer(i)
            } else {
                (0..self.players.len())
                    .flat_map(|i| self.drawer(i))
                    .collect()
            };
            ui.push(UiDirective::SecretDrawer {
                entries,
                press_to_reveal: !privileged,
            });
        }
        ProjectedView {
            room_id: self.room.clone(),
            viewer_id: viewer.viewer_id,
            phase: self.stage.id().into(),
            phase_seq: 0,
            round_num: self.round,
            floor_mode: FloorMode::Sequential,
            active_speaker_id: self.phase().active_speaker_id,
            players: self.players.iter().map(|p| p.seat.clone()).collect(),
            public_state: self.public(),
            private_state: self.private_for(who, privileged),
            allowed_actions: offers.into_iter().map(Offer::into_allowed).collect(),
            ui_directives: ui,
        }
    }
    fn table(&self, who: Option<usize>, offers: &[Offer]) -> UiDirective {
        let seats = self
            .players
            .iter()
            .map(|p| {
                let mut badges: Vec<_> = p
                    .marks
                    .iter()
                    .map(|&m| TableBadge {
                        label: cards::name(m.face()).into(),
                        tone: if m == Mark::Theft {
                            BadgeTone::Accent
                        } else {
                            BadgeTone::Danger
                        },
                    })
                    .collect();
                if self.stage.roles_open() {
                    badges.push(TableBadge {
                        label: cards::name(p.role_face).into(),
                        tone: BadgeTone::Neutral,
                    });
                }
                TableSeat {
                    actor_id: p.seat.actor_id.clone(),
                    status: if self.stage == Stage::Over {
                        format!("{} 块黄金", p.gold)
                    } else {
                        format!("{} 张手牌", p.hand.len())
                    },
                    badges,
                    dimmed: false,
                    concealed: p.hand.len() as u32,
                    back_asset: Some("back".into()),
                    token_asset: None,
                    shown: vec![],
                    tokens: None,
                }
            })
            .collect();
        let mut zones = vec![];
        if self.stage != Stage::Setup {
            for (id, label, count) in [
                ("deck", "牌库", self.deck.len()),
                ("discard", "弃牌", self.discarded as usize),
            ] {
                let mut back = card("back".into(), label.into());
                back.face_down = true;
                let mut z = zone(
                    id,
                    TableSlot::Pile,
                    label,
                    if count > 0 { vec![back] } else { vec![] },
                );
                z.count = Some(count as u32);
                zones.push(z);
            }
            // 标准牌桌将桌心区域横向并排。入口居中，其余矿道分行放在能换行的公共牌区。
            if let Some(start) = self.tiles.iter().find(|t| t.pos == ORIGIN) {
                zones.push(zone(
                    "entrance",
                    TableSlot::Center,
                    "入口",
                    vec![mine_card(start)],
                ));
            }
            let mut board: Vec<_> = self.tiles.iter().filter(|t| t.pos != ORIGIN).collect();
            board.sort_by_key(|t| (t.pos.1, t.pos.0));
            for (y, tiles) in board
                .chunk_by(|a, b| a.pos.1 == b.pos.1)
                .map(|row| (row[0].pos.1, row))
            {
                let row = tiles.iter().map(|t| mine_card(t)).collect();
                zones.push(zone(
                    format!("row_{y}"),
                    TableSlot::Choices,
                    format!("矿图 · 第 {y} 行"),
                    row,
                ));
            }
        }
        if let Some(i) = who {
            // 宿主按手牌区而非单张牌换行；每张牌使用一个区，可随窗口宽度自然排列。
            for (j, c) in self.players[i].hand.iter().enumerate() {
                let mut t = card(
                    cards::asset(c.face, false),
                    format!("{} · {}", j + 1, cards::name(c.face)),
                );
                t.detail = Some(cards::detail(c.face));
                t.instance_id = Some(c.id.clone());
                if let Some(o) = offers
                    .iter()
                    .find(|o| o.card_id.as_deref() == Some(&c.id) && table_choices(o))
                {
                    t.pick = Some(pick(o, "card_id", &c.id, true, vec![o.field.clone()]));
                }
                zones.push(zone(
                    format!("hand_{}", j + 1),
                    TableSlot::Hand,
                    format!("手牌 {}", j + 1),
                    vec![t],
                ));
            }
        }
        for o in offers.iter().filter(|o| table_choices(o)) {
            let primary = o.card_id.is_none();
            let choices = o
                .choices
                .iter()
                .map(|ch| {
                    let face = self.choice_face(ch);
                    let flipped = matches!(&ch.op,Move::Play(_,Target::Tile(t)) if t.flipped);
                    let mut c = card(cards::asset(face, flipped), ch.label.clone());
                    c.pick = Some(pick(o, &o.field, &ch.key, primary, vec![]));
                    c
                })
                .collect();
            let mut z = zone(
                format!("choices_{}", o.id),
                TableSlot::Choices,
                &o.label,
                choices,
            );
            z.when_field = Some(o.field.clone());
            zones.push(z);
        }
        UiDirective::TableScene {
            center_note: None,
            seats,
            zones,
        }
    }
    fn choice_face(&self, ch: &Choice) -> u16 {
        match &ch.op {
            Move::Start(Mode::Base) => 2411,
            Move::Start(Mode::Expansion) => 2624,
            Move::Play(i, Target::Cell(pos)) => self
                .tiles
                .iter()
                .find(|t| t.pos == *pos)
                .map_or(self.players[self.turn].hand[*i].face, |t| t.face),
            Move::Play(_, Target::Repair(_, m)) => m.face(),
            Move::Play(i, _) => self.players[self.turn].hand[*i].face,
            Move::Gold(v) => 2999 + u16::from(*v),
            Move::Steal(_) => 1904,
            _ => cards::START,
        }
    }
}
fn orientation(t: Tile) -> String {
    if t.face == HIDDEN {
        return "尚未公开".to_string();
    }
    let groups: Vec<_> = cards::passages(t.face)
        .into_iter()
        .filter(|&g| g != 0)
        .map(|g| {
            let ports = if t.flipped {
                ((g << 2) | (g >> 2)) & 15
            } else {
                g
            };
            [
                (cards::N, "上"),
                (cards::E, "右"),
                (cards::S, "下"),
                (cards::W, "左"),
            ]
            .into_iter()
            .filter(|(d, _)| ports & d != 0)
            .map(|(_, s)| s)
            .collect::<Vec<_>>()
            .join("—")
        })
        .collect();
    format!(
        "{} · {}",
        if t.flipped { "倒放" } else { "正放" },
        groups.join(" / ")
    )
}
