use super::*;

const LOW: Durability = Durability::Low;
const HIGH: Durability = Durability::High;

fn x(db: &Db, name: &'static str) -> Result<u64, Error> {
    Ok(*db.input::<_, u64>(name, &())?)
}

fn sum(db: &Db, _: u64) -> Result<u64, Error> {
    Ok(x(db, "a")? + x(db, "b")?)
}
const SUM: Query<u64, u64> = Query { name: "sum", run: sum };

fn parity(db: &Db, _: u64) -> Result<u64, Error> {
    Ok(x(db, "a")? % 2)
}
const PARITY: Query<u64, u64> = Query { name: "parity", run: parity };

fn label(db: &Db, _: u64) -> Result<String, Error> {
    Ok(format!("parity {}", db.get(&PARITY, 0)?))
}
const LABEL: Query<u64, String> = Query { name: "label", run: label };

fn base(db: &Db, _: u64) -> Result<u64, Error> {
    x(db, "a")
}
const BASE: Query<u64, u64> = Query { name: "base", run: base };
fn left(db: &Db, _: u64) -> Result<u64, Error> {
    Ok(*db.get(&BASE, 0)? + 1)
}
const LEFT: Query<u64, u64> = Query { name: "left", run: left };
fn right(db: &Db, _: u64) -> Result<u64, Error> {
    Ok(*db.get(&BASE, 0)? * 2)
}
const RIGHT: Query<u64, u64> = Query { name: "right", run: right };
fn top(db: &Db, _: u64) -> Result<u64, Error> {
    Ok(*db.get(&LEFT, 0)? + *db.get(&RIGHT, 0)?)
}
const TOP: Query<u64, u64> = Query { name: "top", run: top };

fn db_ab() -> Db {
    let mut db = Db::new();
    db.set_input("a", &(), 1u64, LOW);
    db.set_input("b", &(), 2u64, LOW);
    db
}

#[test]
fn reads_are_recorded_and_results_cached() {
    let mut db = db_ab();
    assert_eq!(*db.get(&SUM, 0).unwrap(), 3);
    assert_eq!(*db.get(&SUM, 0).unwrap(), 3);
    assert_eq!(db.recomputed("sum"), 1);
    db.set_input("b", &(), 5u64, LOW);
    assert_eq!(*db.get(&SUM, 0).unwrap(), 6);
    assert_eq!(db.recomputed("sum"), 2);
}

#[test]
fn an_equal_input_and_an_unread_input_recompute_nothing() {
    let mut db = db_ab();
    db.set_input("other", &(), 1u64, LOW);
    db.get(&PARITY, 0).unwrap();
    let rev = db.revision();
    db.set_input("a", &(), 1u64, LOW);
    assert_eq!(db.revision(), rev);
    db.set_input("other", &(), 2u64, LOW);
    db.set_input("b", &(), 9u64, LOW);
    db.get(&PARITY, 0).unwrap();
    assert_eq!(db.recomputed("parity"), 1);
}

#[test]
fn an_equal_result_stops_the_chain() {
    let mut db = db_ab();
    assert_eq!(*db.get(&LABEL, 0).unwrap(), "parity 1");
    db.set_input("a", &(), 3u64, LOW);
    assert_eq!(*db.get(&LABEL, 0).unwrap(), "parity 1");
    assert_eq!((db.recomputed("parity"), db.recomputed("label")), (2, 1));
    db.set_input("a", &(), 4u64, LOW);
    assert_eq!(*db.get(&LABEL, 0).unwrap(), "parity 0");
    assert_eq!((db.recomputed("parity"), db.recomputed("label")), (3, 2));
}

#[test]
fn a_diamond_computes_each_query_once_per_edit() {
    let mut db = db_ab();
    assert_eq!(*db.get(&TOP, 0).unwrap(), 4);
    db.set_input("a", &(), 10u64, LOW);
    assert_eq!(*db.get(&TOP, 0).unwrap(), 31);
    for name in ["base", "left", "right", "top"] {
        assert_eq!(db.recomputed(name), 2, "{name}");
    }
}

