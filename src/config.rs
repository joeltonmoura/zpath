//! Configuração persistente do zpath (`~/.config/zpath/config.toml`).

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

/// Caminhos de arquivos usados pelo zpath. Centralizado para facilitar testes
/// (basta apontar `home` para um diretório temporário).
#[derive(Debug, Clone)]
pub struct AppPaths {
    pub home: PathBuf,
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub paths_zsh: PathBuf,
    pub zshrc: PathBuf,
    pub zshrc_backup: PathBuf,
}

impl AppPaths {
    /// Caminhos reais do usuário atual.
    pub fn detect() -> Result<Self> {
        let home = dirs::home_dir().context("não foi possível descobrir a pasta home")?;
        // Respeita $ZDOTDIR se o usuário usa um diretório de dotfiles do zsh.
        let zdotdir = std::env::var_os("ZDOTDIR")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
        Ok(Self::with_home(home, zdotdir))
    }

    /// Caminhos montados a partir de uma home arbitrária.
    pub fn with_home(home: PathBuf, zdotdir: Option<PathBuf>) -> Self {
        // O arquivo gerado é referenciado como ~/.config/zpath/paths.zsh no
        // .zshrc, por isso usamos sempre ~/.config (e não $XDG_CONFIG_HOME).
        let config_dir = home.join(".config").join("zpath");
        let zsh_dir = zdotdir.unwrap_or_else(|| home.clone());
        Self {
            config_file: config_dir.join("config.toml"),
            paths_zsh: config_dir.join("paths.zsh"),
            zshrc: zsh_dir.join(".zshrc"),
            zshrc_backup: zsh_dir.join(".zshrc.zpath.bak"),
            config_dir,
            home,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    Dark,
    Light,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct UiPrefs {
    #[serde(default)]
    pub theme: Theme,
}

/// Uma pasta gerenciada pelo zpath.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Caminho absoluto (já expandido).
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    #[serde(default = "default_true")]
    pub active: bool,
    /// Posição na lista: 0 = maior prioridade no PATH.
    #[serde(default)]
    pub order: u32,
}

fn default_true() -> bool {
    true
}

impl Entry {
    pub fn new(path: impl Into<String>, alias: Option<String>) -> Self {
        Self {
            path: path.into(),
            alias: alias.filter(|a| !a.trim().is_empty()),
            active: true,
            order: 0,
        }
    }

    /// Nome para exibição: apelido ou, na falta dele, o nome da pasta.
    pub fn display_name(&self) -> String {
        if let Some(alias) = &self.alias {
            return alias.clone();
        }
        let p = Path::new(&self.path);
        // Para pastas "bin", o nome do pai é mais informativo (go/bin → go).
        let name = match p.file_name().and_then(|n| n.to_str()) {
            Some("bin") => p
                .parent()
                .and_then(|pp| pp.file_name())
                .and_then(|n| n.to_str()),
            other => other,
        };
        let name = name
            .map(|n| n.trim_start_matches('.'))
            .filter(|n| !n.is_empty());
        name.unwrap_or(&self.path).to_string()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub ui: UiPrefs,
    #[serde(default)]
    pub entries: Vec<Entry>,
}

impl Config {
    /// Carrega a configuração; retorna uma configuração vazia se o arquivo não existir.
    pub fn load(file: &Path) -> Result<Self> {
        if !file.exists() {
            return Ok(Self::default());
        }
        let text =
            fs::read_to_string(file).with_context(|| format!("falha ao ler {}", file.display()))?;
        let mut cfg: Config = toml::from_str(&text)
            .with_context(|| format!("config inválida em {}", file.display()))?;
        cfg.entries.sort_by_key(|e| e.order);
        cfg.renumber();
        Ok(cfg)
    }

    /// Salva de forma atômica (escreve num temporário e renomeia).
    pub fn save(&mut self, file: &Path) -> Result<()> {
        self.renumber();
        let text = toml::to_string_pretty(self).context("falha ao serializar a config")?;
        write_atomic(file, &text)
    }

    /// Reescreve o campo `order` de acordo com a posição na lista.
    pub fn renumber(&mut self) {
        for (i, e) in self.entries.iter_mut().enumerate() {
            e.order = u32::try_from(i).unwrap_or(u32::MAX);
        }
    }

    pub fn contains_path(&self, path: &str) -> bool {
        let norm = normalize(path);
        self.entries.iter().any(|e| normalize(&e.path) == norm)
    }

    /// Procura uma entrada por caminho (já expandido) ou por apelido.
    pub fn find(&self, needle: &str, home: &Path) -> Option<usize> {
        let expanded = expand_path(needle, home);
        let norm = normalize(&expanded.to_string_lossy());
        self.entries
            .iter()
            .position(|e| normalize(&e.path) == norm)
            .or_else(|| {
                self.entries
                    .iter()
                    .position(|e| e.alias.as_deref() == Some(needle))
            })
    }

    /// Adiciona uma entrada no fim da lista. Erra se o caminho já existe.
    pub fn add(&mut self, entry: Entry) -> Result<()> {
        if self.contains_path(&entry.path) {
            bail!("{} já está no zpath", entry.path);
        }
        if let Some(alias) = &entry.alias {
            if self.entries.iter().any(|e| e.alias.as_ref() == Some(alias)) {
                bail!("o apelido \"{alias}\" já está em uso");
            }
        }
        self.entries.push(entry);
        self.renumber();
        Ok(())
    }
}

/// Remove barras finais para comparar caminhos (`/a/b/` == `/a/b`).
pub fn normalize(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Expande `~`, `~/...`, `$HOME` e `${HOME}` no início do caminho.
/// Caminhos relativos são mantidos como estão (veja [`absolutize`]).
pub fn expand_path(input: &str, home: &Path) -> PathBuf {
    let input = input.trim();
    let rest = if input == "~" {
        Some("")
    } else if let Some(r) = input.strip_prefix("~/") {
        Some(r)
    } else if let Some(r) = input.strip_prefix("${HOME}") {
        (r.is_empty() || r.starts_with('/')).then_some(r)
    } else if let Some(r) = input.strip_prefix("$HOME") {
        (r.is_empty() || r.starts_with('/')).then_some(r)
    } else {
        None
    };
    match rest {
        Some(r) => home.join(r.trim_start_matches('/')),
        None => PathBuf::from(input),
    }
}

/// Expande e torna o caminho absoluto (relativo ao diretório atual), sem
/// resolver links simbólicos.
pub fn absolutize(input: &str, home: &Path) -> Result<PathBuf> {
    let expanded = expand_path(input, home);
    let abs =
        std::path::absolute(&expanded).with_context(|| format!("caminho inválido: {input}"))?;
    // Remove componentes "." e ".." de forma léxica.
    let mut out = PathBuf::new();
    for comp in abs.components() {
        match comp {
            std::path::Component::ParentDir => {
                out.pop();
            }
            std::path::Component::CurDir => {}
            other => out.push(other),
        }
    }
    Ok(out)
}

/// Mostra o caminho com `~` no lugar da home (para a interface).
pub fn tildify(path: &str, home: &Path) -> String {
    let home_s = home.to_string_lossy();
    let home_s = home_s.trim_end_matches('/');
    if path == home_s {
        "~".to_string()
    } else if let Some(rest) = path.strip_prefix(home_s).filter(|r| r.starts_with('/')) {
        format!("~{rest}")
    } else {
        path.to_string()
    }
}

/// Escreve um arquivo de forma atômica, criando as pastas necessárias.
pub fn write_atomic(file: &Path, content: &str) -> Result<()> {
    let dir = file
        .parent()
        .with_context(|| format!("caminho sem pasta pai: {}", file.display()))?;
    fs::create_dir_all(dir).with_context(|| format!("falha ao criar {}", dir.display()))?;
    let name = file
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let tmp = dir.join(format!(".{name}.tmp"));
    fs::write(&tmp, content).with_context(|| format!("falha ao escrever {}", tmp.display()))?;
    fs::rename(&tmp, file).with_context(|| format!("falha ao salvar {}", file.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> PathBuf {
        PathBuf::from("/home/ana")
    }

    #[test]
    fn expande_til() {
        assert_eq!(expand_path("~", &home()), PathBuf::from("/home/ana"));
        assert_eq!(
            expand_path("~/go/bin", &home()),
            PathBuf::from("/home/ana/go/bin")
        );
        assert_eq!(
            expand_path("  ~/go/bin ", &home()),
            PathBuf::from("/home/ana/go/bin")
        );
    }

    #[test]
    fn expande_home() {
        assert_eq!(expand_path("$HOME", &home()), PathBuf::from("/home/ana"));
        assert_eq!(
            expand_path("$HOME/.cargo/bin", &home()),
            PathBuf::from("/home/ana/.cargo/bin")
        );
        assert_eq!(
            expand_path("${HOME}/.bun/bin", &home()),
            PathBuf::from("/home/ana/.bun/bin")
        );
    }

    #[test]
    fn nao_expande_o_que_nao_deve() {
        // ~usuario e $HOMEX não são a home do usuário atual.
        assert_eq!(expand_path("~bob/bin", &home()), PathBuf::from("~bob/bin"));
        assert_eq!(
            expand_path("$HOMEX/bin", &home()),
            PathBuf::from("$HOMEX/bin")
        );
        assert_eq!(
            expand_path("/usr/local/go/bin", &home()),
            PathBuf::from("/usr/local/go/bin")
        );
        assert_eq!(expand_path("/opt/~/x", &home()), PathBuf::from("/opt/~/x"));
    }

    #[test]
    fn absolutiza_e_limpa() {
        let p = absolutize("~/a/../b/./bin/", &home()).unwrap();
        assert_eq!(p, PathBuf::from("/home/ana/b/bin"));
    }

    #[test]
    fn tildify_funciona() {
        assert_eq!(tildify("/home/ana/go/bin", &home()), "~/go/bin");
        assert_eq!(tildify("/home/ana", &home()), "~");
        assert_eq!(tildify("/home/anabela/bin", &home()), "/home/anabela/bin");
    }

    #[test]
    fn nao_adiciona_duplicado() {
        let mut cfg = Config::default();
        cfg.add(Entry::new("/home/ana/go/bin", Some("go".into())))
            .unwrap();
        assert!(cfg.add(Entry::new("/home/ana/go/bin/", None)).is_err());
        assert!(cfg.add(Entry::new("/x/bin", Some("go".into()))).is_err());
        assert_eq!(cfg.find("go", &home()), Some(0));
        assert_eq!(cfg.find("~/go/bin", &home()), Some(0));
        assert_eq!(cfg.find("$HOME/go/bin/", &home()), Some(0));
    }

    #[test]
    fn salva_e_carrega() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("zpath/config.toml");
        let mut cfg = Config::default();
        cfg.add(Entry::new("/a/bin", None)).unwrap();
        cfg.add(Entry::new("/b/bin", Some("b".into()))).unwrap();
        cfg.entries[0].active = false;
        cfg.save(&file).unwrap();
        let loaded = Config::load(&file).unwrap();
        assert_eq!(loaded, cfg);
        assert_eq!(loaded.entries[1].order, 1);
    }

    #[test]
    fn nome_de_exibicao() {
        assert_eq!(Entry::new("/home/ana/go/bin", None).display_name(), "go");
        assert_eq!(Entry::new("/opt/tools", None).display_name(), "tools");
        assert_eq!(Entry::new("/x/bin", Some("X".into())).display_name(), "X");
    }
}
