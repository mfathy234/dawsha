//! Maps engine catalog columns and keys into editable table metadata.
use crate::edit_apply::{EditColumn, EditInfo};
use serde_json::Value;

/// Parameterized catalog query function supplied by a SQL driver.
pub type CatalogRows<'a> = dyn FnMut(&str, &[Value]) -> Result<Vec<Vec<Value>>, String> + 'a;

/// Raw catalog column metadata before shared type classification.
#[derive(Clone, Debug)]
pub struct RawColumn {
    pub name: String,
    pub kind: String,
    pub nullable: bool,
    pub has_default: bool,
    pub auto: bool,
    pub read_only: bool,
}
/// Raw catalog index member.
#[derive(Clone, Debug)]
pub struct RawKey {
    pub index: String,
    pub primary: bool,
    pub column: String,
}
/// Builds shared metadata, preferring a valid primary key then a unique non-null key.
pub fn build_info(
    schema: &str,
    table: &str,
    is_table: bool,
    raw: Vec<RawColumn>,
    keys: Vec<RawKey>,
) -> EditInfo {
    let columns: Vec<_> = raw
        .into_iter()
        .map(|c| EditColumn {
            name: c.name,
            kind: classify(&c.kind).into(),
            type_name: c.kind.to_ascii_lowercase(),
            nullable: c.nullable,
            has_default: c.has_default,
            auto: c.auto,
            read_only: c.read_only,
        })
        .collect();
    if !is_table {
        return EditInfo {
            schema: schema.into(),
            table: table.into(),
            columns,
            key: Vec::new(),
            reason: Some(format!(
                "{table} is a view, so its rows cannot be changed here."
            )),
        };
    }
    let mut groups: Vec<(String, bool, Vec<String>)> = Vec::new();
    for key in keys {
        if let Some(group) = groups.iter_mut().find(|g| g.0 == key.index) {
            group.2.push(key.column);
        } else {
            groups.push((key.index, key.primary, vec![key.column]));
        }
    }
    groups.sort_by_key(|g| !g.1);
    for (_, primary, names) in groups {
        let valid = names.iter().all(|name| {
            columns.iter().find(|c| &c.name == name).is_some_and(|c| {
                ["int", "decimal", "text", "uuid", "date", "datetime", "time"]
                    .contains(&c.kind.as_str())
                    && (primary || !c.nullable)
            })
        });
        if valid {
            return EditInfo {
                schema: schema.into(),
                table: table.into(),
                columns,
                key: names,
                reason: None,
            };
        }
    }
    EditInfo { schema: schema.into(), table: table.into(), columns, key: Vec::new(), reason: Some(format!("{table} has no primary key or unique key Dawsha can use, so it cannot tell which row a change belongs to.")) }
}
fn classify(kind: &str) -> &'static str {
    let t = kind.to_ascii_lowercase();
    if t.contains("bool") {
        "bool"
    } else if t.contains("int") || t.contains("serial") {
        "int"
    } else if t.contains("decimal") || t.contains("numeric") {
        "decimal"
    } else if t.contains("float") || t.contains("real") || t.contains("double") {
        "float"
    } else if t.contains("uuid") || t.contains("uniqueidentifier") {
        "uuid"
    } else if t == "date" {
        "date"
    } else if t.contains("time") {
        "datetime"
    } else if t.contains("json") {
        "json"
    } else if t.contains("char") || t.contains("text") || t.contains("clob") {
        "text"
    } else {
        "other"
    }
}

