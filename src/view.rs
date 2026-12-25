//! 矿图、席位、手牌与私密笔记的逐视角投影。未揭终点在所有公开表面只使用同一牌背。

use crate::{
    actions::Offer,
    cards,
    mine::GOALS,
    state::{Board, Stage},
};
use alloc::{format, vec, vec::Vec};
use plugin_sdk::abi::*;
use serde_json::{Value, json};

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
                let mut row = json!({"count": p.hand.len()});
                if !marks.is_empty() {
                    row["marks"] = json!(marks);
                }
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
            Stage::Dig => "开采矿道",
            Stage::Draft => "挑选金牌",
            Stage::Steal => "轮末偷窃",
            Stage::Rest => "轮间结算",
            Stage::Over => "三轮总分",
        };
        let mut data = json!({
            "phase_label": phase_label, "summary": self.summary,
            "mode": self.mode.name(),
            "tiles": self.tiles, "seats": rows, "draw": self.deck.len(), "discard": self.discarded,
        });
        data.as_object_mut().unwrap().retain(|key, value| {
            !value.is_null()
                && !(matches!(key.as_str(), "tiles")
                    && value.as_array().is_some_and(|a| a.is_empty()))
        });
        data
    }
    fn secrets(&self, i: usize) -> Value {
        let p = &self.players[i];
        let mut frontier = None;
        let hand: Vec<_> = p
            .hand
            .iter()
            .map(|c| {
                let mut data = json!({"card_id": c.id, "face": c.face});
                if i == self.turn && self.stage == Stage::Dig && matches!(cards::effect(c.face), cards::Effect::Path) {
                    if !p.can_build() {
                        data["blocked"] = json!(true);
                    } else {
                        let edges = frontier.get_or_insert_with(|| crate::mine::Mine::new(&self.tiles).borders());
                        data["directions"] = json!([false,true].map(|flip| crate::mine::Mine::orientation(edges,c.face,flip)));
                    }
                }
                data
            })
            .collect();
        let inspections: Vec<_> = p
            .inspected
            .iter()
            .map(|(&j, &face)| json!({"seat": self.players[j].seat.seat_no, "face": face}))
            .collect();
        let mut data = json!({"role": p.role_face, "hand": hand, "gold": p.gold, "maps": p.maps, "inspected": inspections});
        if self.stage == Stage::Draft && self.turn == i {
            data["draft"] = json!(self.draft);
        }
        data.as_object_mut().unwrap().retain(|key, value| {
            if key == "maps" && p.maps.iter().all(Option::is_none) {
                return false;
            }
            !value.as_array().is_some_and(|a| a.is_empty())
        });
        data
    }
    fn private_for(&self, who: Option<usize>, privileged: bool) -> Value {
        if let Some(i) = who {
            return self.secrets(i);
        }
        if privileged {
            return json!({"all_players": (0..self.players.len()).map(|i| self.secrets(i)).collect::<Vec<_>>(), "goals": self.goals});
        }
        json!({})
    }
    fn drawer(&self, i: usize, include_identity: bool) -> Vec<SecretEntry> {
        let p = &self.players[i];
        let mut entries = Vec::new();
        if include_identity {
            entries.push(SecretEntry {
                label: format!("{} · 本轮身份", p.seat.display_name),
                content: format!("{}，目前持有 {} 块黄金。", cards::name(p.role_face), p.gold),
                asset_id: Some(cards::asset(p.role_face, false)),
            });
        }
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
        // 矿井补给在矿图内部按需打开，和矿图共用同一份行动草稿。
        let mut panels = vec![item(StageComponent::NamedSandboxPanel {
            panel_id: "mine".into(),
        })
        .key("mine")
        .height(vh(80))
        .min_width(760)
        .width(fr(3))];
        let entries = if let Some(i) = who {
            panels.push(
                item(StageComponent::NamedSandboxPanel {
                    panel_id: "identity".into(),
                })
                .key("identity")
                .height(auto())
                .width(fr(1))
                .min_width(252)
                .max_width(340),
            );
            self.drawer(i, false)
        } else if privileged {
            (0..self.players.len())
                .flat_map(|i| self.drawer(i, true))
                .collect()
        } else {
            vec![]
        };
        let mut ui = vec![layout(row(panels))];
        if !entries.is_empty() {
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
}
