//! 矮人矿坑规则入口。连接确定性随机源、席位视野和无 WASI 的插件 ABI。
#![cfg_attr(not(test), no_std)]
extern crate alloc;
#[cfg(not(test))]
extern crate std;

mod actions;
mod cards;
mod mine;
mod presentation;
mod state;
#[cfg(test)]
mod tests;
mod view;

use alloc::{
    collections::{BTreeMap, BTreeSet},
    string::ToString,
    vec,
};
use plugin_sdk::{AtpPlugin, PluginRng, abi::*, export_plugin};
use serde_json::{Value, json};
use state::Board;

/// 由宿主逐次实例化的无状态矿坑裁决器。
#[derive(Default)]
pub struct Saboteur;

fn decode(data: Value) -> Result<Board, AbiError> {
    serde_json::from_value(data).map_err(|e| AbiError::new("invalid_state", e.to_string()))
}
fn encode(board: &Board) -> Result<PluginState, AbiError> {
    let identities: BTreeMap<_, _> = board
        .players
        .iter()
        .map(|p| {
            (
                p.seat.actor_id.clone(),
                PlayerIdentity {
                    role_id: (p.role_face != 0).then(|| cards::name(p.role_face).into()),
                    team_id: None,
                },
            )
        })
        .collect();
    Ok(PluginState {
        phase: board.phase(),
        identities,
        data: serde_json::to_value(board)
            .map_err(|e| AbiError::new("state_encode", e.to_string()))?,
    })
}
impl AtpPlugin for Saboteur {
    fn init_game(
        &self,
        mut input: InitGameInput,
        _rng: &mut impl PluginRng,
    ) -> Result<InitGameOutput, AbiError> {
        input.players.retain(|p| p.player_type != PlayerType::Gm);
        input.players.sort_by_key(|p| p.seat_no);
        let ids: BTreeSet<_> = input.players.iter().map(|p| &p.id).collect();
        if !(2..=12).contains(&input.players.len())
            || ids.len() != input.players.len()
            || input
                .players
                .windows(2)
                .any(|w| w[0].seat_no == w[1].seat_no)
            || input.players.iter().any(|p| {
                p.player_type == PlayerType::Npc
                    || p.seat_no == 0
                    || p.id.trim().is_empty()
                    || p.display_name.trim().is_empty()
            })
        {
            return Err(AbiError::new(
                "invalid_players",
                "需要 2 至 12 个不同的真人或 AI 席位，座号、昵称及标识必须有效",
            ));
        }
        let board = Board::new(
            input.room_id,
            input
                .players
                .into_iter()
                .map(|p| PlayerSeatView {
                    actor_id: p.id,
                    seat_no: p.seat_no,
                    display_name: p.display_name,
                })
                .collect(),
        );
        Ok(InitGameOutput {
            state: encode(&board)?,
            events: vec![state::event(
                None,
                "game_created",
                json!({"summary":board.summary}),
            )],
        })
    }
    fn project_view(&self, input: ProjectViewInput) -> Result<ProjectedView, AbiError> {
        Ok(decode(input.state.data)?.project(input.viewer))
    }
    fn project_presentation(
        &self,
        input: ProjectPresentationInput,
    ) -> Result<Option<Presentation>, AbiError> {
        Ok(presentation::project(&input.viewer, &input.step_events))
    }
    fn validate_action(&self, input: ValidateActionInput) -> Result<ValidationResult, AbiError> {
        Ok(
            match decode(input.state)?.resolve(&input.actor_id, &input.action) {
                Ok(_) => ValidationResult::Valid,
                Err(e) => ValidationResult::Invalid {
                    code: e.code,
                    message: e.message,
                    hint: None,
                },
            },
        )
    }
    fn apply_action(
        &self,
        input: ApplyActionInput,
        rng: &mut impl PluginRng,
    ) -> Result<ApplyActionOutput, AbiError> {
        let old = input.state.phase;
        let mut board = decode(input.state.data)?;
        let op = board.resolve(&input.actor_id, &input.action)?;
        let events = board.apply(op, rng)?;
        let state = encode(&board)?;
        // 牌堆耗尽后，唯一仍有手牌的席位可以连续行动，每次提交都刷新阶段序号。
        let reenter_phase = old.name == state.phase.name && old.round_num == state.phase.round_num;
        Ok(ApplyActionOutput {
            state,
            events,
            reenter_phase,
        })
    }
    fn check_victory(&self, input: CheckVictoryInput) -> Result<Option<VictoryResult>, AbiError> {
        Ok(decode(input.state)?.victory())
    }
    fn get_fallback_action(
        &self,
        input: FallbackActionInput,
    ) -> Result<Option<GameAction>, AbiError> {
        Ok(decode(input.state.data)?.fallback(&input.actor_id))
    }
    fn extract_agent_context(&self, input: ExtractAgentContextInput) -> Result<Value, AbiError> {
        Ok(decode(input.state.data)?.context(&input.viewer))
    }
}
export_plugin!(Saboteur);