/// Reads PostgreSQL table, column, and valid unique-key metadata.
pub fn read_postgres(
    rows: &mut CatalogRows<'_>,
    schema: &str,
    table: &str,
) -> Result<EditInfo, String> {
    let kind = rows("SELECT c.relkind FROM pg_class c JOIN pg_namespace n ON n.oid=c.relnamespace WHERE n.nspname=$1 AND c.relname=$2", &[Value::String(schema.into()), Value::String(table.into())])?;
    let columns = rows("SELECT column_name,data_type,is_nullable,character_maximum_length,numeric_precision,numeric_scale,column_default IS NOT NULL,is_identity,identity_generation,is_generated FROM information_schema.columns WHERE table_schema=$1 AND table_name=$2 ORDER BY ordinal_position", &[Value::String(schema.into()), Value::String(table.into())])?;
    let keys = rows("SELECT i.relname,ix.indisprimary,a.attname FROM pg_index ix JOIN pg_class t ON t.oid=ix.indrelid JOIN pg_namespace n ON n.oid=t.relnamespace JOIN pg_class i ON i.oid=ix.indexrelid CROSS JOIN LATERAL unnest(ix.indkey::int2[]) WITH ORDINALITY AS k(attnum,ord) JOIN pg_attribute a ON a.attrelid=t.oid AND a.attnum=k.attnum WHERE n.nspname=$1 AND t.relname=$2 AND ix.indisunique AND ix.indisvalid AND ix.indpred IS NULL AND ix.indexprs IS NULL AND k.attnum>0 ORDER BY ix.indisprimary DESC,i.relname,k.ord", &[Value::String(schema.into()), Value::String(table.into())])?;
    let raw = columns
        .iter()
        .map(|r| RawColumn {
            name: string(r, 0),
            kind: sized(&string(r, 1), r.get(3), r.get(4), r.get(5)),
            nullable: string(r, 2).eq_ignore_ascii_case("yes"),
            has_default: truth(r.get(6)) || truth(r.get(7)),
            auto: truth(r.get(7)) || string(r, 6).starts_with("nextval("),
            read_only: string(r, 8) == "ALWAYS" || string(r, 9) == "ALWAYS",
        })
        .collect();
    let keys = keys
        .iter()
        .map(|r| RawKey {
            index: string(r, 0),
            primary: truth(r.get(1)),
            column: string(r, 2),
        })
        .collect();
    Ok(build_info(
        schema,
        table,
        matches!(
            kind.first().and_then(|r| r.first()).and_then(Value::as_str),
            Some("r" | "p")
        ),
        raw,
        keys,
    ))
}

/// Reads MySQL table, column, and non-prefix unique-key metadata.
pub fn read_mysql(
    rows: &mut CatalogRows<'_>,
    schema: &str,
    table: &str,
) -> Result<EditInfo, String> {
    let args = [Value::String(schema.into()), Value::String(table.into())];
    let kind = rows(
        "SELECT table_type FROM information_schema.tables WHERE table_schema=? AND table_name=?",
        &args,
    )?;
    let columns = rows("SELECT column_name,column_type,is_nullable,column_default IS NOT NULL,extra FROM information_schema.columns WHERE table_schema=? AND table_name=? ORDER BY ordinal_position", &args)?;
    let keys = rows("SELECT index_name,column_name,sub_part FROM information_schema.statistics WHERE table_schema=? AND table_name=? AND non_unique=0 ORDER BY index_name='PRIMARY' DESC,index_name,seq_in_index", &args)?;
    let raw = columns
        .iter()
        .map(|r| {
            let extra = string(r, 4);
            RawColumn {
                name: string(r, 0),
                kind: string(r, 1),
                nullable: string(r, 2).eq_ignore_ascii_case("yes"),
                has_default: truth(r.get(3))
                    || extra.to_ascii_lowercase().contains("auto_increment"),
                auto: extra.to_ascii_lowercase().contains("auto_increment"),
                read_only: extra.to_ascii_uppercase().contains("GENERATED"),
            }
        })
        .collect();
    let prefixed: Vec<String> = keys
        .iter()
        .filter(|r| !r.get(2).is_none_or(Value::is_null))
        .map(|r| string(r, 0))
        .collect();
    let usable = keys
        .iter()
        .filter(|r| !prefixed.contains(&string(r, 0)))
        .map(|r| RawKey {
            index: string(r, 0),
            primary: string(r, 0) == "PRIMARY",
            column: string(r, 1),
        })
        .collect();
    Ok(build_info(
        schema,
        table,
        kind.first()
            .is_some_and(|r| string(r, 0).eq_ignore_ascii_case("BASE TABLE")),
        raw,
        usable,
    ))
}

