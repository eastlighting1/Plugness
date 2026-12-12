//! Default SQLite result cache, scoped to the explicitly opened Domain.
use crate::{
    backend::{self, Adapter, Error, Result, integer, string},
    sqlite_store::Store,
};
use plugness_types::DomainId;
use rusqlite::{OptionalExtension, TransactionBehavior, params};
use serde_json::{Value, json};
use std::time::Instant;
pub struct Cache {
    pub store: Store,
}
impl Adapter for Cache {
    fn interface(&self) -> &'static str {
        "CacheStore"
    }
    fn name(&self) -> &'static str {
        "sqlite"
    }
    fn operations(&self) -> &'static [&'static str] {
        &["get", "put", "purge", "stats"]
    }
    fn call(&mut self, domain: &DomainId, op: &str, p: &Value, deadline: Instant) -> Result {
        self.store
            .check_domain(domain)
            .map_err(|_| Error::new("invalid_argument"))?;
        backend::checkpoint(deadline)?;
        self.store
            .connection
            .busy_timeout(deadline.saturating_duration_since(Instant::now()))?;
        let d = domain.as_str();
        match op {
            "get" => {
                let key = string(p, "key")?;
                let now = integer(p, "now")?;
                let row:Option<(Vec<u8>,i64,i64)>=self.store.connection.query_row("SELECT result,created,expires FROM result_cache WHERE domain=?1 AND key=?2 AND expires>?3",params![d,key,now],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional()?;
                match row {
                    None => Ok(Value::Null),
                    Some((bytes, stored, expires)) => Ok(
                        json!({"value":serde_json::from_slice::<Value>(&bytes).map_err(|_|Error::new("integrity_error"))?,"stored":stored,"expires":expires}),
                    ),
                }
            }
            "put" => {
                let key = string(p, "key")?;
                key.parse::<plugness_types::Sha256>()
                    .map_err(|_| Error::new("invalid_argument"))?;
                let value = p.get("value").ok_or(Error::new("invalid_argument"))?;
                let bytes = plugness_ir::canonical::to_vec(value)
                    .map_err(|_| Error::new("invalid_argument"))?;
                if bytes.len() > 16 * 1024 * 1024 {
                    return Err(Error::new("invalid_argument"));
                }
                let now = integer(p, "now")?;
                let ttl = integer(p, "ttl_seconds")?;
                if ttl < 0 {
                    return Err(Error::new("invalid_argument"));
                }
                let expires = ttl
                    .checked_mul(1000)
                    .and_then(|ttl| now.checked_add(ttl))
                    .ok_or(Error::new("invalid_argument"))?;
                let blueprint = string(&p["meta"], "blueprint_hash")?;
                let tx = self
                    .store
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                tx.execute("INSERT INTO result_cache(domain,key,blueprint_hash,data_version,plugness_version,result,created,expires) VALUES(?1,?2,?3,'',?4,?5,?6,?7) ON CONFLICT(domain,key) DO UPDATE SET blueprint_hash=excluded.blueprint_hash,result=excluded.result,created=excluded.created,expires=excluded.expires,hit_count=0",params![d,key,blueprint,env!("CARGO_PKG_VERSION"),bytes,now,expires])?;
                backend::checkpoint(deadline)?;
                tx.commit()?;
                Ok(json!({"ok":true}))
            }
            "purge" => {
                let f = &p["filter"];
                let bp = f["blueprint_hash"].as_str();
                let older = f["older_than"].as_i64();
                if !f.is_object()
                    || f.as_object()
                        .unwrap()
                        .keys()
                        .any(|k| !matches!(k.as_str(), "blueprint_hash" | "older_than"))
                    || (f.get("blueprint_hash").is_some() && bp.is_none())
                    || (f.get("older_than").is_some() && older.is_none())
                {
                    return Err(Error::new("invalid_argument"));
                }
                let tx = self
                    .store
                    .connection
                    .transaction_with_behavior(TransactionBehavior::Immediate)?;
                let purged=tx.execute("DELETE FROM result_cache WHERE domain=?1 AND key NOT LIKE 'idem/%' AND (?2 IS NULL OR blueprint_hash=?2) AND (?3 IS NULL OR created<?3)",params![d,bp,older])?;
                backend::checkpoint(deadline)?;
                tx.commit()?;
                Ok(json!({"purged":purged}))
            }
            "stats" => {
                let (count,bytes):(u64,u64)=self.store.connection.query_row("SELECT COUNT(*),COALESCE(SUM(length(result)),0) FROM result_cache WHERE domain=?1",[d],|r|Ok((r.get(0)?,r.get(1)?)))?;
                Ok(json!({"entries":count,"bytes":bytes}))
            }
            _ => Err(Error {
                code: -32601,
                reason: "unsupported",
            }),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cache_protocol_ttl_purge_and_restart() {
        let temp = std::env::temp_dir().join(format!("plugness-cache-{}", std::process::id()));
        std::fs::create_dir(&temp).unwrap();
        let root = temp.canonicalize().unwrap();
        let domain: DomainId = "default".parse().unwrap();
        let mut cache = Cache {
            store: Store::open(&root, &domain, Default::default()).unwrap(),
        };
        let call = |c: &mut Cache, m: &str, p: Value| backend::dispatch(c, m, &p);
        assert!(call(&mut cache,"handshake",json!({"protocol":2,"interface":"CacheStore","core":{"name":"plugness","version":"1"}})).is_err());
        assert_eq!(call(&mut cache,"handshake",json!({"protocol":1,"interface":"CacheStore","core":{"name":"plugness","version":"1"}})).unwrap()["interface"],"CacheStore");
        assert_eq!(
            call(&mut cache, "CacheStore.stats", json!({}))
                .unwrap_err()
                .code,
            -32602
        );
        assert_eq!(
            call(
                &mut cache,
                "CacheStore.unknown",
                json!({"domain":"default"})
            )
            .unwrap_err()
            .code,
            -32601
        );
        let key = "a".repeat(64);
        call(&mut cache,"CacheStore.put",json!({"domain":"default","key":key,"value":{"answer":42},"ttl_seconds":1,"now":100,"meta":{"blueprint_hash":"b".repeat(64)}})).unwrap();
        drop(cache);
        let mut cache = Cache {
            store: Store::open(&root, &domain, Default::default()).unwrap(),
        };
        assert_eq!(
            call(
                &mut cache,
                "CacheStore.get",
                json!({"domain":"default","key":key,"now":1099})
            )
            .unwrap()["value"]["answer"],
            42
        );
        assert!(
            call(
                &mut cache,
                "CacheStore.get",
                json!({"domain":"default","key":key,"now":1100})
            )
            .unwrap()
            .is_null()
        );
        assert!(
            call(
                &mut cache,
                "CacheStore.get",
                json!({"domain":"other","key":key,"now":0})
            )
            .is_err()
        );
        assert_eq!(
            call(
                &mut cache,
                "CacheStore.purge",
                json!({"domain":"default","filter":{"blueprint_hash":"c".repeat(64)}})
            )
            .unwrap()["purged"],
            0
        );
        assert_eq!(
            call(
                &mut cache,
                "CacheStore.purge",
                json!({"domain":"default","filter":{"older_than":101}})
            )
            .unwrap()["purged"],
            1
        );
        assert_eq!(
            call(&mut cache, "CacheStore.stats", json!({"domain":"default"})).unwrap()["entries"],
            0
        );
        assert_eq!(
            Error::new("secret from adapter").reason,
            "backend_unavailable"
        );
        assert_eq!(
            cache
                .call(&domain, "stats", &json!({}), Instant::now())
                .unwrap_err()
                .reason,
            "timeout"
        );
        drop(cache);
        assert_eq!(
            root.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
