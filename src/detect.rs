//! Detecção de pastas comuns e checagens de saúde das entradas.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use crate::config::Config;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Suggestion {
    pub label: String,
    pub path: PathBuf,
}

/// Situação de uma pasta do PATH.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Health {
    Ok,
    Missing,
    NotADir,
    NoExecutables,
}

impl Health {
    pub fn message(self) -> Option<&'static str> {
        match self {
            Health::Ok => None,
            Health::Missing => Some("A pasta não existe mais"),
            Health::NotADir => Some("O caminho não é uma pasta"),
            Health::NoExecutables => Some("Nenhum executável encontrado"),
        }
    }
}

pub fn health(path: &Path) -> Health {
    match fs::metadata(path) {
        Err(_) => Health::Missing,
        Ok(m) if !m.is_dir() => Health::NotADir,
        Ok(_) if !has_executables(path) => Health::NoExecutables,
        Ok(_) => Health::Ok,
    }
}

/// Verdadeiro se a pasta contém pelo menos um arquivo executável
/// (seguindo links simbólicos, como o shell faz).
pub fn has_executables(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    rd.flatten().any(|entry| {
        fs::metadata(entry.path())
            .map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    })
}

/// Candidatos fixos: (rótulo, caminho relativo à home ou absoluto).
const CANDIDATES: &[(&str, &str)] = &[
    ("Rust (cargo)", "~/.cargo/bin"),
    ("Go (pacotes)", "~/go/bin"),
    ("Go", "/usr/local/go/bin"),
    ("Binários locais", "~/.local/bin"),
    ("Flutter", "~/flutter/bin"),
    ("Flutter", "~/development/flutter/bin"),
    ("Bun", "~/.bun/bin"),
    ("Deno", "~/.deno/bin"),
    ("Android platform-tools", "~/Android/Sdk/platform-tools"),
];

/// Lista as pastas comuns que existem na máquina e ainda não estão na config.
pub fn suggestions(home: &Path, cfg: &Config) -> Vec<Suggestion> {
    let mut out: Vec<Suggestion> = Vec::new();

    for (label, raw) in CANDIDATES {
        let path = match raw.strip_prefix("~/") {
            Some(rest) => home.join(rest),
            None => PathBuf::from(raw),
        };
        out.push(Suggestion {
            label: (*label).to_string(),
            path,
        });
    }

    // Versões do nvm: ~/.nvm/versions/node/*/bin (mais nova primeiro).
    let nvm = home.join(".nvm/versions/node");
    if let Ok(rd) = fs::read_dir(&nvm) {
        let mut versions: Vec<String> = rd
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .collect();
        versions.sort_by_key(|v| std::cmp::Reverse(version_key(v)));
        for v in versions {
            out.push(Suggestion {
                label: format!("Node.js {} (nvm)", v.trim_start_matches('v')),
                path: nvm.join(&v).join("bin"),
            });
        }
    }

    out.retain(|s| s.path.is_dir() && !cfg.contains_path(&s.path.to_string_lossy()));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

/// Chave de ordenação para "v20.11.1" → [20, 11, 1].
fn version_key(v: &str) -> Vec<u64> {
    v.trim_start_matches('v')
        .split('.')
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Entry;

    fn make_exec(path: &Path) {
        fs::write(path, "#!/bin/sh\n").unwrap();
        let mut perm = fs::metadata(path).unwrap().permissions();
        perm.set_mode(0o755);
        fs::set_permissions(path, perm).unwrap();
    }

    #[test]
    fn detecta_sugestoes() {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path();
        fs::create_dir_all(home.join(".cargo/bin")).unwrap();
        fs::create_dir_all(home.join("go/bin")).unwrap();
        fs::create_dir_all(home.join(".nvm/versions/node/v18.2.0/bin")).unwrap();
        fs::create_dir_all(home.join(".nvm/versions/node/v20.11.1/bin")).unwrap();

        let mut cfg = Config::default();
        cfg.add(Entry::new(home.join("go/bin").to_string_lossy(), None))
            .unwrap();

        let s = suggestions(home, &cfg);
        let paths: Vec<PathBuf> = s
            .iter()
            .map(|s| s.path.clone())
            .filter(|p| p.starts_with(home))
            .collect();
        assert_eq!(
            paths,
            vec![
                home.join(".cargo/bin"),
                home.join(".nvm/versions/node/v20.11.1/bin"),
                home.join(".nvm/versions/node/v18.2.0/bin"),
            ]
        );
    }

    #[test]
    fn saude_da_pasta() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        assert_eq!(health(&d.join("nao-existe")), Health::Missing);
        assert_eq!(health(d), Health::NoExecutables);
        fs::write(d.join("leia-me.txt"), "oi").unwrap();
        assert_eq!(health(d), Health::NoExecutables);
        assert_eq!(health(&d.join("leia-me.txt")), Health::NotADir);
        make_exec(&d.join("ferramenta"));
        assert_eq!(health(d), Health::Ok);
    }
}
