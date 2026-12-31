//! Safe single-command Redis parsing and classification.

/// Command access level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RedisClass {
    Read,
    ServerRead,
    Write,
    Refused(&'static str),
}

fn escaped_byte(bytes: &[u8], at: &mut usize) -> Result<u8, &'static str> {
    *at += 1;
    let escaped = *bytes.get(*at).ok_or("The quoted value is unfinished.")?;
    match escaped {
        b'n' => Ok(b'\n'),
        b'r' => Ok(b'\r'),
        b't' => Ok(b'\t'),
        b'\\' => Ok(b'\\'),
        b'"' => Ok(b'"'),
        b'x' => {
            let pair = bytes
                .get(*at + 1..*at + 3)
                .ok_or("Use two hex digits after \\x.")?;
            let hex = |byte| match byte {
                b'0'..=b'9' => Some(byte - b'0'),
                b'a'..=b'f' => Some(byte - b'a' + 10),
                b'A'..=b'F' => Some(byte - b'A' + 10),
                _ => None,
            };
            *at += 2;
            hex(pair[0])
                .zip(hex(pair[1]))
                .map(|(high, low)| high * 16 + low)
                .ok_or("Use two hex digits after \\x.")
        }
        _ => Err("The quoted value has an unknown escape."),
    }
}

/// Parses one command line with a small terminal-style quoting syntax.
pub fn parse(text: &str) -> Result<Vec<Vec<u8>>, &'static str> {
    let mut out = Vec::new();
    let mut word = Vec::new();
    let mut quote = None;
    let mut active = false;
    let bytes = text.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let byte = bytes[at];
        if let Some(close) = quote {
            if byte == close {
                quote = None;
            } else if close == b'"' && byte == b'\\' {
                word.push(escaped_byte(bytes, &mut at)?);
            } else {
                word.push(byte);
            }
            active = true;
        } else if byte == b'\'' || byte == b'"' {
            quote = Some(byte);
            active = true;
        } else if byte == b' ' || byte == b'\t' {
            if active {
                out.push(std::mem::take(&mut word));
                active = false;
            }
        } else if byte == b';' {
            return Err("Write one command at a time.");
        } else if byte.is_ascii_control() {
            return Err("A command cannot contain a control character outside quotes.");
        } else {
            word.push(byte);
            active = true;
        }
        at += 1;
    }
    if quote.is_some() {
        return Err("The quoted value is unfinished.");
    }
    if active {
        out.push(word);
    }
    if out.is_empty() {
        return Err("Write one Redis command.");
    }
    Ok(out)
}

fn text(args: &[Vec<u8>], at: usize) -> String {
    args.get(at)
        .map(|v| String::from_utf8_lossy(v).to_ascii_uppercase())
        .unwrap_or_default()
}

fn options_bounded(args: &[Vec<u8>], start: usize, key: &str, max: u64, positive: bool) -> bool {
    let mut at = start;
    while at < args.len() {
        if args[at].eq_ignore_ascii_case(key.as_bytes()) {
            let Some(value) = args
                .get(at + 1)
                .and_then(|n| std::str::from_utf8(n).ok())
                .and_then(|n| n.parse::<u64>().ok())
            else {
                return false;
            };
            if value > max || positive && value == 0 {
                return false;
            }
            at += 2;
        } else if args[at].eq_ignore_ascii_case(b"MATCH") || args[at].eq_ignore_ascii_case(b"TYPE")
        {
            if at + 1 >= args.len() {
                return false;
            }
            at += 2;
        } else {
            at += 1;
        }
    }
    true
}

const BLOCKING: &[&str] = &[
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
];
const BLOCKING_REASON: &str = "This command can block or claim data, so it cannot run here.";
const CODE: &[&str] = &["EVAL", "EVALSHA", "FCALL", "SCRIPT", "FUNCTION"];
const CODE_REASON: &str = "Code commands are not allowed here.";
const SERVER_CONTROL: &[&str] = &[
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
];
const SERVER_CONTROL_REASON: &str = "This Redis command is not allowed here.";
const OTHER_KEYS: &[&str] = &[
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
];
const OTHER_KEYS_REASON: &str =
    "This command can read or write other keys, so it is not allowed here.";
const SERVER_READS: &[&str] = &["INFO", "CLIENT", "OBJECT", "SLOWLOG"];
const READS: &[&str] = &[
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
];
const WRITES: &[&str] = &[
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
];

