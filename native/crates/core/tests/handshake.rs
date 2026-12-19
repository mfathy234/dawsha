use dawsha_core::handshake::{Credential, Gate, HandshakeError};

const KEY: [u8; 32] = [7u8; 32];

#[test]
fn right_credential_gets_a_new_generation_each_time() {
    let mut gate = Gate::new(Credential(KEY), 1);
    assert_eq!(gate.admit(1, &Credential(KEY)), Ok(1));
    assert_eq!(gate.admit(1, &Credential(KEY)), Ok(2));
    assert_eq!(gate.current(), 2);
}

#[test]
fn wrong_credential_is_refused_without_changing_the_generation() {
    let mut gate = Gate::new(Credential(KEY), 1);
    gate.admit(1, &Credential(KEY)).unwrap();
    let mut bad = KEY;
    bad[31] ^= 1;
    assert_eq!(
        gate.admit(1, &Credential(bad)),
        Err(HandshakeError::BadCredential)
    );
    assert_eq!(gate.current(), 1);
}

#[test]
fn unsupported_protocol_version_is_refused() {
    let mut gate = Gate::new(Credential(KEY), 2);
    assert_eq!(
        gate.admit(1, &Credential(KEY)),
        Err(HandshakeError::Version { ours: 2, theirs: 1 })
    );
    assert_eq!(gate.current(), 0);
}

#[test]
fn only_the_newest_generation_is_live() {
    let mut gate = Gate::new(Credential(KEY), 1);
    let old = gate.admit(1, &Credential(KEY)).unwrap();
    let new = gate.admit(1, &Credential(KEY)).unwrap();
    assert!(!gate.is_live(old));
    assert!(gate.is_live(new));
    assert!(!gate.is_live(0));
}

#[test]
fn credential_debug_never_prints_the_key() {
    let text = format!("{:?}", Credential(KEY));
    assert!(!text.contains('7'));
    assert_eq!(text, "Credential(..)");
}

#[test]
fn credentials_compare_in_constant_time_helper() {
    assert!(Credential(KEY).matches(&Credential(KEY)));
    assert!(!Credential(KEY).matches(&Credential([0u8; 32])));
}
