use std::{fs, io, path::Path};

pub fn write_index(out: &Path) -> io::Result<()> {
    let directory = Path::new("../documentation");
    println!("cargo:rerun-if-changed={}", directory.display());
    let mut paths = fs::read_dir(directory)?.collect::<Result<Vec<_>, _>>()?;
    paths.sort_by_key(|entry| entry.file_name());
    let mut index = String::new();
    for entry in paths {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("md") {
            continue;
        }
        let file = entry.file_name();
        let Some(file) = file.to_str() else { continue };
        if !file
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        {
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
        let source = fs::read_to_string(path)?;
        let title = source
            .lines()
            .find_map(|line| line.strip_prefix("# "))
            .unwrap_or(file);
        index.push_str(&format!("\t{}\t{}\n", file, title.replace('\t', " ")));
        index.push_str(&title.replace('\t', " "));
        index.push('\n');
        let mut code = false;
        for line in source.lines().map(str::trim) {
            if line.starts_with("```") || line.starts_with("~~~") {
                code = !code;
                continue;
            }
            if code || line.is_empty() || line.starts_with("# ") || line.starts_with("<!--") {
                continue;
            }
            let normalized = line.split_whitespace().collect::<Vec<_>>().join(" ");
            // Bound each record and keep enough overlap for phrase queries at a boundary.
            let chars = normalized.chars().collect::<Vec<_>>();
            for start in (0..chars.len()).step_by(200) {
                let end = (start + 300).min(chars.len());
                index.extend(chars[start..end].iter());
                index.push('\n');
                if end == chars.len() {
                    break;
                }
            }
        }
    }
    fs::write(out, index)
}