fn scan_family(args: &[Vec<u8>], command: &str) -> bool {
    if !["SCAN", "HSCAN", "SSCAN", "ZSCAN"].contains(&command) {
        return true;
    }
    let start = if command == "SCAN" { 2 } else { 3 };
    let mut at = start;
    while at < args.len() {
        if args[at].eq_ignore_ascii_case(b"MATCH") {
            if at + 1 >= args.len() {
                return false;
            }
            at += 2;
        } else if args[at].eq_ignore_ascii_case(b"COUNT") {
            if !options_bounded(args, at, "COUNT", 1000, true) {
                return false;
            }
            at += 2;
        } else if args[at].eq_ignore_ascii_case(b"TYPE") && command == "SCAN" {
            if at + 1 >= args.len() {
                return false;
            }
            at += 2;
        } else {
            at += 1;
        }
    }
    true
}

fn streams(args: &[Vec<u8>], command: &str) -> bool {
    if !["XRANGE", "XREVRANGE"].contains(&command) {
        return true;
    }
    has_option(args, 4, "COUNT") && options_bounded(args, 4, "COUNT", 1000, true)
}

fn index_ranges(args: &[Vec<u8>], command: &str) -> bool {
    if command == "LRANGE" && args.len() < 4 {
        return true;
    }
    if !["LRANGE", "ZRANGE", "ZREVRANGE"].contains(&command) {
        return true;
    }
    if args.len() < 4 {
        return true;
    }
    let by_score = args
        .iter()
        .any(|a| a.eq_ignore_ascii_case(b"BYSCORE") || a.eq_ignore_ascii_case(b"BYLEX"));
    if by_score {
        return true;
    }
    let pair = (
        std::str::from_utf8(&args[2])
            .ok()
            .and_then(|v| v.parse::<i64>().ok()),
        std::str::from_utf8(&args[3])
            .ok()
            .and_then(|v| v.parse::<i64>().ok()),
    );
    matches!(pair, (Some(a), Some(b)) if a >= 0 && b >= a && b - a < 1000)
}

fn score_lex_ranges(args: &[Vec<u8>], command: &str) -> bool {
    let bounded = match command {
        "ZRANGE" | "ZREVRANGE" => args
            .iter()
            .any(|a| a.eq_ignore_ascii_case(b"BYSCORE") || a.eq_ignore_ascii_case(b"BYLEX")),
        "ZRANGEBYSCORE" | "ZREVRANGEBYSCORE" | "ZRANGEBYLEX" => true,
        _ => false,
    };
    !bounded || limit_bounded(args, 4, 1000)
}

fn srandmember(args: &[Vec<u8>]) -> bool {
    let Some(value) = args.get(2) else {
        return true;
    };
    std::str::from_utf8(value)
        .ok()
        .and_then(|n| n.parse::<i64>().ok())
        .is_some_and(|n| (-1000..=1000).contains(&n))
}

fn mget(args: &[Vec<u8>]) -> bool {
    args.len() <= 101
}
fn slowlog(args: &[Vec<u8>]) -> bool {
    args.get(2).is_none_or(|n| {
        std::str::from_utf8(n)
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .is_some_and(|n| n <= 100)
    })
}
fn xinfo(args: &[Vec<u8>]) -> bool {
    text(args, 1) == "STREAM" && !args.iter().any(|arg| arg.eq_ignore_ascii_case(b"FULL"))
}

fn has_option(args: &[Vec<u8>], start: usize, key: &str) -> bool {
    args.get(start..).is_some_and(|rest| {
        rest.iter()
            .any(|arg| arg.eq_ignore_ascii_case(key.as_bytes()))
    })
}

fn limit_bounded(args: &[Vec<u8>], start: usize, max: u64) -> bool {
    let mut found = false;
    let mut at = start;
    while at < args.len() {
        if args[at].eq_ignore_ascii_case(b"LIMIT") {
            let valid = args
                .get(at + 1)
                .and_then(|n| std::str::from_utf8(n).ok())
                .and_then(|n| n.parse::<u64>().ok())
                .is_some()
                && args
                    .get(at + 2)
                    .and_then(|n| std::str::from_utf8(n).ok())
                    .and_then(|n| n.parse::<u64>().ok())
                    .is_some_and(|n| n <= max);
            if !valid {
                return false;
            }
            found = true;
            at += 3;
        } else {
            at += 1;
        }
    }
    found
}

