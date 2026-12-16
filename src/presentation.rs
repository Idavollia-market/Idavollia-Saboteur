//! 提交后的桌面演出。本人追踪私有手牌编号，其他视角只用公开席位及牌位作锚点。

use alloc::{string::ToString, vec::Vec};
use plugin_sdk::{CueBuilder, PresentationBuilder, abi::*};

pub(crate) fn project(viewer: &ViewerContext, events: &[GameEvent]) -> Option<Presentation> {
    let seq = events.last()?.seq;
    let tracked: Vec<_> = events
        .iter()
        // 授权全局复盘也会收到私密事件，但画面上只有公开席位。
        .find(|e| {
            e.event_type == "tracked"
                && viewer.access == ViewerAccess::Player
                && e.actor_id.as_deref() == Some(viewer.viewer_id.as_str())
        })
        .and_then(|e| e.payload["ids"].as_array())
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str())
        .collect();
    let mut batch = if events
        .iter()
        .any(|e| e.event_type == "goal_opened" || e.event_type == "round_revealed")
    {
        PresentationBuilder::queue(seq.to_string())
    } else {
        PresentationBuilder::new(seq.to_string())
    };
    for e in events {
        match e.event_type.as_str() {
            "card_played" | "discarded" => {
                let actor = e.actor_id.as_deref()?;
                let down = e.event_type == "discarded";
                let asset = e.payload["asset"].as_str().unwrap_or("back");
                let landing = e.payload["landing"].as_str().unwrap_or("discard");
                let to = if landing == "discard" {
                    BoardAnchor::pile("discard")
                } else if let Some(id) = landing.strip_prefix("seat:") {
                    BoardAnchor::seat(id)
                } else {
                    BoardAnchor::instance(landing)
                };
                let count = e.payload["count"].as_u64().unwrap_or(1) as usize;
                for i in 0..count {
                    let (subject, from) = match tracked.get(i) {
                        Some(&id) => (
                            MotionSubject::instance(id, Some(asset.into()), None),
                            BoardAnchor::instance(id),
                        ),
                        None => (MotionSubject::asset(asset, None), BoardAnchor::seat(actor)),
                    };
                    batch.push(
                        CueBuilder::new(MotionKind::Move)
                            .subject(subject)
                            .from(from)
                            .to(to.clone())
                            .face(if down { CardFace::Down } else { CardFace::Up }),
                    );
                }
            }
            "goal_opened" => {
                batch.next_group().push(
                    CueBuilder::new(MotionKind::Flip)
                        .to(BoardAnchor::instance(e.payload["landing"].as_str()?))
                        .card_asset(e.payload["asset"].as_str()?)
                        .face(CardFace::Up)
                        .title(e.payload["summary"].as_str()?)
                        .hold_ms(350),
                );
            }
            "round_revealed" => {
                batch.next_group().push(
                    CueBuilder::new(MotionKind::Phase)
                        .title("本轮亮明身份")
                        .detail(e.payload["summary"].as_str()?)
                        .hold_ms(450),
                );
            }
            _ => {}
        }
    }
    batch.build()
}
