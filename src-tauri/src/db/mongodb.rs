use async_trait::async_trait;
use bson::{doc, Bson, Document, Regex};
use futures_util::StreamExt;
use mongodb::options::{ClientOptions, FindOptions};
use mongodb::Client as MongoClient;
use serde_json::Value;
use std::time::Instant;

use super::types::*;
use super::DatabaseDriver;
use crate::error::{KanosError, KanosResult};

pub struct MongoDriver {
    config: ConnectionConfig,
    client: Option<MongoClient>,
    current_db: Option<String>,
}

impl MongoDriver {
    pub fn new(config: ConnectionConfig) -> Self {
        let current_db = config.database.clone();
        Self {
            config,
            client: None,
            current_db,
        }
    }

    fn get_client(&self) -> KanosResult<&MongoClient> {
        self.client
            .as_ref()
            .ok_or_else(|| KanosError::ConnectionFailed("Not connected".to_string()))
    }

    fn build_connection_string(config: &ConnectionConfig) -> String {
        if let Some(url) = &config.connection_url {
            return url.clone();
        }
        let host = config.host.as_deref().unwrap_or("localhost");
        let port = config.port.unwrap_or(27017);

        match (&config.username, &config.password) {
            (Some(user), Some(pass)) if !user.is_empty() => {
                let db = config.database.as_deref().unwrap_or("admin");
                format!("mongodb://{}:{}@{}:{}/{}", user, pass, host, port, db)
            }
            _ => format!("mongodb://{}:{}", host, port),
        }
    }

    /// Convert BSON Value to serde_json::Value
    fn bson_to_json(b: Bson) -> serde_json::Value {
        match b {
            Bson::Double(f) => serde_json::Number::from_f64(f)
                .map(serde_json::Value::Number)
                .unwrap_or_else(|| {
                    let value = if f.is_nan() {
                        "NaN"
                    } else if f.is_sign_positive() {
                        "Infinity"
                    } else {
                        "-Infinity"
                    };
                    serde_json::json!({ "$numberDouble": value })
                }),
            Bson::String(s) => serde_json::Value::String(s),
            Bson::Array(arr) => {
                serde_json::Value::Array(arr.into_iter().map(Self::bson_to_json).collect())
            }
            Bson::Document(doc) => {
                let map: serde_json::Map<String, serde_json::Value> = doc
                    .into_iter()
                    .map(|(k, v)| (k, Self::bson_to_json(v)))
                    .collect();
                serde_json::Value::Object(map)
            }
            Bson::Boolean(b) => serde_json::Value::Bool(b),
            Bson::Null => serde_json::Value::Null,
            Bson::Int32(i) => serde_json::json!(i),
            Bson::Int64(i) => serde_json::json!({ "$numberLong": i.to_string() }),
            Bson::ObjectId(oid) => serde_json::json!({ "$oid": oid.to_hex() }),
            Bson::DateTime(dt) => serde_json::json!({
                "$date": { "$numberLong": dt.timestamp_millis().to_string() }
            }),
            Bson::Timestamp(ts) => serde_json::json!({
                "$timestamp": { "t": ts.time, "i": ts.increment }
            }),
            Bson::Binary(bin) => Bson::Binary(bin).into_relaxed_extjson(),
            Bson::Decimal128(d) => serde_json::json!({ "$numberDecimal": d.to_string() }),
            Bson::RegularExpression(re) => serde_json::json!({
                "$regularExpression": { "pattern": re.pattern, "options": re.options }
            }),
            Bson::Undefined => serde_json::json!({ "$undefined": true }),
            Bson::JavaScriptCode(code) => serde_json::json!({ "$code": code }),
            Bson::Symbol(symbol) => serde_json::json!({ "$symbol": symbol }),
            Bson::MaxKey => serde_json::json!({ "$maxKey": 1 }),
            Bson::MinKey => serde_json::json!({ "$minKey": 1 }),
            other => other.into_relaxed_extjson(),
        }
    }