fn restricted_class(args: &[Vec<u8>], command: &str) -> Option<RedisClass> {
    if command == "KEYS" {
        return Some(RedisClass::Refused(
            "KEYS can stall a busy server; use SCAN or the filter.",
        ));
    }
    if BLOCKING.contains(&command) || command.starts_with("BZPOP") || command.starts_with("BZMPOP")
    {
        return Some(RedisClass::Refused(BLOCKING_REASON));
    }
    if CODE
        .iter()
        .any(|name| command == *name || command.starts_with(&format!("{name}_")))
    {
        return Some(RedisClass::Refused(CODE_REASON));
    }
    if SERVER_CONTROL.contains(&command)
        || command == "CLIENT" && !["LIST", "INFO"].contains(&text(args, 1).as_str())
        || command == "SLOWLOG" && text(args, 1) != "GET"
        || command == "OBJECT"
            && !["ENCODING", "FREQ", "IDLETIME", "REFCOUNT"].contains(&text(args, 1).as_str())
    {
        return Some(RedisClass::Refused(SERVER_CONTROL_REASON));
    }
    if OTHER_KEYS.contains(&command) || command.starts_with("GEORADIUS") {
        return Some(RedisClass::Refused(OTHER_KEYS_REASON));
    }
    if SERVER_READS.contains(&command) || command == "MEMORY" && text(args, 1) == "STATS" {
        return Some(if command == "SLOWLOG" && !slowlog(args) {
            RedisClass::Refused("Use SLOWLOG GET with 100 entries or less.")
        } else {
            RedisClass::ServerRead
        });
    }
    None
}

/// Classifies one parsed command. Unknown commands are refused.
pub fn classify(args: &[Vec<u8>]) -> RedisClass {
    if args.is_empty() {
        return RedisClass::Refused("Write one Redis command.");
    }
    let command = text(args, 0);
    if let Some(class) = restricted_class(args, &command) {
        return class;
    }
    if command == "MEMORY" && text(args, 1) == "USAGE" {
        return RedisClass::Read;
    }
    if command == "XINFO" {
        return if xinfo(args) {
            RedisClass::Read
        } else {
            RedisClass::Refused("Only bounded XINFO STREAM reads are allowed.")
        };
    }
    if READS.contains(&command.as_str()) {
        if !scan_family(args, &command) || !streams(args, &command) {
            return RedisClass::Refused("Use a COUNT of 1000 or less.");
        }
        if !index_ranges(args, &command) {
            return RedisClass::Refused("Use non-negative indexes spanning at most 1000 items.");
        }
        if command == "SRANDMEMBER" && !srandmember(args) {
            return RedisClass::Refused("Use a count of 1000 or less.");
        }
        if command == "MGET" && !mget(args) {
            return RedisClass::Refused("MGET can read at most 100 keys.");
        }
        if !score_lex_ranges(args, &command) {
            return RedisClass::Refused("Use a LIMIT count of 1000 or less.");
        }
        return RedisClass::Read;
    }
    if WRITES.contains(&command.as_str()) {
        return RedisClass::Write;
    }
    RedisClass::Refused("This Redis command is not allowed here.")
}

/// Classifies raw command text; malformed input is refused.
pub fn class_of(text: &str) -> RedisClass {
    parse(text).map_or_else(RedisClass::Refused, |args| classify(&args))
}

/// Builds the command shown when browsing a key.
pub fn browse_text(kind: &str, key: &str) -> String {
    let escaped = quote(key);
    match kind {
        "hash" => format!("HSCAN {escaped} 0 COUNT 100"),
        "list" => format!("LRANGE {escaped} 0 99"),
        "set" => format!("SSCAN {escaped} 0 COUNT 100"),
        "zset" => format!("ZSCAN {escaped} 0 COUNT 100"),
        "stream" => format!("XREVRANGE {escaped} + - COUNT 100"),
        _ => format!("GET {escaped}"),
    }
}

/// Quotes one Redis argument using syntax accepted by `parse`.
pub fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            ch if ch.is_control() => {
                let mut bytes = [0; 4];
                for byte in ch.encode_utf8(&mut bytes).bytes() {
                    out.push_str(&format!("\\x{byte:02X}"));
                }
            }
            ch => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// Converts plain filter text to a Redis glob pattern.
pub fn filter_pattern(filter: &str) -> String {
    if filter.contains(['*', '?', '[']) {
        return filter.to_owned();
    }
    let escaped = filter.chars().fold(String::new(), |mut pattern, ch| {
        if matches!(ch, ']' | '\\') {
            pattern.push('\\');
        }
        pattern.push(ch);
        pattern
    });
    format!("*{escaped}*")
}