/// Reads SQL Server table, column, and unfiltered unique-key metadata.
pub fn read_sql_server(
    rows: &mut CatalogRows<'_>,
    schema: &str,
    table: &str,
) -> Result<EditInfo, String> {
    let args = [Value::String(schema.into()), Value::String(table.into())];
    let object = "OBJECT_ID(QUOTENAME(@p1)+N'.'+QUOTENAME(@p2))";
    let kind = rows(
        &format!("SELECT type FROM sys.objects WHERE object_id={object}"),
        &args,
    )?;
    let columns = rows(&format!("SELECT c.name,ISNULL(ty.name,N'clr'),c.is_nullable,CASE WHEN ty.name IN (N'nvarchar',N'nchar') AND c.max_length>0 THEN c.max_length/2 ELSE c.max_length END,c.precision,c.scale,CASE WHEN c.default_object_id<>0 THEN 1 ELSE 0 END,c.is_identity,CASE WHEN c.is_computed=1 OR ty.name IN (N'timestamp',N'rowversion') THEN 1 ELSE 0 END FROM sys.columns c LEFT JOIN sys.types ty ON ty.system_type_id=c.system_type_id AND ty.user_type_id=ty.system_type_id WHERE c.object_id={object} ORDER BY c.column_id"), &args)?;
    let keys = rows(&format!("SELECT i.name,i.is_primary_key,col.name FROM sys.indexes i JOIN sys.index_columns ic ON ic.object_id=i.object_id AND ic.index_id=i.index_id JOIN sys.columns col ON col.object_id=ic.object_id AND col.column_id=ic.column_id WHERE i.object_id={object} AND i.is_unique=1 AND i.has_filter=0 AND ic.is_included_column=0 AND ic.key_ordinal>0 ORDER BY i.is_primary_key DESC,i.name,ic.key_ordinal"), &args)?;
    let raw = columns
        .iter()
        .map(|r| {
            let ty = string(r, 1);
            RawColumn {
                name: string(r, 0),
                kind: sized(
                    &ty,
                    if ty.to_ascii_lowercase().contains("char")
                        || ty.to_ascii_lowercase().contains("binary")
                    {
                        r.get(3)
                    } else {
                        None
                    },
                    r.get(4),
                    r.get(5),
                ),
                nullable: truth(r.get(2)),
                has_default: truth(r.get(6)) || truth(r.get(7)),
                auto: truth(r.get(7)),
                read_only: truth(r.get(7)) || truth(r.get(8)),
            }
        })
        .collect();
    let keys = keys
        .iter()
        .map(|r| RawKey {
            index: string(r, 0),
            primary: truth(r.get(1)),
            column: string(r, 2),
        })
        .collect();
    Ok(build_info(
        schema,
        table,
        kind.first().is_some_and(|r| string(r, 0).trim() == "U"),
        raw,
        keys,
    ))
}

fn string(row: &[Value], index: usize) -> String {
    row.get(index)
        .map(|v| {
            if let Some(s) = v.as_str() {
                s.to_owned()
            } else {
                v.to_string()
            }
        })
        .unwrap_or_default()
}
fn truth(value: Option<&Value>) -> bool {
    matches!(value, Some(Value::Bool(true)))
        || value.and_then(Value::as_i64).is_some_and(|n| n != 0)
        || value.and_then(Value::as_u64).is_some_and(|n| n != 0)
        || value.and_then(Value::as_str).is_some_and(|s| {
            ["1", "t", "true", "yes", "y"].contains(&s.to_ascii_lowercase().as_str())
        })
}
fn sized(
    kind: &str,
    length: Option<&Value>,
    precision: Option<&Value>,
    scale: Option<&Value>,
) -> String {
    let t = kind.to_ascii_lowercase();
    if (t.contains("char") || t.contains("text") || t.contains("binary"))
        && length.is_some_and(|v| !v.is_null())
    {
        let n = length.and_then(Value::as_i64).unwrap_or_default();
        if n == -1 {
            format!("{kind}(max)")
        } else {
            format!("{kind}({n})")
        }
    } else if ["numeric", "decimal"].contains(&t.as_str())
        && precision.is_some_and(|v| !v.is_null())
    {
        format!(
            "{kind}({}, {})",
            precision.and_then(Value::as_i64).unwrap_or_default(),
            scale.and_then(Value::as_i64).unwrap_or_default()
        )
        .replace(", ", ",")
    } else {
        kind.into()
    }
}
