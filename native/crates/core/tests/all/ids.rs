use dawsha_core::ids::{IdGen, ParseIdError, SessionId};

#[test]
fn rejects_bad_text() {
    assert_eq!("x-00000000000000ff".parse::<SessionId>(), Err(ParseIdError));
    assert_eq!("s-ff".parse::<SessionId>(), Err(ParseIdError));
    assert_eq!("s-zz000000000000ff".parse::<SessionId>(), Err(ParseIdError));
    assert_eq!("s-0000000000000000".parse::<SessionId>(), Err(ParseIdError));
}

#[test]
fn generator_wraps_past_max_without_zero() {
    let mut g = IdGen::starting_after(u64::MAX);
    assert_eq!(g.next_id(), SessionId(1));
}
