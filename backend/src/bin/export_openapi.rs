use std::{fs, path::PathBuf};

use marketplace_api::openapi::ApiDoc;
use utoipa::OpenApi;

fn main() {
    let out_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("../shared/openapi.json"));

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent).expect("failed to create output directory");
    }

    let spec = ApiDoc::openapi();
    let json = serde_json::to_string_pretty(&spec).expect("failed to serialize OpenAPI spec");
    fs::write(&out_path, json).expect("failed to write OpenAPI JSON");
    println!("Exported OpenAPI spec to {}", out_path.display());
}
