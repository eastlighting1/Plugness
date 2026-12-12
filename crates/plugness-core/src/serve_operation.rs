//! IF-IPC-20 remote status of an already bound daemon, not daemon startup.
use crate::operator_auth::{Error, Operator};
use serde_json::{Value, json};

/// Constructed by the trusted server owner from its actual bound endpoint.
pub struct RunningDaemon {
    pid: u32,
    endpoint: String,
}
impl RunningDaemon {
    pub(crate) fn new(endpoint: String) -> Self {
        Self {
            pid: std::process::id(),
            endpoint,
        }
    }
    /// Rechecks the live operator capability while constructing the response.
    /// No process starts, token rotates, or audit/state mutation occurs here.
    pub fn already_running(&self, operator: &Operator<'_>) -> Result<Value, Error> {
        operator.run(|| {
            json!({"schema":1,"status":"ok","data":{
            "started":false,"reason":"already_running","pid":self.pid,"endpoint":self.endpoint
        },"diagnostics":[]})
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::operator_auth::{Authority, Connection};
    #[test]
    fn identity_is_trusted_and_live_authorization_is_rechecked() {
        let authority = Authority::generate().unwrap();
        let connection = Connection::new();
        let session = authority.test_authenticate(&connection);
        let daemon = RunningDaemon::new("fixture-endpoint".into());
        let operator = authority.operator(&connection, &session);
        let result = daemon.already_running(&operator).unwrap();
        assert_eq!(
            result,
            json!({"schema":1,"status":"ok","data":{"started":false,"reason":"already_running","pid":std::process::id(),"endpoint":"fixture-endpoint"},"diagnostics":[]})
        );
        authority.rotate().unwrap();
        assert!(daemon.already_running(&operator).is_err());
        let fresh = Connection::new();
        let session = authority.test_authenticate(&fresh);
        let operator = authority.operator(&fresh, &session);
        fresh.close().unwrap();
        assert!(daemon.already_running(&operator).is_err());
    }
}
