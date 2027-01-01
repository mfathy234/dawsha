use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};

pub struct FakeRedis {
    pub port: u16,
    pub commands: Arc<Mutex<Vec<Vec<Vec<u8>>>>>,
    pub data: Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
    worker: Option<JoinHandle<()>>,
}

#[derive(Clone)]
pub enum FakeValue {
    String(Vec<u8>),
    List(Vec<Vec<u8>>),
    Hash(BTreeMap<Vec<u8>, Vec<u8>>),
    Set(HashSet<Vec<u8>>),
}

impl FakeRedis {
    pub fn start() -> std::io::Result<Self> {
        Self::with_options(false, false)
    }

    pub fn fail_auth() -> std::io::Result<Self> {
        Self::with_options(true, false)
    }

    pub fn fail_exec() -> std::io::Result<Self> {
        Self::with_options(false, true)
    }

    fn with_options(auth_refused: bool, exec_error: bool) -> std::io::Result<Self> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let commands = Arc::new(Mutex::new(Vec::new()));
        let data = Arc::new(Mutex::new(seed_data()));
        let log = Arc::clone(&commands);
        let store = Arc::clone(&data);
        let worker = thread::spawn(move || {
            if let Ok((stream, _)) = listener.accept() {
                serve(stream, log, store, auth_refused, exec_error);
            }
        });
        Ok(Self {
            port,
            commands,
            data,
            worker: Some(worker),
        })
    }

    pub fn set_list(&self, values: Vec<Vec<u8>>) {
        if let Ok(mut data) = self.data.lock() {
            data.insert(b"list-key".to_vec(), FakeValue::List(values));
        }
    }

    pub fn list(&self) -> Vec<Vec<u8>> {
        self.data
            .lock()
            .ok()
            .and_then(|data| match data.get(b"list-key".as_slice()) {
                Some(FakeValue::List(values)) => Some(values.clone()),
                _ => None,
            })
            .unwrap_or_default()
    }
}

fn seed_data() -> HashMap<Vec<u8>, FakeValue> {
    HashMap::from([
        (b"string-key".to_vec(), FakeValue::String(b"v".to_vec())),
        (
            b"binary-key".to_vec(),
            FakeValue::String(vec![0xff, 0xfe, 0xfd]),
        ),
        (
            b"list-key".to_vec(),
            FakeValue::List(vec![
                b"a".to_vec(),
                b"b".to_vec(),
                b"c".to_vec(),
                b"d".to_vec(),
                b"e".to_vec(),
            ]),
        ),
        (
            b"hash-key".to_vec(),
            FakeValue::Hash(BTreeMap::from([(b"theme".to_vec(), b"light".to_vec())])),
        ),
        (
            b"nil-exec-key".to_vec(),
            FakeValue::Hash(BTreeMap::from([(b"theme".to_vec(), b"light".to_vec())])),
        ),
        (
            b"set-key".to_vec(),
            FakeValue::Set(HashSet::from([b"member".to_vec()])),
        ),
    ])
}

impl Drop for FakeRedis {
    fn drop(&mut self) {
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn line(reader: &mut BufReader<TcpStream>) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader.read_until(b'\n', &mut bytes)?;
    if bytes.len() < 2 {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    bytes.truncate(bytes.len() - 2);
    Ok(bytes)
}

fn command(reader: &mut BufReader<TcpStream>) -> std::io::Result<Vec<Vec<u8>>> {
    let count = line(reader)?
        .strip_prefix(b"*")
        .and_then(|text| std::str::from_utf8(text).ok())
        .and_then(|text| text.parse::<usize>().ok())
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidData))?;
    (0..count)
        .map(|_| {
            let size = line(reader)?
                .strip_prefix(b"$")
                .and_then(|text| std::str::from_utf8(text).ok())
                .and_then(|text| text.parse::<usize>().ok())
                .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::InvalidData))?;
            let mut bytes = vec![0; size + 2];
            reader.read_exact(&mut bytes)?;
            bytes.truncate(size);
            Ok(bytes)
        })
        .collect()
}

struct Session {
    abort_exec: bool,
    in_multi: bool,
    queued: Vec<Vec<Vec<u8>>>,
}

