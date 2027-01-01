use dawsha_db::{
    connection::parse_connection_string,
    edit_apply::{EditColumn, EditInfo},
    redis_edit::RedisKind,
    redis_values::bytes_cell,
    types::Engine,
};
use serde_json::json;

#[path = "support/redis_fake.rs"]
mod redis_fake;

#[test]
fn each_type_maps_and_non_text_bytes_stay_marked() {
    for name in ["string", "hash", "list", "set", "zset", "stream"] {
        assert_eq!(RedisKind::from_name(name).name(), name);
    }
    assert_eq!(bytes_cell(&[0xff, 0xfe, 0xfd]), json!("<binary 3 bytes>"));
}

#[test]
fn all_supported_redis_types_preview_with_their_grid_columns() {
    use dawsha_db::redis_client::RedisClient;
    let server = redis_fake::FakeRedis::start().expect("start loopback fake");
    let client = RedisClient::connect(&connection(&server, true), 1_000).expect("connect to fake");
    for (key, columns) in [
        ("string-key", vec!["value"]),
        ("hash-key", vec!["field", "value"]),
        ("list-key", vec!["index", "value"]),
        ("set-key", vec!["member"]),
        ("zset-key", vec!["member", "score"]),
        ("stream-key", vec!["id", "other", "field"]),
    ] {
        let (result, _) = client.preview(key, 20).expect("preview key");
        assert_eq!(result.columns, columns, "{key}");
    }
    let (hash, _) = client.preview("hash-key", 20).expect("scan hash pages");
    assert_eq!(hash.rows, vec![vec![json!("theme"), json!("light")]]);
    let (binary, _) = client
        .preview("binary-key", 20)
        .expect("preview binary string");
    assert_eq!(binary.rows[0][0], json!("<binary 3 bytes>"));
}

fn connection(
    server: &redis_fake::FakeRedis,
    read_only: bool,
) -> dawsha_db::connection::ResolvedConnection {
    dawsha_db::connection::ResolvedConnection {
        engine: Engine::Redis,
        host: "127.0.0.1".into(),
        port: server.port,
        database: "0".into(),
        file: String::new(),
        user: String::new(),
        password: String::new(),
        ssl: false,
        read_only,
        connection_string: String::new(),
        auth_windows: false,
    }
}

fn edit_info(table: &str, kind: &str, names: &[&str]) -> EditInfo {
    EditInfo {
        schema: "db0".into(),
        table: table.into(),
        key: names.iter().map(|name| (*name).into()).collect(),
        columns: names
            .iter()
            .map(|name| EditColumn {
                name: (*name).into(),
                kind: "text".into(),
                type_name: kind.into(),
                nullable: false,
                read_only: *name == "index",
                auto: *name == "index",
                has_default: false,
            })
            .collect(),
        reason: None,
    }
}

#[test]
fn list_save_applies_deletes_update_and_insert_in_one_transaction() {
    use dawsha_db::{edit_apply::Change, redis_client::RedisClient};
    use std::{
        collections::BTreeMap,
        sync::{atomic::AtomicUsize, Arc},
    };
    let server = redis_fake::FakeRedis::start().expect("fake server");
    let client = RedisClient::connect(&connection(&server, false), 1_000).expect("connect");
    let info = edit_info("list-key", "list", &["index", "value"]);
    let changes = vec![
        Change::Delete {
            key: BTreeMap::from([("index".into(), json!(1)), ("value".into(), json!("b"))]),
        },
        Change::Delete {
            key: BTreeMap::from([("index".into(), json!(3)), ("value".into(), json!("d"))]),
        },
        Change::Update {
            key: BTreeMap::from([("index".into(), json!(4)), ("value".into(), json!("e"))]),
            set: BTreeMap::from([("value".into(), json!("E"))]),
        },
        Change::Insert {
            values: BTreeMap::from([("value".into(), json!("f"))]),
        },
    ];
    let failed = Arc::new(AtomicUsize::new(0));
    assert_eq!(
        client
            .apply_marking(&info, &changes, &failed)
            .expect("save list"),
        4
    );
    assert_eq!(
        server.list(),
        vec![b"a".to_vec(), b"c".to_vec(), b"E".to_vec(), b"f".to_vec()]
    );
}