    fn json_to_bson(value: &Value) -> KanosResult<Bson> {
        match value {
            Value::Null => Ok(Bson::Null),
            Value::Bool(value) => Ok(Bson::Boolean(*value)),
            Value::Number(number) => {
                if let Some(value) = number.as_i64() {
                    Ok(i32::try_from(value)
                        .map(Bson::Int32)
                        .unwrap_or(Bson::Int64(value)))
                } else if let Some(value) = number.as_u64() {
                    i64::try_from(value)
                        .map(|value| {
                            i32::try_from(value)
                                .map(Bson::Int32)
                                .unwrap_or(Bson::Int64(value))
                        })
                        .map_err(|_| {
                            KanosError::ParseError(
                                "Unsigned integers above i64::MAX must use Extended JSON"
                                    .to_string(),
                            )
                        })
                } else {
                    number.as_f64().map(Bson::Double).ok_or_else(|| {
                        KanosError::ParseError("Invalid numeric value for MongoDB".to_string())
                    })
                }
            }
            Value::String(value) => Ok(Bson::String(value.clone())),
            Value::Array(values) => values
                .iter()
                .map(Self::json_to_bson)
                .collect::<KanosResult<Vec<_>>>()
                .map(Bson::Array),
            Value::Object(values) => {
                if values.contains_key("$kanos_type") {
                    if values.len() != 2 {
                        return Err(KanosError::ParseError(
                            "Invalid tagged MongoDB value".to_string(),
                        ));
                    }
                    return match values.get("$kanos_type").and_then(Value::as_str) {
                        Some("integer") => values
                            .get("value")
                            .and_then(Value::as_str)
                            .ok_or_else(|| {
                                KanosError::ParseError(
                                    "Tagged integer must contain a decimal string value"
                                        .to_string(),
                                )
                            })?
                            .parse::<i64>()
                            .map(Bson::Int64)
                            .map_err(|error| {
                                KanosError::ParseError(format!(
                                    "Invalid tagged MongoDB integer: {error}"
                                ))
                            }),
                        Some("blob") => {
                            let hex =
                                values.get("hex").and_then(Value::as_str).ok_or_else(|| {
                                    KanosError::ParseError(
                                        "Tagged binary value must contain a hex string".to_string(),
                                    )
                                })?;
                            if hex.len() % 2 != 0
                                || !hex.bytes().all(|byte| byte.is_ascii_hexdigit())
                            {
                                return Err(KanosError::ParseError(
                                    "Tagged binary value contains invalid hexadecimal data"
                                        .to_string(),
                                ));
                            }
                            let bytes = hex
                                .as_bytes()
                                .chunks_exact(2)
                                .map(|pair| {
                                    let hex = std::str::from_utf8(pair).map_err(|error| {
                                        KanosError::ParseError(format!(
                                            "Invalid tagged MongoDB binary value: {error}"
                                        ))
                                    })?;
                                    u8::from_str_radix(hex, 16).map_err(|error| {
                                        KanosError::ParseError(format!(
                                            "Invalid tagged MongoDB binary value: {error}"
                                        ))
                                    })
                                })
                                .collect::<KanosResult<Vec<_>>>()?;
                            Ok(Bson::Binary(bson::Binary {
                                subtype: bson::spec::BinarySubtype::Generic,
                                bytes,
                            }))
                        }
                        _ => Err(KanosError::ParseError(
                            "Unsupported tagged MongoDB value".to_string(),
                        )),
                    };
                }
                let extended_json = Bson::try_from(value.clone()).map_err(|error| {
                    KanosError::ParseError(format!("Invalid MongoDB Extended JSON value: {error}"))
                })?;
                if !matches!(extended_json, Bson::Document(_)) {
                    return Ok(extended_json);
                }

                let mut document = Document::new();
                for (key, value) in values {
                    document.insert(key, Self::json_to_bson(value)?);
                }
                Ok(Bson::Document(document))
            }
        }
    }

    fn field_value(value: &Value) -> KanosResult<Bson> {
        Self::json_to_bson(value)
    }

    fn selector_document(selectors: &[PkSelector]) -> KanosResult<Document> {
        if selectors.is_empty() {
            return Err(KanosError::ParseError(
                "MongoDB updates and deletes require a nonempty primary-key selector".to_string(),
            ));
        }

        let mut filter = Document::new();
        for selector in selectors {
            if filter.contains_key(&selector.column) {
                return Err(KanosError::ParseError(format!(
                    "Duplicate primary-key selector: {}",
                    selector.column
                )));
            }
            filter.insert(selector.column.clone(), Self::field_value(&selector.value)?);
        }
        Ok(filter)
    }

    fn filter_document(filters: &[TableFilter]) -> KanosResult<Document> {
        if filters.is_empty() {
            return Ok(Document::new());
        }

        let mut groups = Vec::<Bson>::new();
        let mut and_group = Vec::<Bson>::new();

        for (index, filter) in filters.iter().enumerate() {
            and_group.push(Bson::Document(Self::filter_predicate(filter)?));
            let ends_group =
                index + 1 == filters.len() || filter.connector == Some(FilterConnector::Or);
            if ends_group {
                groups.push(if and_group.len() == 1 {
                    and_group.pop().expect("group has one predicate")
                } else {
                    Bson::Document(doc! { "$and": and_group })
                });
                and_group = Vec::new();
            }
        }

        if groups.len() == 1 {
            match groups.pop().expect("group has one predicate") {
                Bson::Document(document) => Ok(document),
                _ => unreachable!("filter groups are documents"),
            }
        } else {
            Ok(doc! { "$or": groups })
        }
    }

