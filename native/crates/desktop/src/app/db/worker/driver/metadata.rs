//! Reads table column metadata for the database explorer and Ask agent prompt.

use dawsha_db::{
    connection::ResolvedConnection,
    mongo_client::MongoClient,
    mysql_client::MysqlClient,
    postgres_client::PostgresClient,
    sqlite_client::SqliteClient,
    sqlserver_client::SqlServerClient,
    types::{DbColumn, Driver, Engine, RunOptions},
};
use std::path::Path;

pub(crate) fn edit_info(
    connection: &ResolvedConnection,
    schema: &str,
    table: &str,
) -> Result<Vec<DbColumn>, String> {
    match connection.engine {
        Engine::Sqlite => {
            let client = SqliteClient::open(Path::new(&connection.file), true)?;
            let quoted = table.replace('\'', "''");
            let result = client.query(
                &format!("SELECT name,type,\"notnull\",pk FROM pragma_table_info('{quoted}')"),
                RunOptions {
                    max_rows: 80,
                    timeout_ms: 3_000,
                    read_only: true,
                },
            )?;
            Ok(result
                .rows
                .into_iter()
                .filter_map(|row| {
                    Some(DbColumn {
                        name: row.first()?.as_str()?.to_string(),
                        kind: row.get(1)?.as_str().unwrap_or_default().to_string(),
                        nullable: row.get(2)?.as_i64() == Some(0),
                        primary: row.get(3)?.as_i64().is_some_and(|key| key > 0),
                    })
                })
                .collect())
        }
        Engine::Postgres => PostgresClient::connect(connection, 10_000)?.columns(schema, table),
        Engine::Mysql => MysqlClient::connect(connection, 10_000)?.columns(schema, table),
        Engine::SqlServer => SqlServerClient::connect(connection, 10_000)?.columns(schema, table),
        Engine::MongoDb => {
            MongoClient::connect_resolved(connection, 10_000)?.columns(schema, table)
        }
    }
}
