use serde_json::json;
use std::path::Path;

pub fn interfaces() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(2);
    let session = args.next().ok_or("expected --interfaces SESSION")?;
    if args.next().is_some()
        || session.is_empty()
        || session == "."
        || session == ".."
        || session.contains(['/', '\\', ':'])
    {
        return Err("expected a single session name".into());
    }
    let root = std::env::current_dir()?.canonicalize()?;
    let path = root
        .join(format!(".mesh/workspaces/{session}/project.json"))
        .canonicalize()?;
    if !path.starts_with(&root) {
        return Err("session outside project".into());
    }
    // Skip topology and recipes while scanning the saved workspace.
    #[derive(serde::Deserialize)]
    struct Snapshot {
        revision: serde_json::Value,
        mesh: Mesh,
    }
    #[derive(serde::Deserialize)]
    struct Mesh {
        objects: std::collections::BTreeMap<String, Object>,
    }
    #[derive(serde::Deserialize)]
    struct Object {
        name: String,
        origin: Option<[f64; 3]>,
    }
    let data: Snapshot =
        serde_json::from_reader(std::io::BufReader::new(std::fs::File::open(path)?))?;
    let mut entries = Vec::new();
    for (id, object) in data.mesh.objects {
        entries.push(json!({"kind":"object","id":id,"name":object.name,"origin":object.origin}));
    }
    println!(
        "{}",
        json!({"schema":1,"resource":format!("atk://mesh/mesh-{session}"),"entries":entries,"revision":data.revision})
    );
    Ok(())
}

pub fn discover() -> Result<(), Box<dyn std::error::Error>> {
    let mut assets = Vec::new();
    let root = std::env::current_dir()?.canonicalize()?;
    let dir = Path::new(".mesh/workspaces");
    if dir.is_dir() && !dir.is_symlink() && dir.canonicalize()?.starts_with(&root) {
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
                continue;
            };
            let session = name.as_str();
            if session.is_empty() || entry.path().is_symlink() {
                continue;
            }
            let path = entry.path().join("project.json");
            if !path.is_file() || path.is_symlink() || !path.canonicalize()?.starts_with(&root) {
                continue;
            }
            let uses = std::collections::BTreeSet::<String>::new();

            assets.push(json!({"id":format!("mesh-{session}"),"path":path.to_string_lossy().replace('\\',"/"),"session":session,"kind":"session","uses":uses}));
        }
    }
    assets.sort_by_key(|a| a["id"].as_str().unwrap_or_default().to_owned());
    println!("{}", json!({"schema":1,"tool":"mesh","assets":assets}));
    Ok(())
}