#[test]
fn stale_list_edit_and_exec_errors_are_refused() {
    use dawsha_db::{edit_apply::Change, redis_client::RedisClient};
    use std::{
        collections::BTreeMap,
        sync::{atomic::AtomicUsize, Arc},
    };
    let server = redis_fake::FakeRedis::start().expect("fake server");
    let client = RedisClient::connect(&connection(&server, false), 1_000).expect("connect");
    let info = edit_info("list-key", "list", &["index", "value"]);
    client
        .preview("list-key", 20)
        .expect("load list before change");
    server.set_list(vec![b"a".to_vec(), b"changed".to_vec()]);
    let changes = [Change::Delete {
        key: BTreeMap::from([("index".into(), json!(1)), ("value".into(), json!("b"))]),
    }];
    let failed = Arc::new(AtomicUsize::new(0));
    assert!(client.apply_marking(&info, &changes, &failed).is_err());
    assert_eq!(server.list(), vec![b"a".to_vec(), b"changed".to_vec()]);

    let server = redis_fake::FakeRedis::fail_exec().expect("fake error server");
    let client = RedisClient::connect(&connection(&server, false), 1_000).expect("connect");
    let info = edit_info("hash-key", "hash", &["field", "value"]);
    let change = Change::Update {
        key: BTreeMap::from([
            ("field".into(), json!("theme")),
            ("value".into(), json!("light")),
        ]),
        set: BTreeMap::from([("value".into(), json!("dark"))]),
    };
    assert!(client
        .apply_marking(&info, &[change], &failed)
        .unwrap_err()
        .contains("WRONGTYPE injected error. Nothing was written."));
}

#[test]
fn auth_error_does_not_include_credentials() {
    use dawsha_db::redis_client::RedisClient;
    let server = redis_fake::FakeRedis::fail_auth().expect("fake auth server");
    let mut config = connection(&server, false);
    config.user = "private-user".into();
    config.password = "private-password".into();
    let error = RedisClient::connect(&config, 1_000)
        .err()
        .expect("auth refusal");
    assert!(error.contains("user name or password"));
    assert!(!error.contains("private-user"));
    assert!(!error.contains("private-password"));
}

#[test]
fn redis_connection_strings_and_secrets() {
    let parsed =
        parse_connection_string(Engine::Redis, "redis://u:s3cret@host:6380/2").expect("Redis URL");
    assert_eq!(
        (parsed.host.as_str(), parsed.port, parsed.database.as_str()),
        ("host", 6380, "2")
    );
    assert_eq!(parsed.user, "u");
    assert_eq!(parsed.password, "s3cret");
    let tls = parse_connection_string(Engine::Redis, "rediss://:s3cret@host/0").expect("TLS URL");
    assert!(tls.ssl);
    assert!(parse_connection_string(Engine::Redis, "redis://host/nope").is_err());
    assert!(!format!("{parsed:?}").contains("s3cret"));
}

#[test]
fn redis_auth_errors_do_not_repeat_driver_details() {
    let error = dawsha_db::errors::friendly_error(
        Engine::Redis,
        "WRONGPASS invalid password for secret-user at secret-host",
        "secret-host",
        6379,
        None,
    );
    assert_eq!(
        error,
        "The server refused the user name or password. Check them and try again."
    );
    assert!(!error.contains("secret-user"));
    assert!(!error.contains("secret-host"));
}

#[test]
fn keys_are_listed_with_scan_and_a_read_only_client_sends_no_write() {
    use dawsha_db::{
        redis_client::RedisClient,
        types::{Driver, RunOptions},
    };
    let server = redis_fake::FakeRedis::start().expect("start loopback fake");
    let client = RedisClient::connect(&connection(&server, true), 1_000).expect("connect to fake");
    let listing = client.keys("", 500).expect("scan keys");
    assert_eq!(listing.tables.len(), 500);
    assert!(listing.more);
    let options = RunOptions {
        max_rows: 10,
        timeout_ms: 1_000,
        read_only: true,
    };
    assert!(client.query("SET a b", options).is_err());
    let log = server.commands.lock().expect("read fake log");
    assert!(log
        .iter()
        .any(|command| command[0].eq_ignore_ascii_case(b"SCAN")));
    assert!(!log
        .iter()
        .any(|command| command[0].eq_ignore_ascii_case(b"KEYS")
            || command[0].eq_ignore_ascii_case(b"SET")));
    assert_eq!(
        log.iter()
            .filter(|command| command[0].eq_ignore_ascii_case(b"TYPE"))
            .count(),
        500
    );
}

#[test]
fn a_hash_value_is_written_only_after_it_still_matches() {
    use dawsha_db::{edit_apply::Change, redis_client::RedisClient};
    use std::{
        collections::BTreeMap,
        sync::{atomic::AtomicUsize, Arc},
    };
    let server = redis_fake::FakeRedis::start().expect("start loopback fake");
    let client = RedisClient::connect(&connection(&server, false), 1_000).expect("connect to fake");
    let info = edit_info("hash-key", "hash", &["field", "value"]);
    let key = BTreeMap::from([
        ("field".into(), json!("theme")),
        ("value".into(), json!("light")),
    ]);
    let set = BTreeMap::from([("value".into(), json!("dark"))]);
    let failed = Arc::new(AtomicUsize::new(0));
    assert_eq!(
        client
            .apply_marking(&info, &[Change::Update { key, set }], &failed)
            .expect("apply guarded edit"),
        1
    );
    let log = server.commands.lock().expect("read fake log");
    assert!(log
        .iter()
        .any(|command| command[0].eq_ignore_ascii_case(b"WATCH")));
    assert!(log
        .iter()
        .any(|command| command[0].eq_ignore_ascii_case(b"HSET")));
    assert!(log
        .iter()
        .any(|command| command[0].eq_ignore_ascii_case(b"EXEC")));
}

