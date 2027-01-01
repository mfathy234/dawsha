use dawsha_db::{
    edit_apply::{EditColumn, EditInfo},
    edit_model::EditModel,
    redis_command::{class_of, filter_pattern, parse, quote, RedisClass},
};
use serde_json::json;

const CLASS_CASES: &[(&str, RedisClass)] = &[
    ("GET x", RedisClass::Read),
    ("GET \"x STORE\"", RedisClass::Read),
    ("SET x y", RedisClass::Write),
    ("INFO", RedisClass::ServerRead),
    (
        "KEYS *",
        RedisClass::Refused("KEYS can stall a busy server; use SCAN or the filter."),
    ),
    (
        "SORT x STORE y",
        RedisClass::Refused(
            "This command can read or write other keys, so it is not allowed here.",
        ),
    ),
    (
        "SORT_RO x",
        RedisClass::Refused(
            "This command can read or write other keys, so it is not allowed here.",
        ),
    ),
    (
        "XREAD BLOCK 0 STREAMS x 0",
        RedisClass::Refused("This command can block or claim data, so it cannot run here."),
    ),
    (
        "ACL WHOAMI",
        RedisClass::Refused("This Redis command is not allowed here."),
    ),
    ("OBJECT ENCODING x", RedisClass::ServerRead),
    (
        "PFCOUNT x y",
        RedisClass::Refused(
            "This command can read or write other keys, so it is not allowed here.",
        ),
    ),
    (
        "BLPOP x 0",
        RedisClass::Refused("This command can block or claim data, so it cannot run here."),
    ),
    (
        "EVAL_RO return 1 0",
        RedisClass::Refused("Code commands are not allowed here."),
    ),
    (
        "CONFIG GET *",
        RedisClass::Refused("This Redis command is not allowed here."),
    ),
    (
        "SCAN 0 COUNT 100000",
        RedisClass::Refused("Use a COUNT of 1000 or less."),
    ),
    (
        "SCAN 0 COUNT 0",
        RedisClass::Refused("Use a COUNT of 1000 or less."),
    ),
    (
        "XRANGE k - + COUNT 1001",
        RedisClass::Refused("Use a COUNT of 1000 or less."),
    ),
    (
        "LRANGE k 0 -1",
        RedisClass::Refused("Use non-negative indexes spanning at most 1000 items."),
    ),
    (
        "GEORADIUS x 0 0 1 km STORE y",
        RedisClass::Refused(
            "This command can read or write other keys, so it is not allowed here.",
        ),
    ),
    (
        "GET x\nSET x y",
        RedisClass::Refused("A command cannot contain a control character outside quotes."),
    ),
    (
        "unknown-module-do thing",
        RedisClass::Refused("This Redis command is not allowed here."),
    ),
    (
        "SCAN 0 COUNT 10 COUNT 100000",
        RedisClass::Refused("Use a COUNT of 1000 or less."),
    ),
    ("SCAN 0 MATCH COUNT COUNT 10", RedisClass::Read),
    ("ZRANGE k -inf +inf BYSCORE LIMIT 0 10", RedisClass::Read),
    (
        "ZRANGE k 0 5 BYSCORE",
        RedisClass::Refused("Use a LIMIT count of 1000 or less."),
    ),
    (
        "ZRANGE k -inf +inf BYSCORE LIMIT -1 10",
        RedisClass::Refused("Use a LIMIT count of 1000 or less."),
    ),
    ("HSCAN COUNT 0", RedisClass::Read),
    (
        "GET a;b",
        RedisClass::Refused("Write one command at a time."),
    ),
    ("SRANDMEMBER k -1000", RedisClass::Read),
    (
        "SRANDMEMBER k -1001",
        RedisClass::Refused("Use a count of 1000 or less."),
    ),
    ("ZREVRANGEBYSCORE k +inf -inf LIMIT 0 10", RedisClass::Read),
    ("ZRANGEBYLEX k - + LIMIT 0 10", RedisClass::Read),
];

#[test]
fn command_classes_and_bounds_are_stable() {
    assert_eq!(class_of("get x"), RedisClass::Read);
    for (command, expected) in CLASS_CASES {
        assert_eq!(class_of(command), *expected, "{command}");
    }
    for command in [
        "GETBIT",
        "BITCOUNT",
        "TOUCH",
        "LPOS",
        "HRANDFIELD",
        "ZRANDMEMBER",
    ] {
        assert_eq!(
            class_of(command),
            RedisClass::Refused("This Redis command is not allowed here."),
            "{command}"
        );
    }
}

