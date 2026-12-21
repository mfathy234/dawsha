//! Column metadata loading for database explorer nodes.

use dawsha_db::{
    connection::ResolvedConnection, mongo_client::MongoClient, mysql_client::MysqlClient,
    postgres_client::PostgresClient, sqlite_client::SqliteClient,
    sqlserver_client::SqlServerClient, types::Engine,
};
use std::path::Path;

pub(crate) fn edit_info(
    connection: &ResolvedConnection,
    schema: &str,
    table: &str,
) -> Result<Vec<String>, String> {
    let columns = match connection.engine {
        Engine::Sqlite => {
            SqliteClient::open(Path::new(&connection.file), connection.read_only)?
                .edit_info(table)?
                .columns
        }
        Engine::Postgres => PostgresClient::connect(connection, 10_000)?
            .columns(schema, table)?
            .into_iter()
            .map(|column| dawsha_db::edit_apply::EditColumn {
                name: column.name,
                kind: column.kind,
                nullable: column.nullable,
                read_only: false,
                auto: false,
                has_default: false,
            })
            .collect(),
        Engine::Mysql => MysqlClient::connect(connection, 10_000)?
            .columns(schema, table)?
            .into_iter()
            .map(|column| dawsha_db::edit_apply::EditColumn {
                name: column.name,
                kind: column.kind,
                nullable: column.nullable,
                read_only: false,
                auto: false,
                has_default: false,
            })
            .collect(),
        Engine::SqlServer => SqlServerClient::connect(connection, 10_000)?
            .columns(schema, table)?
            .into_iter()
            .map(|column| dawsha_db::edit_apply::EditColumn {
                name: column.name,
                kind: column.kind,
                nullable: column.nullable,
                read_only: false,
                auto: false,
                has_default: false,
            })
            .collect(),
        Engine::MongoDb => MongoClient::connect_resolved(connection, 10_000)?
            .columns(schema, table)?
            .into_iter()
            .map(|column| dawsha_db::edit_apply::EditColumn {
                name: column.name,
                kind: column.kind,
                nullable: column.nullable,
                read_only: false,
                auto: false,
                has_default: false,
            })
            .collect(),
    };
    Ok(columns
        .into_iter()
        .map(|column| format!("{}  ·  {}", column.name, column.kind))
        .collect())
}
