//! Redis key metadata used by the explorer and agent tools.

use dawsha_db::{
    connection::ResolvedConnection, redis_client::RedisClient, redis_edit::RedisKeyInfo,
};

pub(crate) fn key_info(connection: &ResolvedConnection, key: &str) -> Result<RedisKeyInfo, String> {
    RedisClient::connect(connection, 10_000)?.key_info(key)
}
