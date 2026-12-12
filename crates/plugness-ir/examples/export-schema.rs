//! Development-only schema asset writer. Library code remains free of I/O.
use plugness_ir::schema::schema_document;
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let check = env::args().skip(1).any(|arg| arg == "--check");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../spec/ir");
    for kind in plugness_ir::document::KINDS
        .iter()
        .copied()
        .filter(|kind| plugness_ir::schema::resource_schema(kind).is_some())
    {
        let schema = schema_document(kind).expect("implemented resource kind");
        let content = serde_json::to_string_pretty(&schema)? + "\n";
        let path = root.join(format!("{kind}.schema.json"));
        if check {
            if fs::read_to_string(&path)? != content {
                return Err(format!("schema drift: {}", path.display()).into());
            }
        } else {
            fs::create_dir_all(&root)?;
            fs::write(&path, content)?;
        }
    }
    Ok(())
}