const CLASS_GROUPS: &[(&[&str], RedisClass)] = &[
    (
        &[
            "BLPOP",
            "BRPOP",
            "BLMOVE",
            "BLMPOP",
            "XREAD",
            "XREADGROUP",
            "WAIT",
            "WAITAOF",
            "MONITOR",
            "SUBSCRIBE",
            "PSUBSCRIBE",
            "SSUBSCRIBE",
        ],
        RedisClass::Refused("This command can block or claim data, so it cannot run here."),
    ),
    (
        &["EVAL", "EVALSHA", "FCALL", "SCRIPT", "FUNCTION"],
        RedisClass::Refused("Code commands are not allowed here."),
    ),
    (
        &[
            "CONFIG",
            "ACL",
            "DEBUG",
            "SHUTDOWN",
            "FLUSHDB",
            "FLUSHALL",
            "SWAPDB",
            "MIGRATE",
            "RESTORE",
            "DUMP",
            "MODULE",
            "CLUSTER",
            "SAVE",
            "BGSAVE",
            "REPLICAOF",
            "SLAVEOF",
            "FAILOVER",
            "SYNC",
            "PSYNC",
            "AUTH",
            "HELLO",
            "RESET",
            "QUIT",
            "MULTI",
            "EXEC",
            "WATCH",
            "DISCARD",
        ],
        RedisClass::Refused("This Redis command is not allowed here."),
    ),
    (
        &[
            "SORT",
            "SORT_RO",
            "PFCOUNT",
            "SINTER",
            "SINTERCARD",
            "SUNION",
            "SUNIONSTORE",
            "SDIFF",
            "SDIFFSTORE",
            "ZUNION",
            "ZUNIONSTORE",
            "ZINTER",
            "ZINTERSTORE",
            "ZDIFF",
            "ZDIFFSTORE",
        ],
        RedisClass::Refused(
            "This command can read or write other keys, so it is not allowed here.",
        ),
    ),
    (
        &["INFO", "CLIENT", "OBJECT", "SLOWLOG"],
        RedisClass::ServerRead,
    ),
    (
        &[
            "GET",
            "MGET",
            "STRLEN",
            "GETRANGE",
            "SUBSTR",
            "EXISTS",
            "TYPE",
            "TTL",
            "PTTL",
            "EXPIRETIME",
            "PEXPIRETIME",
            "DBSIZE",
            "PING",
            "RANDOMKEY",
            "SCAN",
            "HSCAN",
            "SSCAN",
            "ZSCAN",
            "HGET",
            "HMGET",
            "HLEN",
            "HEXISTS",
            "HSTRLEN",
            "LLEN",
            "LINDEX",
            "LRANGE",
            "SCARD",
            "SISMEMBER",
            "SMISMEMBER",
            "SRANDMEMBER",
            "ZCARD",
            "ZSCORE",
            "ZMSCORE",
            "ZRANK",
            "ZREVRANK",
            "ZCOUNT",
            "ZRANGE",
            "ZREVRANGE",
            "ZRANGEBYSCORE",
            "ZREVRANGEBYSCORE",
            "ZRANGEBYLEX",
            "ZLEXCOUNT",
            "XLEN",
            "XRANGE",
            "XREVRANGE",
            "HGETALL",
            "HKEYS",
            "HVALS",
            "SMEMBERS",
        ],
        RedisClass::Read,
    ),
    (
        &[
            "SET",
            "SETNX",
            "SETEX",
            "PSETEX",
            "SETRANGE",
            "APPEND",
            "GETSET",
            "GETDEL",
            "GETEX",
            "INCR",
            "INCRBY",
            "INCRBYFLOAT",
            "DECR",
            "DECRBY",
            "DEL",
            "UNLINK",
            "RENAME",
            "RENAMENX",
            "COPY",
            "EXPIRE",
            "PEXPIRE",
            "EXPIREAT",
            "PEXPIREAT",
            "PERSIST",
            "HSET",
            "HSETNX",
            "HDEL",
            "HINCRBY",
            "HINCRBYFLOAT",
            "LPUSH",
            "RPUSH",
            "LPOP",
            "RPOP",
            "LSET",
            "LREM",
            "LTRIM",
            "LINSERT",
            "SADD",
            "SREM",
            "SPOP",
            "SMOVE",
            "ZADD",
            "ZREM",
            "ZINCRBY",
            "XADD",
            "XDEL",
            "XTRIM",
        ],
        RedisClass::Write,
    ),
];