    fn filter_predicate(filter: &TableFilter) -> KanosResult<Document> {
        if filter.field.is_empty() {
            return Err(KanosError::ParseError(
                "MongoDB filter fields must not be empty".to_string(),
            ));
        }

        let value = || {
            filter
                .value
                .as_ref()
                .ok_or_else(|| KanosError::ParseError("Filter value is required".to_string()))
                .and_then(Self::field_value)
        };
        let predicate = match filter.operator {
            FilterOperator::IsNull => Bson::Null,
            FilterOperator::IsNotNull => doc! { "$ne": Bson::Null }.into(),
            FilterOperator::Equals => value()?,
            FilterOperator::NotEquals => doc! { "$ne": value()? }.into(),
            FilterOperator::LessThan => doc! { "$lt": value()? }.into(),
            FilterOperator::LessThanOrEqual => doc! { "$lte": value()? }.into(),
            FilterOperator::GreaterThan => doc! { "$gt": value()? }.into(),
            FilterOperator::GreaterThanOrEqual => doc! { "$gte": value()? }.into(),
            FilterOperator::In | FilterOperator::NotIn => {
                let values = filter
                    .value
                    .as_ref()
                    .and_then(Value::as_array)
                    .ok_or_else(|| {
                        KanosError::ParseError("IN/NOT IN requires an array".to_string())
                    })?;
                let values = values
                    .iter()
                    .map(Self::field_value)
                    .collect::<KanosResult<Vec<_>>>()?;
                if filter.operator == FilterOperator::In {
                    doc! { "$in": values }.into()
                } else {
                    doc! { "$nin": values }.into()
                }
            }
            FilterOperator::Like | FilterOperator::NotLike => {
                let pattern = value()?;
                let pattern = match pattern {
                    Bson::String(pattern) => pattern,
                    _ => {
                        return Err(KanosError::ParseError(
                            "LIKE filters require a string value".to_string(),
                        ))
                    }
                };
                let mut regex = String::from("^");
                for character in pattern.chars() {
                    match character {
                        '%' => regex.push_str(".*"),
                        '_' => regex.push('.'),
                        character => regex.push_str(&regex::escape(&character.to_string())),
                    }
                }
                regex.push('$');
                let regex = Bson::RegularExpression(Regex {
                    pattern: regex,
                    options: String::new(),
                });
                if filter.operator == FilterOperator::Like {
                    regex
                } else {
                    doc! { "$not": regex }.into()
                }
            }
        };
        Ok(doc! { (filter.field.clone()): predicate })
    }

