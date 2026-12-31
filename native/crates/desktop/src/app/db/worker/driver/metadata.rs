//! Column metadata loading for tables and the explorer.

use dawsha_db::{
    connection::ResolvedConnection,
    edit_apply::{EditColumn, EditInfo},
    mongo_client::MongoClient,
    mysql_client::MysqlClient,
    postgres_client::PostgresClient,
    redis_client::RedisClient,
    sqlite_client::SqliteClient,
    sqlserver_client::SqlServerClient,
    types::Engine,
};
use std::path::Path;

/// A table's columns, key and why it cannot be edited.
pub(crate) fn edit_info(
    connection: &ResolvedConnection,
    schema: &str,
    table: &str,
) -> Result<EditInfo, String> {
    match connection.engine {
        Engine::Sqlite => {
            SqliteClient::open(Path::new(&connection.file), connection.read_only)?.edit_info(table)
        }
        Engine::Postgres => PostgresClient::connect(connection, 10_000)?.edit_info(schema, table),
        Engine::Mysql => MysqlClient::connect(connection, 10_000)?.edit_info(schema, table),
        Engine::SqlServer => SqlServerClient::connect(connection, 10_000)?.edit_info(schema, table),
        Engine::MongoDb => {
            let columns = MongoClient::connect_resolved(connection, 10_000)?
                .columns(schema, table)?
                .into_iter()
                .map(|column| EditColumn {
                    name: column.name,
                    type_name: column.kind.clone(),
                    kind: column.kind,
                    nullable: column.nullable,
                    read_only: true,
                    auto: false,
                    has_default: false,
                })
                .collect();
            Ok(EditInfo {
                schema: schema.into(),
                table: table.into(),
                key: Vec::new(),
                columns,
                reason: Some("MongoDB documents are read only here.".into()),
            })
        }
        Engine::Redis => RedisClient::connect(connection, 10_000)?.edit_info(table),
    }
}