#[test]
fn every_class_table_name_has_its_declared_class() {
    let groups = CLASS_GROUPS;
    for (names, expected) in groups {
        for name in *names {
            let command = match *name {
                "CLIENT" => "CLIENT INFO",
                "OBJECT" => "OBJECT ENCODING k",
                "SLOWLOG" => "SLOWLOG GET",
                "LRANGE" => "LRANGE k 0 5",
                "ZRANGEBYSCORE" => "ZRANGEBYSCORE k -inf +inf LIMIT 0 5",
                "ZREVRANGEBYSCORE" => "ZREVRANGEBYSCORE k +inf -inf LIMIT 0 5",
                "ZRANGEBYLEX" => "ZRANGEBYLEX k - + LIMIT 0 5",
                "XRANGE" => "XRANGE k - + COUNT 5",
                "XREVRANGE" => "XREVRANGE k + - COUNT 5",
                _ => *name,
            };
            assert_eq!(class_of(command), *expected, "{name}");
        }
    }
    assert_eq!(class_of("CLIENT INFO"), RedisClass::ServerRead);
    assert_eq!(class_of("OBJECT ENCODING k"), RedisClass::ServerRead);
    assert_eq!(class_of("SLOWLOG GET"), RedisClass::ServerRead);
}

#[test]
fn quotes_round_trip_awkward_text_and_bytes() {
    for value in [
        "",
        "a \"b",
        "line\nnext\r\t",
        "nul\0end",
        "snowman \u{2603}",
        "\\xFF",
    ] {
        let parsed = parse(&format!("GET {}", quote(value))).expect("quoted argument");
        assert_eq!(parsed[1], value.as_bytes());
    }
    assert_eq!(
        parse("GET \"\\xFF\\x00\"").expect("byte escapes")[1],
        [255, 0]
    );
    assert_eq!(filter_pattern("a]\\b"), "*a\\]\\\\b*");
    assert_eq!(filter_pattern("a?b"), "a?b");
}

fn model(kind: &str, columns: &[&str], rows: usize) -> EditModel {
    let cols = columns
        .iter()
        .map(|name| EditColumn {
            name: (*name).into(),
            kind: if *name == "score" { "float" } else { "text" }.into(),
            type_name: kind.into(),
            nullable: false,
            read_only: false,
            auto: false,
            has_default: false,
        })
        .collect::<Vec<_>>();
    let info = EditInfo {
        schema: "db0".into(),
        table: "k".into(),
        key: columns.iter().map(|name| (*name).into()).collect(),
        columns: cols,
        reason: None,
    };
    let names = columns
        .iter()
        .map(|name| (*name).into())
        .collect::<Vec<_>>();
    EditModel::redis(info, &names, rows).expect("Redis edit model")
}

#[test]
fn previews_show_commands_for_redis_changes() {
    let mut string = model("string", &["value"], 1);
    let sr = vec![vec![json!("old")]];
    string.commit(&sr, 0, 0, "new").expect("update");
    assert_eq!(string.previews(&sr)[0].0, "SET \"k\" \"new\" KEEPTTL");
    let mut hash = model("hash", &["field", "value"], 1);
    let hr = vec![vec![json!("theme"), json!("light")]];
    hash.commit(&hr, 0, 1, "dark").expect("update");
    assert_eq!(hash.previews(&hr)[0].0, "HSET \"k\" \"theme\" \"dark\"");
    let row = hash.add_row();
    hash.commit(&hr, row, 0, "new").expect("field");
    hash.commit(&hr, row, 1, "v").expect("value");
    assert_eq!(hash.previews(&hr)[1].0, "HSET \"k\" \"new\" \"v\"");
    hash.delete(0);
    assert_eq!(hash.previews(&hr)[1].0, "HDEL \"k\" \"theme\"");
    let mut list = model("list", &["index", "value"], 1);
    let lr = vec![vec![json!(3), json!("old")]];
    list.commit(&lr, 0, 1, "new").expect("update");
    assert_eq!(list.previews(&lr)[0].0, "LSET \"k\" 3 \"new\"");
    let row = list.add_row();
    list.commit(&lr, row, 1, "v").expect("value");
    assert_eq!(list.previews(&lr)[1].0, "RPUSH \"k\" \"v\"");
    list.delete(0);
    assert_eq!(list.previews(&lr)[1].0, "# deletes item 3 of \"k\"");
    let mut set = model("set", &["member"], 1);
    let tr = vec![vec![json!("m")]];
    let row = set.add_row();
    set.commit(&tr, row, 0, "n").expect("member");
    assert_eq!(set.previews(&tr)[0].0, "SADD \"k\" \"n\"");
    set.delete(0);
    assert_eq!(set.previews(&tr)[1].0, "SREM \"k\" \"m\"");
    let mut zset = model("zset", &["member", "score"], 1);
    let zr = vec![vec![json!("m"), json!(11.0)]];
    zset.commit(&zr, 0, 1, "12").expect("update");
    assert_eq!(zset.previews(&zr)[0].0, "ZADD \"k\" 12 \"m\"");
    let row = zset.add_row();
    zset.commit(&zr, row, 0, "n").expect("member");
    zset.commit(&zr, row, 1, "12.5").expect("score");
    assert_eq!(zset.previews(&zr)[1].0, "ZADD \"k\" 12.5 \"n\"");
    zset.delete(0);
    assert_eq!(zset.previews(&zr)[1].0, "ZREM \"k\" \"m\"");
}