    fn query_result(docs: Vec<Document>, start: Instant) -> QueryResult {
        let fields = Self::infer_fields(&docs)
            .into_iter()
            .map(|name| QueryField {
                name,
                data_type: Some("mixed".to_string()),
            })
            .collect::<Vec<_>>();
        let rows = docs
            .into_iter()
            .map(|doc| {
                fields
                    .iter()
                    .map(|field| {
                        doc.get(&field.name)
                            .cloned()
                            .map(Self::bson_to_json)
                            .unwrap_or(Value::Null)
                    })
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>();

        QueryResult {
            row_count: rows.len(),
            fields,
            rows,
            affected_rows: None,
            execution_time_ms: start.elapsed().as_millis() as u64,
        }
    }

    /// Infer column names from a sample of documents
    fn infer_fields(docs: &[Document]) -> Vec<String> {
        let mut fields: Vec<String> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for doc in docs {
            for key in doc.keys() {
                if seen.insert(key.clone()) {
                    fields.push(key.clone());
                }
            }
        }
        fields
    }
}

#[async_trait]
impl DatabaseDriver for MongoDriver {
    async fn connect(&mut self) -> KanosResult<()> {
        let conn_str = Self::build_connection_string(&self.config);
        let opts = ClientOptions::parse(&conn_str)
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let client = MongoClient::with_options(opts)
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        // Verify connection with a ping
        client
            .database("admin")
            .run_command(doc! { "ping": 1 })
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        self.client = Some(client);
        Ok(())
    }

    async fn disconnect(&mut self) -> KanosResult<()> {
        self.client = None;
        Ok(())
    }

    async fn test_connection(&self) -> KanosResult<ServerInfo> {
        let conn_str = Self::build_connection_string(&self.config);
        let opts = ClientOptions::parse(&conn_str)
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let client = MongoClient::with_options(opts)
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let result = client
            .database("admin")
            .run_command(doc! { "buildInfo": 1 })
            .await
            .map_err(|e| KanosError::ConnectionFailed(e.to_string()))?;

        let version = result.get_str("version").unwrap_or("unknown").to_string();

        Ok(ServerInfo {
            version_string: format!("MongoDB {}", version),
            default_schema: self.config.database.clone(),
            connection_type: ConnectionType::Mongodb,
        })
    }

    async fn list_databases(&self) -> KanosResult<Vec<String>> {
        let client = self.get_client()?;
        let dbs = client
            .list_database_names()
            .await
            .map_err(|e| KanosError::QueryFailed(e.to_string()))?;
        Ok(dbs)
    }

    async fn list_tables(
        &self,
        database: Option<&str>,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<TableOrView>> {
        let client = self.get_client()?;
        let db_name = database
            .or(self.current_db.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let db = client.database(db_name);
        let collections = db
            .list_collection_names()
            .await
            .map_err(|e| KanosError::QueryFailed(e.to_string()))?;

        Ok(collections
            .into_iter()
            .map(|name| TableOrView {
                schema: Some(db_name.to_string()),
                name,
                entity_type: EntityType::Table,
                row_count: None,
                engine: Some("MongoDB".to_string()),
            })
            .collect())
    }

    async fn list_views(&self, _schema: Option<&str>) -> KanosResult<Vec<TableOrView>> {
        // MongoDB views are collections with viewOn option
        Ok(vec![])
    }

    async fn list_columns(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableColumn>> {
        let client = self.get_client()?;
        let db_name = schema
            .or(self.current_db.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let db = client.database(db_name);
        let collection = db.collection::<Document>(table);

        // Sample up to 20 documents to infer schema
        let opts = FindOptions::builder().limit(20).build();
        let mut cursor = collection
            .find(doc! {})
            .with_options(opts)
            .await
            .map_err(|e| KanosError::QueryFailed(e.to_string()))?;

        let mut docs = Vec::new();
        while let Some(doc) = cursor.next().await {
            docs.push(doc.map_err(|error| KanosError::QueryFailed(error.to_string()))?);
        }

        let fields = Self::infer_fields(&docs);
        Ok(fields
            .into_iter()
            .enumerate()
            .map(|(i, name)| TableColumn {
                column_name: name.clone(),
                data_type: "mixed".to_string(),
                nullable: name != "_id",
                generated: false,
                has_default: false,
                default_value: None,
                ordinal_position: i as i32,
                schema_name: Some(db_name.to_string()),
                table_name: Some(table.to_string()),
                enum_values: None,
            })
            .collect())
    }

    async fn list_indexes(
        &self,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<Vec<TableIndex>> {
        let client = self.get_client()?;
        let db_name = schema
            .or(self.current_db.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let db = client.database(db_name);
        let collection = db.collection::<Document>(table);

        let mut cursor = collection
            .list_indexes()
            .await
            .map_err(|e| KanosError::QueryFailed(e.to_string()))?;

        let mut indexes = Vec::new();
        while let Some(idx) = cursor.next().await {
            let idx_model = idx.map_err(|error| KanosError::QueryFailed(error.to_string()))?;
            let name = idx_model
                .options
                .as_ref()
                .and_then(|options| options.name.as_deref())
                .unwrap_or("unnamed")
                .to_string();

            let is_unique = idx_model
                .options
                .as_ref()
                .and_then(|options| options.unique)
                .unwrap_or(false);

            let columns: Vec<IndexColumn> = idx_model
                .keys
                .iter()
                .enumerate()
                .map(|(index, (key, _))| IndexColumn {
                    name: key.clone(),
                    ordinal_position: index as i32,
                })
                .collect();

            indexes.push(TableIndex {
                name: name.clone(),
                table: table.to_string(),
                schema: Some(db_name.to_string()),
                columns,
                unique: is_unique,
                primary: name == "_id_",
            });
        }
        Ok(indexes)
    }

    async fn list_routines(&self, _schema: Option<&str>) -> KanosResult<Vec<Routine>> {
        Ok(vec![])
    }

    async fn get_primary_keys(
        &self,
        _table: &str,
        _schema: Option<&str>,
    ) -> KanosResult<Vec<String>> {
        Ok(vec!["_id".to_string()])
    }

    async fn execute_query(&self, sql: &str) -> KanosResult<Vec<QueryResult>> {
        let client = self.get_client()?;
        let db_name = self
            .current_db
            .as_deref()
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        // Parse input as JSON command object
        // Supported: {"find": "coll", "filter": {...}, "limit": N}
        //            {"insertOne": "coll", "document": {...}}
        //            {"deleteOne": "coll", "filter": {...}}
        //            {"aggregate": "coll", "pipeline": [...]}
        let cmd_doc: Document = serde_json::from_str(sql)
            .map_err(|_| KanosError::ParseError(
                "MongoDB queries must be JSON objects. Example: {\"find\": \"users\", \"filter\": {\"age\": 18}}".to_string()
            ))?;

        let db = client.database(db_name);
        let start = Instant::now();

        if let Some(coll_name) = cmd_doc.get_str("find").ok() {
            let collection = db.collection::<Document>(coll_name);
            let filter = cmd_doc.get_document("filter").cloned().unwrap_or_default();
            let limit = cmd_doc.get_i64("limit").unwrap_or(100);
            let skip = cmd_doc.get_i64("skip").unwrap_or(0);
            if limit < 0 || skip < 0 {
                return Err(KanosError::ParseError(
                    "MongoDB find limit and skip must be nonnegative".to_string(),
                ));
            }
            let sort = cmd_doc.get_document("sort").ok().cloned();
            let projection = cmd_doc.get_document("projection").ok().cloned();

            let opts = FindOptions::builder()
                .limit(limit)
                .skip(skip as u64)
                .sort(sort)
                .projection(projection)
                .build();
            let mut cursor = collection
                .find(filter)
                .with_options(opts)
                .await
                .map_err(|e| KanosError::QueryFailed(e.to_string()))?;

            let mut docs = Vec::new();
            while let Some(doc) = cursor.next().await {
                docs.push(doc.map_err(|error| KanosError::QueryFailed(error.to_string()))?);
            }
            return Ok(vec![Self::query_result(docs, start)]);
        }

        if let Some(coll_name) = cmd_doc.get_str("aggregate").ok() {
            let pipeline = cmd_doc
                .get_array("pipeline")
                .map_err(|_| {
                    KanosError::ParseError(
                        "aggregate requires a 'pipeline' array of document stages".to_string(),
                    )
                })?
                .iter()
                .map(|stage| match stage {
                    Bson::Document(stage) => Ok(stage.clone()),
                    _ => Err(KanosError::ParseError(
                        "Each aggregate pipeline stage must be a document".to_string(),
                    )),
                })
                .collect::<KanosResult<Vec<_>>>()?;
            let collection = db.collection::<Document>(coll_name);
            let mut cursor = collection
                .aggregate(pipeline)
                .await
                .map_err(|error| KanosError::QueryFailed(error.to_string()))?;
            let mut docs = Vec::new();
            while let Some(doc) = cursor.next().await {
                docs.push(doc.map_err(|error| KanosError::QueryFailed(error.to_string()))?);
            }
            return Ok(vec![Self::query_result(docs, start)]);
        }

        if let Some(coll_name) = cmd_doc.get_str("insertOne").ok() {
            let collection = db.collection::<Document>(coll_name);
            let doc = cmd_doc
                .get_document("document")
                .map_err(|_| {
                    KanosError::ParseError("insertOne requires 'document' field".to_string())
                })?
                .clone();
            let result = collection
                .insert_one(doc)
                .await
                .map_err(|e| KanosError::QueryFailed(e.to_string()))?;
            return Ok(vec![QueryResult {
                fields: vec![QueryField {
                    name: "inserted_id".to_string(),
                    data_type: None,
                }],
                rows: vec![vec![serde_json::Value::String(
                    result.inserted_id.to_string(),
                )]],
                row_count: 1,
                affected_rows: Some(1),
                execution_time_ms: start.elapsed().as_millis() as u64,
            }]);
        }

        if let Some(coll_name) = cmd_doc.get_str("deleteOne").ok() {
            let collection = db.collection::<Document>(coll_name);
            let filter = cmd_doc.get_document("filter").cloned().unwrap_or_default();
            let result = collection
                .delete_one(filter)
                .await
                .map_err(|e| KanosError::QueryFailed(e.to_string()))?;
            return Ok(vec![QueryResult {
                fields: vec![QueryField {
                    name: "deleted_count".to_string(),
                    data_type: None,
                }],
                rows: vec![vec![serde_json::json!(result.deleted_count)]],
                row_count: 1,
                affected_rows: Some(result.deleted_count),
                execution_time_ms: start.elapsed().as_millis() as u64,
            }]);
        }

        Err(KanosError::ParseError(
            "Unsupported MongoDB command. Supported: find, aggregate, insertOne, deleteOne"
                .to_string(),
        ))
    }

    async fn select_top(&self, params: SelectTopParams) -> KanosResult<QueryResult> {
        if params.limit < 0 || params.offset < 0 {
            return Err(KanosError::ParseError(
                "MongoDB pagination limit and offset must be nonnegative".to_string(),
            ));
        }
        if params.select_columns.as_ref().is_some_and(Vec::is_empty) {
            return Err(KanosError::ParseError(
                "Selected columns must not be empty".to_string(),
            ));
        }

        let start = Instant::now();
        let client = self.get_client()?;
        let db_name = params
            .schema
            .as_deref()
            .or(self.current_db.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let db = client.database(db_name);
        let collection = db.collection::<Document>(&params.table);

        if params.limit == 0 {
            return Ok(Self::query_result(Vec::new(), start));
        }

        let mut sort = Document::new();
        for order in &params.order_by {
            sort.insert(
                order.field.clone(),
                match order.direction {
                    SortDirection::Asc => 1,
                    SortDirection::Desc => -1,
                },
            );
        }
        let projection = params.select_columns.as_ref().map(|columns| {
            let mut projection = Document::new();
            for column in columns {
                projection.insert(column, 1);
            }
            if !columns.iter().any(|column| column == "_id") {
                projection.insert("_id", 0);
            }
            projection
        });

        let opts = FindOptions::builder()
            .limit(params.limit)
            .skip(params.offset as u64)
            .sort((!sort.is_empty()).then_some(sort))
            .projection(projection)
            .build();

        let filter = Self::filter_document(&params.filters)?;
        let mut cursor = collection
            .find(filter)
            .with_options(opts)
            .await
            .map_err(|error| KanosError::QueryFailed(error.to_string()))?;

        let mut docs = Vec::new();
        while let Some(doc) = cursor.next().await {
            docs.push(doc.map_err(|error| KanosError::QueryFailed(error.to_string()))?);
        }

        Ok(Self::query_result(docs, start))
    }

    async fn apply_changes(
        &self,
        changes: TableChanges,
        table: &str,
        schema: Option<&str>,
    ) -> KanosResult<u64> {
        let client = self.get_client()?;
        let db_name = schema
            .or(self.current_db.as_deref())
            .ok_or_else(|| KanosError::NotFound("No database selected".to_string()))?;

        let db = client.database(db_name);
        let collection = db.collection::<Document>(table);
        let mut total: u64 = 0;

        for insert in &changes.inserts {
            for row_data in &insert.data {
                let mut doc = Document::new();
                for (key, value) in row_data {
                    doc.insert(key, Self::json_to_bson(value)?);
                }
                collection
                    .insert_one(doc)
                    .await
                    .map_err(|e| KanosError::QueryFailed(e.to_string()))?;
                total += 1;
            }
        }

        for update in &changes.updates {
            let filter = Self::selector_document(&update.primary_keys)?;
            let value = Self::json_to_bson(&update.value)?;
            let update_doc = doc! { "$set": { &update.column: value } };
            let result = collection
                .update_one(filter, update_doc)
                .await
                .map_err(|e| KanosError::QueryFailed(e.to_string()))?;
            total += result.modified_count;
        }

        for delete in &changes.deletes {
            let filter = Self::selector_document(&delete.primary_keys)?;
            let result = collection
                .delete_one(filter)
                .await
                .map_err(|e| KanosError::QueryFailed(e.to_string()))?;
            total += result.deleted_count;
        }

        Ok(total)
    }

    fn supported_features(&self) -> SupportedFeatures {
        SupportedFeatures {
            custom_routines: false,
            partitions: false,
            backups: false,
            transactions: false,
            schemas: false,
            export: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::HashMap;

    fn filter(
        field: &str,
        operator: FilterOperator,
        value: Option<Value>,
        connector: Option<FilterConnector>,
    ) -> TableFilter {
        TableFilter {
            field: field.to_string(),
            operator,
            value,
            connector,
        }
    }

    #[test]
    fn bson_values_preserve_editable_types_and_tag_unsafe_values() {
        assert_eq!(
            MongoDriver::json_to_bson(&json!(42)).unwrap(),
            Bson::Int32(42)
        );
        assert_eq!(
            MongoDriver::json_to_bson(&json!(true)).unwrap(),
            Bson::Boolean(true)
        );
        assert_eq!(
            MongoDriver::json_to_bson(&json!({"$numberLong": "42"})).unwrap(),
            Bson::Int64(42)
        );
        assert_eq!(
            MongoDriver::json_to_bson(&json!({"nested": [1, false]})).unwrap(),
            Bson::Document(doc! {
                "nested": [Bson::Int32(1), Bson::Boolean(false)]
            })
        );

        let date = bson::DateTime::from_millis(1_700_000_000_000);
        let date_json = MongoDriver::bson_to_json(Bson::DateTime(date));
        assert_eq!(
            MongoDriver::json_to_bson(&date_json).unwrap(),
            Bson::DateTime(date)
        );
        assert_eq!(
            MongoDriver::json_to_bson(&MongoDriver::bson_to_json(Bson::Undefined)).unwrap(),
            Bson::Undefined
        );

        let exact_integer = MongoDriver::bson_to_json(Bson::Int64(i64::MAX));
        assert_eq!(exact_integer["$numberLong"], i64::MAX.to_string());
        assert_eq!(
            MongoDriver::json_to_bson(&exact_integer).unwrap(),
            Bson::Int64(i64::MAX)
        );
        let binary = Bson::Binary(bson::Binary {
            subtype: bson::spec::BinarySubtype::Generic,
            bytes: vec![0, 10, 255],
        });
        assert_eq!(
            MongoDriver::json_to_bson(&MongoDriver::bson_to_json(binary.clone())).unwrap(),
            binary
        );

        let nested = json!({
            "object_id": { "$oid": "507f1f77bcf86cd799439011" },
            "date": { "$date": { "$numberLong": "1700000000000" } },
            "precise_integer": { "$kanos_type": "integer", "value": "9007199254740993" },
            "decimal": { "$numberDecimal": "12.50" },
            "binary": { "$binary": { "base64": "AQID", "subType": "80" } },
            "array": [{ "$numberLong": "42" }],
        });
        let nested_bson = MongoDriver::json_to_bson(&nested).unwrap();
        let nested_document = nested_bson.as_document().unwrap();
        assert_eq!(
            nested_document.get_object_id("object_id").unwrap().to_hex(),
            "507f1f77bcf86cd799439011"
        );
        assert_eq!(
            nested_document
                .get_datetime("date")
                .unwrap()
                .timestamp_millis(),
            1_700_000_000_000
        );
        assert_eq!(
            nested_document.get_i64("precise_integer").unwrap(),
            9_007_199_254_740_993
        );
        assert_eq!(
            nested_document
                .get_decimal128("decimal")
                .unwrap()
                .to_string(),
            "12.50"
        );
        let Bson::Binary(binary) = nested_document.get("binary").unwrap() else {
            panic!("Extended JSON binary should decode to BSON binary");
        };
        assert_eq!(binary.bytes, [1, 2, 3]);
        let binary_subtype: u8 = binary.subtype.into();
        assert_eq!(binary_subtype, 0x80);
        assert_eq!(
            nested_document.get_array("array").unwrap()[0],
            Bson::Int64(42)
        );
        assert_eq!(
            MongoDriver::json_to_bson(&MongoDriver::bson_to_json(nested_bson)).unwrap(),
            MongoDriver::json_to_bson(&nested).unwrap()
        );
        assert!(MongoDriver::json_to_bson(&json!({
            "invalid_object_id": { "$oid": "not-an-object-id" }
        }))
        .is_err());

        let object_id = bson::oid::ObjectId::new();
        let result = MongoDriver::query_result(
            vec![doc! {
                "_id": Bson::ObjectId(object_id),
                "nested": { "related": Bson::ObjectId(object_id) },
            }],
            Instant::now(),
        );
        let id_index = result
            .fields
            .iter()
            .position(|field| field.name == "_id")
            .unwrap();
        let nested_index = result
            .fields
            .iter()
            .position(|field| field.name == "nested")
            .unwrap();
        assert_eq!(
            result.rows[0][id_index],
            json!({ "$oid": object_id.to_hex() })
        );
        assert_eq!(
            result.rows[0][nested_index]["related"]["$oid"],
            object_id.to_hex()
        );
    }

    #[test]
    fn selectors_preserve_value_types_and_decode_object_ids() {
        let object_id = bson::oid::ObjectId::new();
        let selector = MongoDriver::selector_document(&[
            PkSelector {
                column: "_id".to_string(),
                value: json!({ "$oid": object_id.to_hex() }),
            },
            PkSelector {
                column: "sequence".to_string(),
                value: json!(17),
            },
        ])
        .unwrap();

        assert_eq!(selector.get_object_id("_id").unwrap(), object_id);
        assert_eq!(selector.get_i32("sequence").unwrap(), 17);
        let string_id = "507f1f77bcf86cd799439011";
        let selector = MongoDriver::selector_document(&[PkSelector {
            column: "_id".to_string(),
            value: json!(string_id),
        }])
        .unwrap();
        assert_eq!(selector.get_str("_id").unwrap(), string_id);
        assert!(MongoDriver::selector_document(&[]).is_err());
    }

    #[test]
    fn filters_keep_bson_types_and_respect_and_before_or_grouping() {
        let filter = MongoDriver::filter_document(&[
            filter(
                "status",
                FilterOperator::Equals,
                Some(json!("active")),
                Some(FilterConnector::Or),
            ),
            filter(
                "age",
                FilterOperator::GreaterThanOrEqual,
                Some(json!(18)),
                Some(FilterConnector::And),
            ),
            filter("score", FilterOperator::In, Some(json!([3, 5])), None),
        ])
        .unwrap();

        let groups = filter.get_array("$or").unwrap();
        assert_eq!(groups.len(), 2);
        assert_eq!(
            groups[0].as_document().unwrap().get_str("status").unwrap(),
            "active"
        );
        let and_group = groups[1].as_document().unwrap().get_array("$and").unwrap();
        assert_eq!(
            and_group[0]
                .as_document()
                .unwrap()
                .get_document("age")
                .unwrap()
                .get_i32("$gte")
                .unwrap(),
            18
        );
        assert_eq!(
            and_group[1]
                .as_document()
                .unwrap()
                .get_document("score")
                .unwrap()
                .get_array("$in")
                .unwrap(),
            &[Bson::Int32(3), Bson::Int32(5)]
        );
    }

    #[test]
    fn like_filters_translate_sql_wildcards_to_escaped_regex() {
        let filter = MongoDriver::filter_document(&[filter(
            "name",
            FilterOperator::Like,
            Some(json!("a_b%")),
            None,
        )])
        .unwrap();

        let Bson::RegularExpression(regex) = filter.get("name").unwrap() else {
            panic!("LIKE predicate should be a regular expression");
        };
        assert_eq!(regex.pattern, "^a.b.*$");
    }

    #[tokio::test]
    async fn live_mongodb_driver_workflow() {
        let Ok(uri) = std::env::var("KANOS_MONGODB_TEST_URL") else {
            return;
        };
        let database_name = format!("kanos_mongo_qa_{}", uuid::Uuid::new_v4().simple());
        let config = ConnectionConfig {
            connection_type: ConnectionType::Mongodb,
            database: Some(database_name.clone()),
            connection_url: Some(uri.clone()),
            ..Default::default()
        };
        let cleanup_client = MongoClient::with_uri_str(&uri).await.unwrap();

        let result: Result<(), Box<dyn std::error::Error>> = async {
            let mut driver = MongoDriver::new(config);
            let server = driver.test_connection().await?;
            assert!(server.version_string.starts_with("MongoDB "));
            driver.connect().await?;

            let object_id = bson::oid::ObjectId::new();
            let row = |id: Bson, status: &str, amount: i32| {
                let mut row = HashMap::new();
                row.insert("_id".to_string(), MongoDriver::bson_to_json(id));
                row.insert("status".to_string(), json!(status));
                row.insert("amount".to_string(), json!(amount));
                row.insert("active".to_string(), json!(true));
                row.insert(
                    "metadata".to_string(),
                    json!({
                        "related": { "$oid": object_id.to_hex() },
                        "created": { "$date": { "$numberLong": "1700000000000" } },
                        "counter": { "$numberLong": "9007199254740993" },
                        "binary": { "$binary": { "base64": "AQID", "subType": "80" } },
                    }),
                );
                row
            };
            let changes = TableChanges {
                inserts: vec![TableInsert {
                    table: "orders".to_string(),
                    schema: None,
                    data: vec![
                        row(Bson::ObjectId(object_id), "paid", 20),
                        row(Bson::String("507f1f77bcf86cd799439011".to_string()), "paid", 35),
                        row(Bson::ObjectId(bson::oid::ObjectId::new()), "pending", 50),
                    ],
                }],
                updates: vec![],
                deletes: vec![],
            };
            assert_eq!(driver.apply_changes(changes, "orders", None).await?, 3);

            let collections = driver.list_tables(None, None).await?;
            assert!(collections.iter().any(|collection| collection.name == "orders"));
            let columns = driver.list_columns("orders", None).await?;
            assert!(columns.iter().any(|column| column.column_name == "amount"));

            let selected = driver
                .select_top(SelectTopParams {
                    table: "orders".to_string(),
                    schema: None,
                    offset: 0,
                    limit: 1,
                    order_by: vec![OrderBy {
                        field: "amount".to_string(),
                        direction: SortDirection::Desc,
                    }],
                    filters: vec![TableFilter {
                        field: "status".to_string(),
                        operator: FilterOperator::Equals,
                        value: Some(json!("paid")),
                        connector: None,
                    }],
                    select_columns: Some(vec!["amount".to_string(), "status".to_string()]),
                })
                .await?;
            assert_eq!(selected.row_count, 1);
            assert_eq!(selected.fields.len(), 2);
            let amount_index = selected
                .fields
                .iter()
                .position(|field| field.name == "amount")
                .unwrap();
            let status_index = selected
                .fields
                .iter()
                .position(|field| field.name == "status")
                .unwrap();
            assert_eq!(selected.rows[0][amount_index], json!(35));
            assert_eq!(selected.rows[0][status_index], json!("paid"));

            let aggregate = driver
                .execute_query(
                    r#"{"aggregate":"orders","pipeline":[{"$match":{"status":"paid"}},{"$sort":{"amount":-1}}]}"#,
                )
                .await?;
            assert_eq!(aggregate[0].row_count, 2);

            let id_selector = vec![PkSelector {
                column: "_id".to_string(),
                value: json!({ "$oid": object_id.to_hex() }),
            }];
            let updated_metadata = json!({
                "related": { "$oid": object_id.to_hex() },
                "created": { "$date": { "$numberLong": "1700000000000" } },
                "counter": { "$numberLong": "9007199254740993" },
                "binary": { "$binary": { "base64": "AQID", "subType": "80" } },
                "last_seen": { "$date": { "$numberLong": "1800000000000" } },
            });
            assert_eq!(
                driver
                    .apply_changes(
                        TableChanges {
                            inserts: vec![],
                            updates: vec![
                                TableUpdate {
                                    table: "orders".to_string(),
                                    schema: None,
                                    column: "amount".to_string(),
                                    primary_keys: id_selector.clone(),
                                    value: json!(99),
                                    column_type: Some("mixed".to_string()),
                                },
                                TableUpdate {
                                    table: "orders".to_string(),
                                    schema: None,
                                    column: "metadata".to_string(),
                                    primary_keys: id_selector.clone(),
                                    value: updated_metadata.clone(),
                                    column_type: Some("document".to_string()),
                                },
                            ],
                            deletes: vec![],
                        },
                        "orders",
                        None,
                    )
                    .await?,
                2
            );
            let updated = driver
                .select_top(SelectTopParams {
                    table: "orders".to_string(),
                    schema: None,
                    offset: 0,
                    limit: 1,
                    order_by: vec![],
                    filters: vec![TableFilter {
                        field: "amount".to_string(),
                        operator: FilterOperator::Equals,
                        value: Some(json!(99)),
                        connector: None,
                    }],
                    select_columns: None,
                })
                .await?;
            assert_eq!(updated.row_count, 1);
            assert_eq!(
                updated.rows[0][updated
                    .fields
                    .iter()
                    .position(|field| field.name == "active")
                    .unwrap()],
                json!(true)
            );
            let metadata_index = updated
                .fields
                .iter()
                .position(|field| field.name == "metadata")
                .unwrap();
            assert_eq!(updated.rows[0][metadata_index], updated_metadata);

            let string_id = "507f1f77bcf86cd799439011";
            assert_eq!(
                driver
                    .apply_changes(
                        TableChanges {
                            inserts: vec![],
                            updates: vec![TableUpdate {
                                table: "orders".to_string(),
                                schema: None,
                                column: "amount".to_string(),
                                primary_keys: vec![PkSelector {
                                    column: "_id".to_string(),
                                    value: json!(string_id),
                                }],
                                value: json!(36),
                                column_type: Some("mixed".to_string()),
                            }],
                            deletes: vec![],
                        },
                        "orders",
                        None,
                    )
                    .await?,
                1
            );

            assert_eq!(
                driver
                    .apply_changes(
                        TableChanges {
                            inserts: vec![],
                            updates: vec![],
                            deletes: vec![TableDelete {
                                table: "orders".to_string(),
                                schema: None,
                                primary_keys: id_selector,
                            }],
                        },
                        "orders",
                        None,
                    )
                    .await?,
                1
            );
            driver.disconnect().await?;
            Ok(())
        }
        .await;

        cleanup_client
            .database(&database_name)
            .drop()
            .await
            .unwrap();
        result.unwrap();
    }
}
