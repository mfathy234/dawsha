//! Asks the server how long values are before a command reads them, so that a reply cannot fill the memory.

use crate::redis_client::RedisClient;
use redis::Value;

/// The most bytes the values of one reply may hold.
const MAX_REPLY_BYTES: u64 = 1_000_000;

/// Refuses a command whose values are longer together than a reply may be.
pub(crate) fn check(client: &RedisClient, args: &[Vec<u8>]) -> Result<(), String> {
    let name = args
        .first()
        .map(|name| String::from_utf8_lossy(name).to_ascii_uppercase())
        .unwrap_or_default();
    let of = |command: &str, parts: &[&[u8]]| {
        let mut ask = vec![command.as_bytes().to_vec()];
        ask.extend(parts.iter().map(|part| part.to_vec()));
        ask
    };
    let (asks, hint) = match (name.as_str(), args.get(1)) {
        ("GET" | "GETDEL" | "GETEX" | "GETSET" | "GETRANGE" | "SUBSTR", Some(key)) => {
            (vec![of("STRLEN", &[key])], "Use GETRANGE for a part of it.")
        }
        // With GET it returns the value it replaces.
        ("SET", Some(key))
            if args
                .iter()
                .skip(3)
                .any(|arg| arg.eq_ignore_ascii_case(b"GET")) =>
        {
            (vec![of("STRLEN", &[key])], "Use GETRANGE for a part of it.")
        }
        ("MGET", Some(_)) => (
            args[1..].iter().map(|key| of("STRLEN", &[key])).collect(),
            "Read fewer keys at a time.",
        ),
        ("HGET" | "HMGET", Some(key)) => (
            args[2..]
                .iter()
                .map(|field| of("HSTRLEN", &[key, field]))
                .collect(),
            "Dawsha cannot show a reply that long.",
        ),
        _ => return Ok(()),
    };
    if asks.is_empty() {
        return Ok(());
    }
    let lengths = client.run_all(&asks)?;
    let total = lengths.iter().try_fold(0_u64, |total, length| {
        reply_length(length).map(|length| total.saturating_add(length))
    })?;
    let bytes = if matches!(name.as_str(), "GETRANGE" | "SUBSTR") {
        range_length(args, total)
    } else {
        total
    };
    if bytes > MAX_REPLY_BYTES {
        return Err(format!("This would read {bytes} bytes. {hint}"));
    }
    Ok(())
}

/// A key of another kind has no length here: the command itself then returns nothing or says so.
fn reply_length(reply: &Value) -> Result<u64, String> {
    match reply {
        Value::Int(length) => Ok(u64::try_from(*length).unwrap_or_default()),
        Value::ServerError(error) if error.code() == "WRONGTYPE" => Ok(0),
        _ => Err("The server did not say how long the value is, so it was not read.".into()),
    }
}

/// How many bytes of a value of `length` a range covers. Negative positions count from its end.
fn range_length(args: &[Vec<u8>], length: u64) -> u64 {
    let length = i128::from(length);
    let position = |at: usize| {
        let given = std::str::from_utf8(args.get(at)?)
            .ok()?
            .parse::<i64>()
            .ok()?;
        let given = i128::from(given);
        Some(if given < 0 {
            (length + given).max(0)
        } else {
            given
        })
    };
    // The server refuses a position that is not a number.
    let (Some(start), Some(end)) = (position(2), position(3)) else {
        return 0;
    };
    u64::try_from(end.min(length - 1) - start + 1).unwrap_or_default()
}