#[test]
fn redis_problems_name_the_bad_row_and_first_column() {
    let mut hash = model("hash", &["field", "value"], 1);
    let rows = vec![vec![json!("loaded"), json!("v")]];
    let missing = hash.add_row();
    assert_eq!(
        hash.problem(&rows).as_deref(),
        Some("Enter a field name for the new row.")
    );
    assert!(hash.is_failed(missing));
    hash.commit(&rows, missing, 0, "same").expect("field");
    hash.commit(&rows, missing, 1, "x").expect("value");
    let duplicate = hash.add_row();
    hash.commit(&rows, duplicate, 0, "loaded").expect("field");
    hash.commit(&rows, duplicate, 1, "x").expect("value");
    assert_eq!(
        hash.problem(&rows).as_deref(),
        Some("The field \"loaded\" is there twice.")
    );
    assert!(hash.is_failed(duplicate));
    let mut repeated = model("hash", &["field", "value"], 0);
    let first = repeated.add_row();
    repeated
        .commit(&[], first, 0, "twice")
        .expect("first field");
    repeated.commit(&[], first, 1, "one").expect("first value");
    let second = repeated.add_row();
    repeated
        .commit(&[], second, 0, "twice")
        .expect("second field");
    repeated
        .commit(&[], second, 1, "two")
        .expect("second value");
    assert_eq!(
        repeated.problem(&[]).as_deref(),
        Some("The field \"twice\" is there twice.")
    );
    assert!(repeated.is_failed(second));
    let mut set = model("set", &["member"], 1);
    let rows = vec![vec![json!("kept")]];
    let row = set.add_row();
    set.commit(&rows, row, 0, "kept").expect("member");
    assert_eq!(
        set.problem(&rows).as_deref(),
        Some("The member \"kept\" is there twice.")
    );
    assert!(set.is_failed(row));
}

#[test]
fn redis_problems_cover_each_required_first_column_and_empty_values() {
    let mut list = model("list", &["index", "value"], 0);
    let row = list.add_row();
    assert_eq!(
        list.problem(&[]).as_deref(),
        Some("Enter a value for the new row.")
    );
    list.commit(&[], row, 1, "")
        .expect("empty value is present");
    assert_eq!(list.problem(&[]), None);

    let mut set = model("set", &["member"], 0);
    let row = set.add_row();
    assert_eq!(
        set.problem(&[]).as_deref(),
        Some("Enter a member for the new row.")
    );
    assert!(set.is_failed(row));

    let mut zset = model("zset", &["member", "score"], 0);
    let row = zset.add_row();
    assert_eq!(
        zset.problem(&[]).as_deref(),
        Some("Enter a member for the new row.")
    );
    assert!(zset.is_failed(row));
    zset.commit(&[], row, 0, "member").expect("member");
    assert_eq!(
        zset.problem(&[]).as_deref(),
        Some("Enter a score for the new row.")
    );
    assert!(zset.is_failed(row));
}

#[test]
fn cut_or_binary_redis_rows_cannot_be_changed_or_deleted() {
    for (kind, columns, loaded) in [
        ("string", vec!["value"], vec![json!("<binary 2 bytes>")]),
        (
            "hash",
            vec!["field", "value"],
            vec![json!("<cut text>"), json!("v")],
        ),
        (
            "list",
            vec!["index", "value"],
            vec![json!("<cut text>"), json!("v")],
        ),
        ("set", vec!["member"], vec![json!("<binary 2 bytes>")]),
        (
            "zset",
            vec!["member", "score"],
            vec![json!("<binary 2 bytes>"), json!(1.0)],
        ),
    ] {
        let mut edit = model(kind, &columns, 1);
        let rows = vec![loaded];
        assert!(edit.commit(&rows, 0, 0, "changed").is_err(), "{kind}");
        if edit.deletes_rows() {
            edit.delete(0);
            assert!(edit.problem(&rows).is_some(), "{kind}");
            assert!(edit.is_failed(0), "{kind}");
        }
    }
}
