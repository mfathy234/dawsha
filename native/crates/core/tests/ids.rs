use dawsha_core::ids::{IdGen, ParseIdError, SessionId};

#[test]
fn displays_as_prefixed_hex() {
    assert_eq!(SessionId(255).to_string(), "s-00000000000000ff");
}

#[test]
fn parses_its_own_display() {
    let id = SessionId(0xdead_beef);
    assert_eq!(id.to_string().parse::<SessionId>(), Ok(id));
}

#[test]
fn rejects_bad_text() {
    assert_eq!("x-00000000000000ff".parse::<SessionId>(), Err(ParseIdError));
    assert_eq!("s-ff".parse::<SessionId>(), Err(ParseIdError));
    assert_eq!("s-zz000000000000ff".parse::<SessionId>(), Err(ParseIdError));
    assert_eq!("s-0000000000000000".parse::<SessionId>(), Err(ParseIdError));
}

#[test]
fn generator_counts_up_from_after_the_seed_and_never_gives_zero() {
    let mut g = IdGen::starting_after(0);
    assert_eq!(g.next_id(), SessionId(1));
    assert_eq!(g.next_id(), SessionId(2));
    let mut g = IdGen::starting_after(41);
    assert_eq!(g.next_id(), SessionId(42));
}

#[test]
fn generator_wraps_past_max_without_zero() {
    let mut g = IdGen::starting_after(u64::MAX);
    assert_eq!(g.next_id(), SessionId(1));
}

#[test]
fn ids_are_ordered_and_hashable() {
    use std::collections::HashSet;
    let set: HashSet<SessionId> = [SessionId(1), SessionId(1), SessionId(2)]
        .into_iter()
        .collect();
    assert_eq!(set.len(), 2);
    assert!(SessionId(1) < SessionId(2));
}
