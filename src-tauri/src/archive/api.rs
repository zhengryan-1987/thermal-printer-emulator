use super::{
    identifier,
    rows::{Rows, ITEMS, ORDERS},
    Config, Result,
};
use reqwest::{Client, RequestBuilder};
use serde_json::{json, Value};
use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

const API: &str = "https://open.feishu.cn/open-apis";
const AUTH: &str = "bitable.auth";
const ACCESS: &str = "bitable.access";
const NETWORK: &str = "bitable.network";
const SCHEMA: &str = "bitable.schema";

pub struct Session {
    client: Client,
    token: String,
    root: String,
    expires: Instant,
}

async fn response(request: RequestBuilder, error: &'static str) -> Result<Value> {
    let mut res = request.send().await.map_err(|_| NETWORK)?;
    if !res.status().is_success() {
        return Err(error);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = res.chunk().await.map_err(|_| NETWORK)? {
        if bytes.len() + chunk.len() > 4 * 1024 * 1024 {
            return Err(error);
        }
        bytes.extend_from_slice(&chunk);
    }
    let json: Value = serde_json::from_slice(&bytes).map_err(|_| error)?;
    if json["code"] != 0 {
        return Err(error);
    }
    Ok(json)
}

fn id(v: &Value) -> Result<String> {
    v.as_str()
        .filter(|s| identifier(s))
        .map(str::to_owned)
        .ok_or(ACCESS)
}

impl Session {
    pub async fn login(cfg: &Config) -> Result<Self> {
        cfg.validate()?;
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(15))
            .build()
            .map_err(|_| NETWORK)?;
        let res = response(
            client
                .post(format!("{API}/auth/v3/tenant_access_token/internal"))
                .json(&json!({"app_id":cfg.app_id,"app_secret":cfg.secret})),
            AUTH,
        )
        .await?;
        let token = res["tenant_access_token"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or(AUTH)?
            .to_owned();
        let expires = Instant::now()
            + Duration::from_secs(
                res["expire"]
                    .as_u64()
                    .unwrap_or(3600)
                    .min(7200)
                    .saturating_sub(60),
            );
        Ok(Self {
            client,
            token,
            root: format!("{API}/bitable/v1/apps/{}/tables", cfg.base),
            expires,
        })
    }

    pub fn expired(&self) -> bool {
        Instant::now() >= self.expires
    }

    async fn pages(&self, path: &str, body: Option<&Value>) -> Result<Vec<Value>> {
        let mut result = Vec::new();
        let mut cursor = String::new();
        for _ in 0..100 {
            let url = format!("{}{path}", self.root);
            let mut req = match body {
                Some(data) => self.client.post(url).json(data),
                None => self.client.get(url),
            }
            .bearer_auth(&self.token)
            .query(&[("page_size", "100")]);
            if !cursor.is_empty() {
                req = req.query(&[("page_token", &cursor)]);
            }
            let res = response(req, ACCESS).await?;
            let data = &res["data"];
            match &data["items"] {
                Value::Array(items) => result.extend_from_slice(items),
                Value::Null if data["total"] == 0 => (),
                _ => return Err(ACCESS),
            }
            if data["has_more"] != true {
                return Ok(result);
            }
            cursor = data["page_token"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or(ACCESS)?
                .to_owned();
        }
        Err(ACCESS)
    }

    pub async fn tables(&self) -> Result<Vec<Value>> {
        self.pages("", None).await
    }

    async fn ensure(&self, tables: &[Value], name: &str, fields: &[(&str, u8)]) -> Result<String> {
        if let Some(table) = tables.iter().find(|t| t["name"] == name) {
            let table = id(&table["table_id"])?;
            let existing = self.pages(&format!("/{table}/fields"), None).await?;
            if !fields.iter().all(|&(key, kind)| {
                existing
                    .iter()
                    .any(|v| v["field_name"] == key && v["type"] == kind)
            }) {
                return Err(SCHEMA);
            }
            return Ok(table);
        }
        let fields: Vec<_> = fields
            .iter()
            .map(|(key, kind)| json!({"field_name":key,"type":kind}))
            .collect();
        let res = response(
            self.client
                .post(&self.root)
                .bearer_auth(&self.token)
                .json(&json!({"table":{"name":name,"fields":fields}})),
            ACCESS,
        )
        .await?;
        id(&res["data"]["table_id"])
    }

    pub async fn init(&self, cfg: &mut Config, tables: &[Value]) -> Result<()> {
        cfg.orders = self.ensure(tables, "订单表", ORDERS).await?;
        cfg.items = self.ensure(tables, "商品明细表", ITEMS).await?;
        Ok(())
    }

    async fn search(&self, table: &str, key: &str, column: &str) -> Result<HashSet<String>> {
        let query = json!({"field_names":[column],"filter":{"conjunction":"and","conditions":[{"field_name":"订单号","operator":"is","value":[key]}]}});
        self.pages(&format!("/{table}/records/search"), Some(&query))
            .await?
            .iter()
            .map(|row| field_text(&row["fields"][column]).ok_or(ACCESS))
            .collect()
    }

    async fn insert(&self, table: &str, records: &[Value]) -> Result<()> {
        for batch in records.chunks(100) {
            let res = response(
                self.client
                    .post(format!("{}/{table}/records/batch_create", self.root))
                    .bearer_auth(&self.token)
                    .json(&json!({"records":batch})),
                ACCESS,
            )
            .await?;
            if res["data"]["records"].as_array().map(Vec::len) != Some(batch.len()) {
                return Err(ACCESS);
            }
        }
        Ok(())
    }

    pub async fn sync(&self, cfg: &Config, rows: &Rows) -> Result<()> {
        if !self
            .search(&cfg.orders, &rows.key, "订单号")
            .await?
            .contains(&rows.key)
        {
            self.insert(&cfg.orders, &[json!({"fields":rows.order})])
                .await?;
        }
        if !rows.items.is_empty() {
            let seen = self.search(&cfg.items, &rows.key, "明细编号").await?;
            self.insert(&cfg.items, &missing(&rows.items, &seen))
                .await?;
        }
        Ok(())
    }
}

fn field_text(field: &Value) -> Option<String> {
    if let Some(s) = field.as_str() {
        return Some(s.to_owned());
    }
    field
        .as_array()?
        .iter()
        .map(|v| v["text"].as_str())
        .collect()
}

fn missing(items: &[Value], seen: &HashSet<String>) -> Vec<Value> {
    items
        .iter()
        .filter(|v| v["明细编号"].as_str().is_some_and(|s| !seen.contains(s)))
        .map(|v| json!({"fields":v}))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn retry_sends_only_missing_detail_rows() {
        let items = [json!({"明细编号":"A-1"}), json!({"明细编号":"A-2"})];
        let seen = HashSet::from([field_text(&json!([{"text":"A-1"}])).expect("rich text")]);
        assert_eq!(missing(&items, &seen), vec![json!({"fields":items[1]})]);
        assert_eq!(field_text(&json!("A-1")).as_deref(), Some("A-1"));
    }
}