#[test]
fn reads_that_changed_with_the_data_are_followed() {
    fn pick(db: &Db, _: u64) -> Result<u64, Error> {
        x(db, if x(db, "flag")? == 0 { "a" } else { "b" })
    }
    const PICK: Query<u64, u64> = Query { name: "pick", run: pick };
    let mut db = db_ab();
    db.set_input("flag", &(), 0u64, LOW);
    assert_eq!(*db.get(&PICK, 0).unwrap(), 1);
    db.set_input("b", &(), 7u64, LOW);
    db.get(&PICK, 0).unwrap();
    assert_eq!(db.recomputed("pick"), 1);
    db.set_input("flag", &(), 1u64, LOW);
    assert_eq!(*db.get(&PICK, 0).unwrap(), 7);
    db.set_input("a", &(), 5u64, LOW);
    db.get(&PICK, 0).unwrap();
    assert_eq!(db.recomputed("pick"), 2);
}

#[test]
fn arguments_are_separate_queries() {
    fn times(db: &Db, n: u64) -> Result<u64, Error> {
        Ok(x(db, "a")? * n)
    }
    const TIMES: Query<u64, u64> = Query { name: "times", run: times };
    let db = db_ab();
    assert_eq!((*db.get(&TIMES, 2).unwrap(), *db.get(&TIMES, 3).unwrap()), (2, 3));
    assert_eq!(db.recomputed("times"), 2);
}

#[test]
fn a_cycle_is_an_error() {
    fn ping(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(*db.get(&PONG, 0)?)
    }
    fn pong(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(*db.get(&PING, 0)?)
    }
    const PING: Query<u64, u64> = Query { name: "ping", run: ping };
    const PONG: Query<u64, u64> = Query { name: "pong", run: pong };
    let db = Db::new();
    assert_eq!(db.get(&PING, 0), Err(Error::Cycle(vec!["ping", "pong"])));
    // nothing half computed stays, the engine is usable
    assert_eq!(db.get(&PONG, 0), Err(Error::Cycle(vec!["pong", "ping"])));
}

#[test]
fn a_missing_input_is_an_error() {
    let db = Db::new();
    assert_eq!(db.get(&SUM, 0), Err(Error::MissingInput("a")));
}

#[test]
fn durable_results_are_not_checked_after_a_volatile_edit() {
    fn rules(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(*db.get(&BASE_HIGH, 0)? + 1)
    }
    fn base_high(db: &Db, _: u64) -> Result<u64, Error> {
        x(db, "lib")
    }
    const RULES: Query<u64, u64> = Query { name: "rules", run: rules };
    const BASE_HIGH: Query<u64, u64> = Query { name: "base_high", run: base_high };
    let mut db = db_ab();
    db.set_input("lib", &(), 1u64, HIGH);
    db.get(&RULES, 0).unwrap();
    db.get(&SUM, 0).unwrap();

    db.set_input("a", &(), 5u64, LOW);
    let before = db.checked();
    db.get(&RULES, 0).unwrap();
    assert_eq!(db.checked(), before, "no read of the durable result was compared");
    db.get(&SUM, 0).unwrap();
    assert!(db.checked() > before, "the volatile one was");

    db.set_input("lib", &(), 2u64, HIGH);
    assert_eq!(*db.get(&RULES, 0).unwrap(), 3);
    assert_eq!(db.recomputed("rules"), 2);
}

#[test]
fn a_result_reading_a_volatile_input_is_volatile() {
    fn mixed(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(x(db, "lib")? + x(db, "a")?)
    }
    const MIXED: Query<u64, u64> = Query { name: "mixed", run: mixed };
    let mut db = db_ab();
    db.set_input("lib", &(), 1u64, HIGH);
    db.get(&MIXED, 0).unwrap();
    db.set_input("a", &(), 5u64, LOW);
    assert_eq!(*db.get(&MIXED, 0).unwrap(), 6);
}

#[test]
fn cancelling_stops_the_evaluation_and_keeps_the_cache_usable() {
    let mut db = db_ab();
    db.get(&SUM, 0).unwrap();
    let token = db.cancel_token();
    db.set_input("a", &(), 5u64, LOW);
    token.cancel();
    assert_eq!(db.get(&SUM, 0), Err(Error::Cancelled));
    db.set_cancel(Cancel::new());
    assert_eq!(*db.get(&SUM, 0).unwrap(), 7);
}