#[test]
fn a_string_save_keeps_its_ttl() {
    use dawsha_db::{edit_apply::Change, redis_client::RedisClient};
    use std::{
        collections::BTreeMap,
        sync::{atomic::AtomicUsize, Arc},
    };
    let server = redis_fake::FakeRedis::start().expect("fake server");
    let client = RedisClient::connect(&connection(&server, false), 1_000).expect("connect");
    let string_info = edit_info("string-key", "string", &["value"]);
    let string_key = BTreeMap::from([("value".into(), json!("v"))]);
    let string_set = BTreeMap::from([("value".into(), json!("new"))]);
    let failed = Arc::new(AtomicUsize::new(0));
    client
        .apply_marking(
            &string_info,
            &[Change::Update {
                key: string_key,
                set: string_set,
            }],
            &failed,
        )
        .expect("apply string edit");
    let log = server.commands.lock().expect("read fake log");
    assert!(log.iter().any(|command| command
        .first()
        .is_some_and(|name| name.eq_ignore_ascii_case(b"SET"))
        && command.iter().any(|part| part.as_slice() == b"KEEPTTL")));
}

#[test]
fn stale_hash_edit_and_watch_conflict_are_refused() {
    use dawsha_db::{edit_apply::Change, redis_client::RedisClient};
    use std::{
        collections::BTreeMap,
        sync::{atomic::AtomicUsize, Arc},
    };
    let server = redis_fake::FakeRedis::start().expect("fake server");
    let client = RedisClient::connect(&connection(&server, false), 1_000).expect("connect");
    let info = edit_info("hash-key", "hash", &["field", "value"]);
    let failed = Arc::new(AtomicUsize::new(0));
    let stale_key = BTreeMap::from([
        ("field".into(), json!("theme")),
        ("value".into(), json!("stale")),
    ]);
    let stale = client.apply_marking(
        &info,
        &[Change::Update {
            key: stale_key,
            set: BTreeMap::from([("value".into(), json!("dark"))]),
        }],
        &failed,
    );
    assert!(stale.is_err());
    assert_eq!(failed.load(std::sync::atomic::Ordering::SeqCst), 1);
    let nil_info = edit_info("nil-exec-key", "hash", &["field", "value"]);
    let nil_result = client.apply_marking(
        &nil_info,
        &[Change::Update {
            key: BTreeMap::from([
                ("field".into(), json!("theme")),
                ("value".into(), json!("light")),
            ]),
            set: BTreeMap::from([("value".into(), json!("dark"))]),
        }],
        &failed,
    );
    assert_eq!(
        nil_result.unwrap_err(),
        "The key changed while saving. Nothing was written."
    );
}

#[test]
fn a_command_that_would_return_too_much_is_refused_before_it_runs() {
    use dawsha_db::{
        redis_client::RedisClient,
        types::{Driver, RunOptions},
    };
    let server = redis_fake::FakeRedis::start().expect("fake server");
    if let Ok(mut data) = server.data.lock() {
        for (key, length) in [("big", 1_000_001), ("half", 600_000)] {
            data.insert(
                key.into(),
                redis_fake::FakeValue::String(vec![b'x'; length]),
            );
        }
        data.insert(
            b"big-hash".to_vec(),
            redis_fake::FakeValue::Hash(std::collections::BTreeMap::from([
                (b"big".to_vec(), vec![b'x'; 1_000_001]),
                (b"half".to_vec(), vec![b'x'; 600_000]),
                (b"small".to_vec(), b"v".to_vec()),
            ])),
        );
    }
    let client = RedisClient::connect(&connection(&server, false), 1_000).expect("connect");
    let options = RunOptions {
        max_rows: 100,
        timeout_ms: 1_000,
        read_only: false,
    };
    let run = |text: &str| client.query(text, options);
    for text in [
        "GET big",
        "GETDEL big",
        "GETEX big",
        "GETSET big v",
        "SET big v get",
        "MGET string-key big",
        "MGET half half",
        "GETRANGE big 0 -1",
        "getrange big -1000001 1000000",
        "SUBSTR big 0 1000000",
        "HGET big-hash big",
        "HMGET big-hash half half",
    ] {
        let refused = run(text).expect_err(text);
        assert!(refused.contains("bytes"), "{text}: {refused}");
        let sent = server.commands.lock().expect("log");
        let name = text.split(' ').next().unwrap_or_default();
        assert!(
            !sent.iter().any(|args| args[0] == name.as_bytes()),
            "{text} was sent"
        );
    }
    for text in [
        "GET half",
        "SET big-copy GET",
        "MGET string-key half hash-key",
        "GETRANGE big 0 999999",
        "GETRANGE big -10 -1",
        "GETRANGE big 5 1",
        "GETRANGE string-key 0 99999999",
        "HGET big-hash small",
        "HMGET big-hash half small",
        "HMGET big-hash",
    ] {
        run(text).expect(text);
    }
}
