//! Moving PLC inputs and outputs to other points (F10.5).

use crate::params::Args;
use crate::Ctx;
use openecraft_core::model::Project;
use openecraft_core::netlist::{connections, Netlist};
use openecraft_core::plc::moving::{self, Moved};
use openecraft_core::plc_numbering;
use serde_json::{json, Value};

pub(super) fn list(prj: &Project, a: &Args) -> Result<Value, String> {
    let card = a.str("card").map(str::trim).filter(|c| !c.is_empty());
    let places = moving::places(prj).into_iter().filter(|p| card.is_none_or(|c| p.card == c) && (!a.flag("free") || p.is_free()));
    Ok(places
        .map(|p| json!({ "point": p.name(), "card": p.card, "designation": p.designation, "address": p.address, "channel": p.channel, "signal_type": p.signal, "fail_safe": p.is_fail_safe(), "symbolic": p.symbolic, "function_text": p.text, "symbol": p.symbol, "free": p.is_free() }))
        .collect())
}

pub(super) fn run(ctx: &mut Ctx, a: &Args) -> Result<Value, String> {
    let moves = moving::moves(a.req("from"), a.req("to"))?;
    let channels = a.value("channels").is_none() || a.flag("channels");
    let before = ctx.project().clone();
    let run = |prj: &mut Project| {
        let moved = moving::move_points(prj, &moves, channels, a.flag("swap"))?;
        let mut answer = answer(prj, &moved);
        answer["parted_pairs"] = json!(moving::parted(&before, prj));
        Ok(answer)
    };
    if a.flag("dry_run") {
        return run(&mut ctx.project().clone());
    }
    crate::builtin::common::edit_unreleased(ctx, run)
}

fn answer(prj: &Project, moved: &[Moved]) -> Value {
    let ids: Vec<u64> = moved.iter().filter_map(|m| m.symbol).collect();
    let (nl, open) = (Netlist::build(prj, true), Netlist::build(prj, false));
    let outdated = plc_numbering::numbered_behind(prj, &nl, &connections(prj, &nl, &open), &ids);
    let rows: Vec<Value> = moved
        .iter()
        .map(|m| json!({ "symbol": m.symbol, "symbolic": m.symbolic, "function_text": m.text, "from": m.from, "from_address": m.from_address, "to": m.to, "to_address": m.to_address }))
        .collect();
    json!({ "moved": rows, "outdated": outdated })
}