#[test]
fn a_query_that_is_cancelled_while_running_leaves_no_result() {
    fn stopper(db: &Db, _: u64) -> Result<u64, Error> {
        db.cancel_token().cancel();
        Ok(*db.get(&BASE, 0)?)
    }
    const STOPPER: Query<u64, u64> = Query { name: "stopper", run: stopper };
    let mut db = db_ab();
    assert_eq!(db.get(&STOPPER, 0), Err(Error::Cancelled));
    db.set_cancel(Cancel::new());
    assert_eq!(db.get(&STOPPER, 0), Err(Error::Cancelled));
    assert_eq!(db.recomputed("stopper"), 2, "not kept as a result");
}

#[test]
fn a_query_that_swallows_a_cancelled_child_keeps_no_result() {
    fn swallow(db: &Db, _: u64) -> Result<u64, Error> {
        db.cancel_token().cancel();
        Ok(db.get(&BASE, 0).map(|v| *v).unwrap_or(99))
    }
    const SWALLOW: Query<u64, u64> = Query { name: "swallow", run: swallow };
    let mut db = db_ab();
    assert_eq!(db.get(&SWALLOW, 0), Err(Error::Cancelled));
    db.set_cancel(Cancel::new());
    assert_eq!(db.get(&SWALLOW, 0), Err(Error::Cancelled));
    assert_eq!(db.recomputed("swallow"), 2);
}

#[test]
fn an_input_that_drops_its_durability_invalidates_readers() {
    let mut db = Db::new();
    db.set_input("a", &(), 1u64, HIGH);
    assert_eq!(*db.get(&BASE, 0).unwrap(), 1);
    db.set_input("a", &(), 2u64, LOW);
    assert_eq!(*db.get(&BASE, 0).unwrap(), 2);
}

#[test]
fn a_failed_read_is_a_dependency() {
    fn optional(db: &Db, _: u64) -> Result<u64, Error> {
        Ok(x(db, "late").unwrap_or(0))
    }
    const OPTIONAL: Query<u64, u64> = Query { name: "optional", run: optional };
    let mut db = Db::new();
    assert_eq!(*db.get(&OPTIONAL, 0).unwrap(), 0);
    db.set_input("late", &(), 7u64, HIGH);
    assert_eq!(*db.get(&OPTIONAL, 0).unwrap(), 7);
}

/// Random graphs: every query reads a few earlier nodes, chosen by the value of an
/// earlier one (so reads change with the data), and returns a small number (so equal
/// results occur). After random edits the incremental values equal a fresh database.
#[test]
fn incremental_equals_full_recompute_on_random_graphs() {
    const INPUTS: u64 = 6;
    const QUERIES: u64 = 24;

    fn node(db: &Db, n: u64) -> Result<u64, Error> {
        if n < INPUTS {
            return Ok(*db.input::<_, u64>("in", &n)?);
        }
        Ok(*db.get(&NODE, n)?)
    }
    fn body(db: &Db, n: u64) -> Result<u64, Error> {
        let first = node(db, n * 7 % n)?;
        let mut acc = first;
        for k in 0..(first % 3) + 1 {
            acc = (acc * 31 + node(db, (n * 13 + k * 5 + first) % n)?) % 5;
        }
        Ok(acc % 4)
    }
    const NODE: Query<u64, u64> = Query { name: "node", run: body };

    fn all(db: &Db) -> Vec<u64> {
        (INPUTS..INPUTS + QUERIES).map(|n| node(db, n).unwrap()).collect()
    }
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut values: Vec<u64> = (0..INPUTS).map(|_| next() % 4).collect();
    let mut db = Db::new();
    for (i, v) in values.iter().enumerate() {
        db.set_input("in", &(i as u64), *v, if i < 2 { HIGH } else { LOW });
    }
    for _ in 0..300 {
        let i = (next() % INPUTS) as usize;
        values[i] = next() % 4;
        db.set_input("in", &(i as u64), values[i], if i < 2 { HIGH } else { LOW });
        let mut fresh = Db::new();
        for (j, v) in values.iter().enumerate() {
            fresh.set_input("in", &(j as u64), *v, LOW);
        }
        assert_eq!(all(&db), all(&fresh));
    }
    assert!(db.recomputed("node") < 300 * QUERIES as usize, "incremental work stayed below full work");
}
