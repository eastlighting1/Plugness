//! Apply CLI preparation boundary. No unsealed plan inspection authorizes writes.
use crate::config_plan;
pub use crate::config_ready::execute_ready;
use serde_json::json;
pub struct Options {
    pub confirmed: bool,
    pub dry_run: bool,
}
pub fn inspect(request: config_plan::Request<'_>, options: Options) -> config_plan::Output {
    let mut output = config_plan::inspect(request);
    output.data["apply"] =
        json!({"confirmed":options.confirmed,"dry_run":options.dry_run,"written":false});
    // The CLI's unmeasured inspection cannot authorize writes. Trusted runtime
    // adapters use prepare_measured + execute_ready and transfer a private seal.
    if output.exit_code == 0 {
        output.exit_code = 1;
        output.data["reason"] = json!("apply_execution_evidence_unavailable");
    }
    output.text = format!(
        "Apply preparation: {}. No files written.",
        output.data["reason"].as_str().unwrap_or("incomplete")
    );
    output
}
