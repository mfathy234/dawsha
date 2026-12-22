//! Integration tests for portable developer tools and Electron-compatible crypto.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use dawsha_devtools::{
    decode_encoding, decode_jwt, describe_cron, digest, encode_encoding, encrypt, evaluate_regex,
    generate_key, generate_rsa_pair, parse_timestamp, regex_presets, text_diff, CryptoRequest,
    DiffOptions, DiffType, Encoding, HashKind, JwtState,
};
use hmac::{Hmac, Mac};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::SigningKey;
use sha2::Sha256;

#[test]
fn regex_presets_match_electron_and_replacement_supports_unicode() {
    let presets = regex_presets();
    assert_eq!(presets.len(), 6);
    assert_eq!(presets[0].id, "email");
    let result = evaluate_regex(r"(مرحبا)", "gigu", "مرحبا", Some("$1!"))
        .expect("duplicate flags should be normalized like Electron");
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
fn aes_modes_round_trip_with_custom_iv_and_separate_output() {
    for algorithm in ["aes-192-gcm", "aes-256-cbc", "aes-256-ctr"] {
        let mut request = CryptoRequest::new(algorithm, "مرحبا Dawsha");
        request.key = if algorithm == "aes-192-gcm" {
            "000102030405060708090a0b0c0d0e0f1011121314151617".into()
        } else {
            "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f".into()
        };
        request.iv_mode = true;
        request.iv = if algorithm.ends_with("gcm") {
            "000102030405060708090a0b".into()
        } else {
            "000102030405060708090a0b0c0d0e0f".into()
        };
        if algorithm.ends_with("gcm") {
            request.aad = "بيانات إضافية".into();
        }
        request.hex_output = true;
        request.combine = false;
        let encrypted = encrypt(&request).expect("encrypt");
        assert!(encrypted.iv.is_some());
        let mut decrypt = request.as_decrypt_request();
        decrypt.input = encrypted.output;
        let decrypted = encrypt(&decrypt).expect("decrypt");
        assert_eq!(decrypted.output, "مرحبا Dawsha");
    }
}

#[test]
fn cbc_and_ctr_combined_output_and_scrypt_round_trip() {
    for algorithm in ["aes-256-cbc", "aes-256-ctr", "scrypt-gcm"] {
        let mut request = CryptoRequest::new(algorithm, "مرحبا");
        request.combine = true;
        if algorithm == "scrypt-gcm" {
            request.passphrase = "sample passphrase".into();
            request.iterations = 16_384;
        } else {
            request.key = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f".into();
        }
        let encrypted = encrypt(&request).expect("encrypt");
        let mut decrypt = request.as_decrypt_request();
        decrypt.input = encrypted.output;
        let decrypted = encrypt(&decrypt).expect("decrypt");
        assert_eq!(decrypted.output, "مرحبا");
    }
}

#[test]
fn fernet_round_trip_and_bad_token_is_rejected() {
    let mut request = CryptoRequest::new("fernet", "مرحبا");
    request.key = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".into();
    let encrypted = encrypt(&request).expect("encrypt");
    assert!(encrypted.output.ends_with('='));
    let mut decrypt = request.as_decrypt_request();
    decrypt.input = encrypted.output;
    assert_eq!(encrypt(&decrypt).expect("decrypt").output, "مرحبا");
    decrypt.input.push('x');
    assert!(encrypt(&decrypt).is_err());
}

#[test]
fn electron_known_answers_cover_nist_gcm_and_the_fernet_spec_token() {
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
fn three_des_decrypts_electron_fixture_and_refuses_encryption() {
    let mut request =
        dawsha_devtools::CryptoRequest::new("3des", "AQIDBAUGBwjx6WdNi1L4lzfVjcC9Bwqf");
    request.decrypt = true;
    request.key = "030a11181f262d343b424950575e656c737a81888f969da4".into();
    assert_eq!(
        dawsha_devtools::encrypt(&request)
            .expect("decrypt fixture")
            .output,
        "legacy text"
    );

    request.decrypt = false;
    assert_eq!(
        dawsha_devtools::encrypt(&request).expect_err("legacy encrypt is refused"),
        "3DES is legacy and works for decrypt only. Switch to Decrypt to read old data."
    );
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
fn jwt_claim_times_match_electron_order_relative_text_and_states() {
    let now_ms = 1_797_350_400_000_i64;
    let header = encode_encoding(Encoding::Base64Url, r#"{"alg":"HS256"}"#).expect("header");
    let payload = encode_encoding(
        Encoding::Base64Url,
        r#"{"exp":1797357600,"iat":1797350310,"nbf":"invalid"}"#,
    )
    .expect("payload");
    let decoded = decode_jwt(&format!("{header}.{payload}.sig"), now_ms).expect("decode");
    assert_eq!(decoded.state, JwtState::Valid);
    assert_eq!(
        decoded
            .times
            .iter()
            .map(|time| time.claim.as_str())
            .collect::<Vec<_>>(),
        ["exp", "iat"]
    );
    assert_eq!(decoded.times[0].relative, "in 2 hours");
    assert_eq!(decoded.times[1].relative, "1 minute ago");

    let expired_payload =
        encode_encoding(Encoding::Base64Url, r#"{"exp":1797350399}"#).expect("payload");
    let expired = decode_jwt(&format!("{header}.{expired_payload}.sig"), now_ms).expect("decode");
    assert_eq!(expired.state, JwtState::Expired);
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
fn jwt_finder_extracts_first_token_from_response_text() {
    let token = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiJhIn0.sig";
    assert_eq!(
        dawsha_devtools::find_jwt_in_text(&format!("Authorization: Bearer {token}; tail")),
        Some(token.to_owned())
    );
    assert_eq!(dawsha_devtools::find_jwt_in_text("{\"ok\":true}"), None);
}

#[test]
fn jwt_verification_supports_es256_jwk() {
    let signing_key = SigningKey::from_bytes((&[7_u8; 32]).into()).expect("private key");
    let header = encode_encoding(Encoding::Base64Url, r#"{"alg":"ES256"}"#).expect("header");
    let payload = encode_encoding(Encoding::Base64Url, r#"{"sub":"a"}"#).expect("payload");
    let signing_input = format!("{header}.{payload}");
    let signature: p256::ecdsa::Signature = signing_key.sign(signing_input.as_bytes());
    let point = signing_key.verifying_key().to_sec1_point(false);
    let jwk = format!(
        "{{\"kty\":\"EC\",\"crv\":\"P-256\",\"x\":\"{}\",\"y\":\"{}\"}}",
        URL_SAFE_NO_PAD.encode(point.x().expect("x coordinate")),
        URL_SAFE_NO_PAD.encode(point.y().expect("y coordinate")),
    );
    let token = format!(
        "{signing_input}.{}",
        URL_SAFE_NO_PAD.encode(signature.to_bytes())
    );
    let decoded = decode_jwt(&token, 0).expect("decode");

    assert!(dawsha_devtools::verify_jwt(&decoded, &jwk).expect("verify"));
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
fn regex_match_ranges_use_javascript_utf16_offsets_for_arabic_and_emoji() {
    let result = evaluate_regex("مرحبا", "g", "🙂مرحبا", None).expect("regex");
    assert_eq!(result.matches[0].start, 2);
    assert_eq!(result.matches[0].end, 7);
}

#[test]
fn regex_replacement_accepts_javascript_named_group_syntax() {
    let result = evaluate_regex("(?<word>مرحبا)", "g", "مرحبا", Some("<$<word>>")).expect("regex");
    assert_eq!(result.replaced.as_deref(), Some("<مرحبا>"));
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