fn serve(
    stream: TcpStream,
    commands: Arc<Mutex<Vec<Vec<Vec<u8>>>>>,
    data: Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
    auth_refused: bool,
    exec_error: bool,
) {
    let Ok(writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    let mut writer = writer;
    let mut session = Session {
        abort_exec: false,
        in_multi: false,
        queued: Vec::new(),
    };
    while let Ok(args) = command(&mut reader) {
        if let Ok(mut log) = commands.lock() {
            log.push(args.clone());
        }
        if handle_auth(&args, &mut writer, auth_refused) {
            break;
        }
        if let Some(keep_going) =
            handle_transaction(&args, &mut writer, &mut session, &data, exec_error)
        {
            if !keep_going {
                break;
            }
            continue;
        }
        if args
            .first()
            .is_some_and(|name| name.eq_ignore_ascii_case(b"WATCH"))
        {
            session.abort_exec = args.get(1).is_some_and(|key| key == b"nil-exec-key");
        }
        let reply = command_reply(&args, &data);
        if writer.write_all(&reply).is_err() {
            break;
        }
    }
}

fn handle_auth(args: &[Vec<u8>], writer: &mut TcpStream, refused: bool) -> bool {
    if refused
        && args
            .first()
            .is_some_and(|name| name.eq_ignore_ascii_case(b"AUTH"))
    {
        let _ = writer.write_all(b"-WRONGPASS invalid username or password\r\n");
        true
    } else {
        false
    }
}

fn handle_transaction(
    args: &[Vec<u8>],
    writer: &mut TcpStream,
    session: &mut Session,
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
    exec_error: bool,
) -> Option<bool> {
    let name = args.first()?;
    if name.eq_ignore_ascii_case(b"MULTI") {
        session.in_multi = true;
        session.queued.clear();
        return Some(writer.write_all(b"+OK\r\n").is_ok());
    }
    if session.in_multi
        && !name.eq_ignore_ascii_case(b"EXEC")
        && !name.eq_ignore_ascii_case(b"DISCARD")
    {
        session.queued.push(args.to_vec());
        return Some(writer.write_all(b"+QUEUED\r\n").is_ok());
    }
    if name.eq_ignore_ascii_case(b"DISCARD") {
        session.in_multi = false;
        session.queued.clear();
        return Some(writer.write_all(b"+OK\r\n").is_ok());
    }
    if !name.eq_ignore_ascii_case(b"EXEC") {
        return None;
    }
    session.in_multi = false;
    if session.abort_exec {
        session.abort_exec = false;
        return Some(writer.write_all(b"$-1\r\n").is_ok());
    }
    if exec_error {
        session.queued.clear();
        return Some(
            writer
                .write_all(b"*1\r\n-WRONGTYPE injected error\r\n")
                .is_ok(),
        );
    }
    let mut reply = format!("*{}\r\n", session.queued.len()).into_bytes();
    for args in session.queued.drain(..) {
        reply.extend_from_slice(&data_reply(&args, data).unwrap_or_else(|| b"+OK\r\n".to_vec()));
    }
    Some(writer.write_all(&reply).is_ok())
}

fn command_reply(args: &[Vec<u8>], data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>) -> Vec<u8> {
    let Some(name) = args.first() else {
        return b"-ERR empty command\r\n".to_vec();
    };
    let key = args.get(1).map(Vec::as_slice).unwrap_or_default();
    if name.eq_ignore_ascii_case(b"SCAN") {
        return scan_reply();
    }
    if name.eq_ignore_ascii_case(b"LRANGE") {
        return list_range(args, key, data);
    }
    if name.eq_ignore_ascii_case(b"LINDEX") {
        return list_index(args, data);
    }
    if name.eq_ignore_ascii_case(b"LLEN") {
        return list_len(key, data);
    }
    if name.eq_ignore_ascii_case(b"LPOS") {
        return b"$-1\r\n".to_vec();
    }
    if name.eq_ignore_ascii_case(b"HSCAN") {
        return hash_scan(key, args, data);
    }
    if name.eq_ignore_ascii_case(b"XREVRANGE") {
        return stream_reply();
    }
    scalar_reply(args, name, key, data)
}

fn scalar_reply(
    args: &[Vec<u8>],
    name: &[u8],
    key: &[u8],
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
) -> Vec<u8> {
    if name.eq_ignore_ascii_case(b"TYPE") {
        return type_reply(key, data);
    }
    if name.eq_ignore_ascii_case(b"GET") {
        return string_reply(key, data);
    }
    if name.eq_ignore_ascii_case(b"GETRANGE") {
        return string_range(args, key, data);
    }
    if name.eq_ignore_ascii_case(b"HGET") {
        let value = data.lock().ok().and_then(|map| match map.get(key) {
            Some(FakeValue::Hash(values)) => {
                args.get(2).and_then(|field| values.get(field)).cloned()
            }
            _ => None,
        });
        return value
            .as_deref()
            .map(bulk)
            .unwrap_or_else(|| b"$-1\r\n".to_vec());
    }
    if name.eq_ignore_ascii_case(b"HEXISTS") || name.eq_ignore_ascii_case(b"SISMEMBER") {
        return membership_reply(
            name,
            key,
            args.get(2).map(Vec::as_slice).unwrap_or_default(),
            data,
        );
    }
    if name.eq_ignore_ascii_case(b"HSTRLEN") {
        let length = data.lock().ok().and_then(|map| match map.get(key) {
            Some(FakeValue::Hash(values)) => values.get(args.get(2)?).map(Vec::len),
            _ => None,
        });
        return format!(":{}\r\n", length.unwrap_or_default()).into_bytes();
    }
    if name.eq_ignore_ascii_case(b"STRLEN") && key == b"hash-key" {
        return b"-WRONGTYPE Operation against a key holding the wrong kind of value\r\n".to_vec();
    }
    if [b"STRLEN".as_slice(), b"HLEN", b"SCARD"].contains(&name) {
        return collection_len(name, key, data);
    }
    static_reply(name)
}

fn static_reply(name: &[u8]) -> Vec<u8> {
    let response: &[u8] = if name.eq_ignore_ascii_case(b"SSCAN") {
        b"*2\r\n$1\r\n0\r\n*1\r\n$6\r\nmember\r\n"
    } else if name.eq_ignore_ascii_case(b"ZRANGE") {
        b"*2\r\n$6\r\nmember\r\n$1\r\n2\r\n"
    } else if name.eq_ignore_ascii_case(b"PTTL") {
        b":-1\r\n"
    } else if [b"ZCARD".as_slice(), b"XLEN"].contains(&name) {
        b":1\r\n"
    } else {
        b"+OK\r\n"
    };
    response.to_vec()
}

fn membership_reply(
    name: &[u8],
    key: &[u8],
    member: &[u8],
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
) -> Vec<u8> {
    let exists = data
        .lock()
        .ok()
        .and_then(|map| match map.get(key) {
            Some(FakeValue::Hash(fields)) if name.eq_ignore_ascii_case(b"HEXISTS") => {
                Some(fields.contains_key(member))
            }
            Some(FakeValue::Set(members)) if name.eq_ignore_ascii_case(b"SISMEMBER") => {
                Some(members.contains(member))
            }
            _ => None,
        })
        .unwrap_or(false);
    format!(":{}\r\n", u8::from(exists)).into_bytes()
}

fn type_reply(key: &[u8], data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>) -> Vec<u8> {
    let kind = data
        .lock()
        .ok()
        .and_then(|map| {
            map.get(key).map(|value| match value {
                FakeValue::String(_) => "string",
                FakeValue::List(_) => "list",
                FakeValue::Hash(_) => "hash",
                FakeValue::Set(_) => "set",
            })
        })
        .unwrap_or_else(|| {
            if key == b"zset-key" {
                "zset"
            } else if key == b"stream-key" {
                "stream"
            } else if key.starts_with(b"key-") {
                "string"
            } else {
                "none"
            }
        });
    format!("+{kind}\r\n").into_bytes()
}

fn collection_len(
    name: &[u8],
    key: &[u8],
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
) -> Vec<u8> {
    let count = data
        .lock()
        .ok()
        .and_then(|map| match map.get(key) {
            Some(FakeValue::String(value)) if name.eq_ignore_ascii_case(b"STRLEN") => {
                Some(value.len())
            }
            Some(FakeValue::Hash(value)) if name.eq_ignore_ascii_case(b"HLEN") => Some(value.len()),
            Some(FakeValue::Set(value)) if name.eq_ignore_ascii_case(b"SCARD") => Some(value.len()),
            _ => None,
        })
        .unwrap_or(1);
    format!(":{count}\r\n").into_bytes()
}

fn scan_reply() -> Vec<u8> {
    let mut reply = b"*2\r\n$1\r\n0\r\n*1200\r\n".to_vec();
    for index in 0..1200 {
        let key = format!("key-{index}");
        reply.extend_from_slice(format!("${}\r\n{}\r\n", key.len(), key).as_bytes());
    }
    reply
}

fn list_range(
    args: &[Vec<u8>],
    key: &[u8],
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
) -> Vec<u8> {
    let values = data
        .lock()
        .ok()
        .and_then(|map| match map.get(key) {
            Some(FakeValue::List(values)) => Some(values.clone()),
            _ => None,
        })
        .unwrap_or_default();
    let start = args
        .get(2)
        .and_then(|arg| std::str::from_utf8(arg).ok())
        .and_then(|arg| arg.parse::<usize>().ok())
        .unwrap_or(0);
    let stop = args
        .get(3)
        .and_then(|arg| std::str::from_utf8(arg).ok())
        .and_then(|arg| arg.parse::<usize>().ok())
        .unwrap_or(usize::MAX);
    let selected = values
        .into_iter()
        .skip(start)
        .take(stop.saturating_sub(start).saturating_add(1))
        .collect::<Vec<_>>();
    let mut reply = format!("*{}\r\n", selected.len()).into_bytes();
    for value in selected {
        reply.extend_from_slice(&bulk(&value));
    }
    reply
}

fn string_reply(key: &[u8], data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>) -> Vec<u8> {
    let value = data.lock().ok().and_then(|map| match map.get(key) {
        Some(FakeValue::String(value)) => Some(value.clone()),
        _ => None,
    });
    value
        .as_deref()
        .map(bulk)
        .unwrap_or_else(|| b"$-1\r\n".to_vec())
}

fn string_range(
    args: &[Vec<u8>],
    key: &[u8],
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
) -> Vec<u8> {
    let value = data.lock().ok().and_then(|map| match map.get(key) {
        Some(FakeValue::String(value)) => Some(value.clone()),
        _ => None,
    });
    let Some(value) = value else {
        return b"$-1\r\n".to_vec();
    };
    let start = args
        .get(2)
        .and_then(|arg| std::str::from_utf8(arg).ok())
        .and_then(|arg| arg.parse::<usize>().ok())
        .unwrap_or(0);
    let end = args
        .get(3)
        .and_then(|arg| std::str::from_utf8(arg).ok())
        .and_then(|arg| arg.parse::<usize>().ok())
        .unwrap_or(value.len().saturating_sub(1));
    if start >= value.len() || end < start {
        return bulk(&[]);
    }
    bulk(&value[start..=end.min(value.len().saturating_sub(1))])
}

fn list_index(args: &[Vec<u8>], data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>) -> Vec<u8> {
    let index = args
        .get(2)
        .and_then(|value| std::str::from_utf8(value).ok())
        .and_then(|value| value.parse::<usize>().ok());
    let value = index.and_then(|index| {
        data.lock()
            .ok()?
            .get(args.get(1)?.as_slice())
            .and_then(|value| match value {
                FakeValue::List(values) => values.get(index).cloned(),
                _ => None,
            })
    });
    value
        .as_deref()
        .map(bulk)
        .unwrap_or_else(|| b"$-1\r\n".to_vec())
}

fn list_len(key: &[u8], data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>) -> Vec<u8> {
    let len = data
        .lock()
        .ok()
        .and_then(|map| match map.get(key) {
            Some(FakeValue::List(values)) => Some(values.len()),
            _ => None,
        })
        .unwrap_or_default();
    format!(":{len}\r\n").into_bytes()
}

fn hash_scan(
    key: &[u8],
    args: &[Vec<u8>],
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
) -> Vec<u8> {
    if args.get(2).is_some_and(|cursor| cursor == b"0") {
        b"*2\r\n$1\r\n2\r\n*0\r\n".to_vec()
    } else {
        let fields = data
            .lock()
            .ok()
            .and_then(|map| match map.get(key) {
                Some(FakeValue::Hash(fields)) => Some(fields.clone()),
                _ => None,
            })
            .unwrap_or_default();
        let mut reply = format!("*2\r\n$1\r\n0\r\n*{}\r\n", fields.len() * 2).into_bytes();
        for (field, value) in fields {
            reply.extend_from_slice(&bulk(&field));
            reply.extend_from_slice(&bulk(&value));
        }
        reply
    }
}

fn stream_reply() -> Vec<u8> {
    b"*2\r\n*2\r\n$3\r\n2-0\r\n*2\r\n$5\r\nother\r\n$5\r\nvalue\r\n*2\r\n$3\r\n1-0\r\n*2\r\n$5\r\nfield\r\n$5\r\nvalue\r\n".to_vec()
}

fn bulk(value: &[u8]) -> Vec<u8> {
    let mut reply = format!("${}\r\n", value.len()).into_bytes();
    reply.extend_from_slice(value);
    reply.extend_from_slice(b"\r\n");
    reply
}

fn data_reply(args: &[Vec<u8>], data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>) -> Option<Vec<u8>> {
    let name = args.first()?.as_slice();
    let key = args.get(1)?;
    if name.eq_ignore_ascii_case(b"SET") {
        return set_string(args, key, data);
    }
    if name.eq_ignore_ascii_case(b"HSET") || name.eq_ignore_ascii_case(b"HDEL") {
        return hash_change(args, key, data);
    }
    if name.eq_ignore_ascii_case(b"SADD") || name.eq_ignore_ascii_case(b"SREM") {
        return set_change(args, key, data);
    }
    list_change(args, key, data)
}

fn set_string(
    args: &[Vec<u8>],
    key: &[u8],
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
) -> Option<Vec<u8>> {
    data.lock()
        .ok()?
        .insert(key.to_vec(), FakeValue::String(args.get(2)?.clone()));
    Some(b"+OK\r\n".to_vec())
}

fn hash_change(
    args: &[Vec<u8>],
    key: &[u8],
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
) -> Option<Vec<u8>> {
    let mut data = data.lock().ok()?;
    let Some(FakeValue::Hash(fields)) = data.get_mut(key) else {
        return None;
    };
    if args[0].eq_ignore_ascii_case(b"HSET") {
        fields.insert(args.get(2)?.clone(), args.get(3)?.clone());
        Some(b":1\r\n".to_vec())
    } else {
        Some(
            format!(
                ":{}\r\n",
                if fields.remove(args.get(2)?).is_some() {
                    1
                } else {
                    0
                }
            )
            .into_bytes(),
        )
    }
}

fn set_change(
    args: &[Vec<u8>],
    key: &[u8],
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
) -> Option<Vec<u8>> {
    let mut data = data.lock().ok()?;
    let Some(FakeValue::Set(members)) = data.get_mut(key) else {
        return None;
    };
    let member = args.get(2)?;
    let changed = if args[0].eq_ignore_ascii_case(b"SADD") {
        members.insert(member.clone())
    } else {
        members.remove(member)
    };
    Some(format!(":{}\r\n", if changed { 1 } else { 0 }).into_bytes())
}

fn list_change(
    args: &[Vec<u8>],
    key: &[u8],
    data: &Arc<Mutex<HashMap<Vec<u8>, FakeValue>>>,
) -> Option<Vec<u8>> {
    let mut data = data.lock().ok()?;
    let Some(FakeValue::List(list)) = data.get_mut(key) else {
        return None;
    };
    if args[0].eq_ignore_ascii_case(b"LSET") {
        let index = std::str::from_utf8(args.get(2)?)
            .ok()?
            .parse::<usize>()
            .ok()?;
        *list.get_mut(index)? = args.get(3)?.clone();
        return Some(b"+OK\r\n".to_vec());
    }
    if args[0].eq_ignore_ascii_case(b"RPUSH") {
        list.push(args.get(2)?.clone());
        return Some(format!(":{}\r\n", list.len()).into_bytes());
    }
    if args[0].eq_ignore_ascii_case(b"LREM") {
        list.retain(|value| args.get(3) != Some(value));
        return Some(format!(":{}\r\n", list.len()).into_bytes());
    }
    None
}
