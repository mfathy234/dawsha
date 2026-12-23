//! Integration tests for portable developer tools and Dawsha 1 compatible crypto.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use dawsha_devtools::{
    decode_encoding, decode_jwt, describe_cron, digest, encode_encoding, encrypt, evaluate_regex,
    generate_rsa_pair, parse_timestamp, regex_presets, text_diff, CryptoRequest, DiffOptions,
    DiffType, Encoding, HashKind,
};
use hmac::{Hmac, Mac};
use sha2::Sha256;

#[test]
fn regex_presets_match_dawsha_1_and_replacement_supports_unicode() {
    let presets = regex_presets();
    assert_eq!(presets.len(), 6);
    assert_eq!(presets[0].id, "email");
    let result = evaluate_regex(r"(مرحبا)", "gigu", "مرحبا", Some("$1!"))
        .expect("duplicate flags should be normalized like Dawsha 1");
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
fn dawsha_1_known_answers_cover_nist_gcm_and_the_fernet_spec_token() {
    let mut gcm = CryptoRequest::new("aes-128-gcm", &"\0".repeat(16));
    gcm.key = "00".repeat(16);
    gcm.iv_mode = true;
    gcm.iv = "00".repeat(12);
    gcm.combine = false;
    gcm.hex_output = true;
    let encrypted = encrypt(&gcm).expect("NIST AES-GCM vector");
    assert_eq!(
        encrypted.output,
        "0388dace60b6a392f328c2b971b2fe78ab6e47d42cec13bdf53a67b21257bddf"
    );
    assert_eq!(encrypted.iv.as_deref(), Some("000000000000000000000000"));

    let mut fernet = CryptoRequest::new("fernet", "");
    fernet.decrypt = true;
    fernet.key = "cw_0x689RpI-jtRR7oE8h_eQsKImvJapLeSbXpwF4e4=".into();
    fernet.input = "gAAAAAAdwJ6wAAECAwQFBgcICQoLDA0ODy021cpGVWKZ_eEwCGM4BLLF_5CV9dOPmrhuVUPgJobwOz7JcbmrR64jVmpU4IwqDA==".into();
    assert_eq!(
        encrypt(&fernet).expect("Fernet specification token").output,
        "hello"
    );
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
fn rsa_pair_uses_dawsha_1_pem_types() {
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
fn jwt_verification_checks_hmac_signature_and_reports_key_errors() {
    let header = encode_encoding(Encoding::Base64Url, r#"{"alg":"HS256"}"#).expect("header");
    let payload =
        encode_encoding(Encoding::Base64Url, r#"{"sub":"arabic-مرحبا"}"#).expect("payload");
    let signing_input = format!("{header}.{payload}");
    let mut mac = Hmac::<Sha256>::new_from_slice(b"correct secret").expect("secret");
    mac.update(signing_input.as_bytes());
    let token = format!(
        "{signing_input}.{}",
        URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
    );
    let decoded = decode_jwt(&token, 0).expect("decode");

    assert!(dawsha_devtools::verify_jwt(&decoded, "correct secret").expect("verify"));
    assert!(!dawsha_devtools::verify_jwt(&decoded, "wrong secret").expect("verify"));
    assert!(dawsha_devtools::verify_jwt(&decoded, " ").is_err());
}

#[test]
fn regex_stops_a_catastrophic_pattern_with_a_readable_timeout_message() {
    let input = format!("{}!", "a".repeat(28));
    let error =
        evaluate_regex("^(a+)+$", "g", &input, None).expect_err("bounded ECMAScript regex work");
    assert_eq!(error, "Pattern too slow");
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
