//! The cost estimate of a compiled format: the steps of its longest way through the program
//! (a branch costs what its dearer side costs), with every path read weighted by how many
//! elements the sets it goes through may have. It is an estimate known without
//! evaluating: what a read of another block property spends is not in it, and a text or
//! list that is only known at run time adds to the steps when it is long.

use super::compile::{Op, Program};
use super::eval::{weight_of, WEIGHT_PER_STEP};
use super::functions::base_cost;
use super::sets::{element_arguments, Index, Node};

/// The estimated steps of a program. `set_size` gives, for the name of a step of a path,
/// the most elements the set of that name may have in the project (1 for what is no set):
/// reading `a.b.c` where `b` may have 40 elements costs 40 reads.
pub fn estimate(program: &Program, set_size: &dyn Fn(&str) -> u64) -> u64 {
    ops_cost(&program.ops, set_size)
}

fn ops_cost(ops: &[Op], set_size: &dyn Fn(&str) -> u64) -> u64 {
    // The cost of the way from each instruction to the end; jumps only go forward.
    let mut from = vec![0u64; ops.len() + 1];
    for at in (0..ops.len()).rev() {
        let next = from[at + 1];
        let after = |skip: usize| from[(at + 1 + skip).min(ops.len())];
        let own = match &ops[at] {
            Op::Tick => 1,
            Op::Const(v) => 1 + (weight_of(v) / WEIGHT_PER_STEP) as u64,
            Op::Load(_) => 1,
            Op::Call(name, _) => base_cost(name),
            Op::Node(node) => node_cost(node, set_size).0,
            Op::Path(steps) => steps.iter().fold(1u64, |n, s| n.saturating_mul(set_size(&s.name).max(1))) - 1,
            _ => 0,
        };
        let rest = match &ops[at] {
            Op::Jump(n) => after(*n),
            Op::JumpIfNot(n) | Op::JumpIfYes(n) | Op::ShortCircuit(_, n) | Op::Keep(n) => next.max(after(*n)),
            _ => next,
        };
        from[at] = own.saturating_add(rest);
    }
    from[0]
}

/// The steps of a path with a filter or a call of a function of sets, and the most elements
/// it gives. Each element a hop visits costs a step; what runs at each element (a filter,
/// the element arguments) is weighted by the elements it runs over.
fn node_cost(node: &Node<Vec<Op>>, set_size: &dyn Fn(&str) -> u64) -> (u64, u64) {
    match node {
        Node::Body(ops) => (ops_cost(ops, set_size), 1),
        Node::Path { parts, whole } => {
            let (mut cost, mut n) = (0u64, 1u64);
            for part in parts {
                n = n.saturating_mul(set_size(&part.name).max(1));
                cost = cost.saturating_add(n);
                match &part.index {
                    Some(Index::Filter(ops)) => cost = cost.saturating_add(n.saturating_mul(ops_cost(ops, set_size))),
                    Some(Index::Value(ops)) => cost = cost.saturating_add(ops_cost(ops, set_size)),
                    None => {}
                }
            }
            // The read of the whole path is the other way the node may go.
            if let Some(whole) = whole {
                cost = cost.max(ops_cost(whole, set_size));
            }
            (cost, n)
        }
        Node::Call { name, args } => {
            let (mut cost, n) = args.first().map_or((0, 1), |a| node_cost(a, set_size));
            cost = cost.saturating_add(n);
            let scoped = element_arguments(name);
            for (i, a) in args.iter().enumerate().skip(1) {
                let own = node_cost(a, set_size).0;
                cost = cost.saturating_add(if scoped.contains(&i) { n.saturating_mul(own) } else { own });
            }
            let size = match name.as_str() {
                "filter" | "map" | "sort" | "distinct" => n,
                _ => 1,
            };
            (cost, size)
        }
    }
}

#[cfg(test)]
mod tests;
