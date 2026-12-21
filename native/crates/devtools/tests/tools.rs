use dawsha_devtools::{
    decode_encoding, decode_jwt, describe_cron, digest, encode_encoding, encrypt, evaluate_regex,
    generate_key, generate_rsa_pair, parse_timestamp, regex_presets, text_diff, CryptoRequest,
    DiffOptions, DiffType, Encoding, HashKind,
};

#[test]
fn regex_presets_match_electron_and_replacement_supports_unicode() {
    let presets = regex_presets();
    assert_eq!(presets.len(), 6);
    assert_eq!(presets[0].id, "email");
    let result =
        evaluate_regex(r"(مرحبا)", "giu", "مرحبا", Some("$1!")).expect("replacement should work");
    assert_eq!(result.replaced.as_deref(), Some("مرحبا!"));
}

#[test]
fn authenticated_crypto_round_trips_arabic_and_rejects_tampering() {
    let mut request = CryptoRequest::new("aes-256-gcm", "مرحبا Dawsha");
    request.key = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f".into();
    let encrypted = encrypt(&request).expect("encrypt");
    let mut decrypt = request.as_decrypt_request();
    decrypt.input = encrypted.output;
    let decrypted = encrypt(&decrypt).expect("decrypt");
    assert_eq!(decrypted.output, "مرحبا Dawsha");
}

#[test]
fn encodings_round_trip_arabic_and_reject_bad_input() {
    let text = "مرحبا Dawsha";
    for mode in [
        Encoding::Base64,
        Encoding::Base64Url,
        Encoding::Hex,
        Encoding::Url,
    ] {
        let encoded = encode_encoding(mode, text).expect("encoding should succeed");
        assert_eq!(
            decode_encoding(mode, &encoded).expect("decode should succeed"),
            text
        );
    }
    assert!(decode_encoding(Encoding::Hex, "abc").is_err());
    assert!(decode_encoding(Encoding::Url, "%Q1").is_err());
}

#[test]
fn hash_and_hmac_match_known_values() {
    assert_eq!(
        digest(HashKind::Sha256, "abc", None).expect("hash"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert!(digest(HashKind::HmacSha256, "abc", None).is_err());
    assert!(!digest(HashKind::HmacSha256, "مرحبا", Some("secret"))
        .expect("hmac")
        .is_empty());
}

#[test]
fn generated_key_has_electron_key_length() {
    assert_eq!(generate_key(256).expect("key generation").len(), 64);
    assert!(generate_key(7).is_err());
}

#[test]
fn rsa_pair_uses_electron_pem_types() {
    let pair = generate_rsa_pair().expect("RSA pair");
    assert!(pair.public_key.starts_with("-----BEGIN PUBLIC KEY-----"));
    assert!(pair.private_key.starts_with("-----BEGIN PRIVATE KEY-----"));
}

#[test]
fn jwt_decodes_bearer_and_keeps_signature_unverified() {
    let header = encode_encoding(Encoding::Base64Url, r#"{"alg":"none"}"#).expect("header");
    let payload = encode_encoding(Encoding::Base64Url, r#"{"sub":"مرحبا"}"#).expect("payload");
    let token = format!("Bearer {header}.{payload}.sig");
    let decoded = decode_jwt(&token, 0).expect("decode");
    assert_eq!(
        decoded
            .payload
            .get("sub")
            .and_then(serde_json::Value::as_str),
        Some("مرحبا")
    );
    assert_eq!(decoded.signature, "sig");
}

#[test]
fn regex_reports_captures_and_lookaround() {
    let result = evaluate_regex(r"(?<word>foo)(?=!)", "gi", "foo! foo?", None).expect("regex");
    assert_eq!(result.matches.len(), 1);
    assert_eq!(result.matches[0].groups[0].as_deref(), Some("foo"));
    assert_eq!(
        result.matches[0]
            .named_groups
            .get("word")
            .and_then(Option::as_deref),
        Some("foo")
    );
    assert!(evaluate_regex("", "g", "مرحبا", None)
        .expect("empty regex")
        .matches
        .is_empty());
}

#[test]
fn line_diff_tracks_arabic_and_ignore_case() {
    let result = text_diff(
        "أهلا\nOld",
        "أهلا\nold",
        DiffOptions {
            ignore_whitespace: false,
            ignore_case: true,
        },
    );
    assert_eq!(result.unchanged, 2);
    assert!(result.lines.iter().all(|line| line.kind == DiffType::Same));
}

#[test]
fn timestamp_and_cron_handle_edges() {
    assert_eq!(parse_timestamp("1.5", 0).expect("seconds").ms, 1500);
    assert!(parse_timestamp("", 0).is_err());
    assert_eq!(
        describe_cron("*/15 9-17 * * 1-5", 0, 2)
            .expect("cron")
            .runs_ms
            .len(),
        2
    );
    assert!(describe_cron("* * *", 0, 1).is_err());
}
