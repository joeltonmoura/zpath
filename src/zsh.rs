//! Geração do `paths.zsh` e integração com o `~/.zshrc`.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result};

use crate::config::{normalize, write_atomic, AppPaths, Config, Entry};

/// Comentário que antecede a linha de source no .zshrc.
pub const MARKER: &str = "# zpath";
/// Dica mostrada após salvar: os terminais abertos recarregam sozinhos.
pub const RELOAD_HINT: &str = "Os terminais abertos atualizam no próximo comando.";
/// Dica após a primeira integração: terminais já abertos ainda não têm o hook.
pub const FIRST_TIME_HINT: &str = "Abra um novo terminal ou rode (só desta vez): source ~/.zshrc";

/// Linha adicionada ao .zshrc.
pub const SOURCE_LINE: &str =
    "[ -f ~/.config/zpath/paths.zsh ] && source ~/.config/zpath/paths.zsh";

/// Escapa um trecho para uso dentro de aspas duplas no zsh.
fn escape_dq(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if matches!(c, '"' | '\\' | '$' | '`') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Converte o caminho para a forma usada no script: `$HOME/...` quando a pasta
/// está dentro da home; caso contrário, o caminho absoluto (escapado).
pub fn shell_path(path: &str, home: &Path) -> String {
    let home_s = home.to_string_lossy();
    let home_s = home_s.trim_end_matches('/');
    let path = normalize(path);
    if !home_s.is_empty() {
        if path == home_s {
            return "$HOME".to_string();
        }
        if let Some(rest) = path.strip_prefix(home_s).filter(|r| r.starts_with('/')) {
            return format!("$HOME{}", escape_dq(rest));
        }
    }
    escape_dq(&path)
}

/// Início do `paths.zsh`: desfaz o que o zpath adicionou da última vez
/// (para recarregar sem duplicar e para que desativar/remover funcione) e
/// define a função que adiciona uma pasta só se ela ainda não está no PATH.
const HEADER: &str = r#"# Gerado pelo zpath — não edite à mão (use `zpath` ou `zpath --help`).
# A primeira pasta da lista no zpath tem prioridade no PATH.

# Tira do PATH o que o zpath adicionou antes (recarregar sem duplicar).
typeset -ga _zpath_added
path=(${path:|_zpath_added})
_zpath_added=()
_zpath_add() {
  [[ ":$PATH:" == *":$1:"* ]] && return 0
  path=("$1" $path)
  _zpath_added+=("$1")
}

"#;

/// Fim do `paths.zsh`: hook que faz os terminais já abertos recarregarem o
/// arquivo sozinhos (antes do próximo prompt) quando o zpath salvar.
const FOOTER: &str = r#"unfunction _zpath_add

# Terminais já abertos recarregam este arquivo sozinhos quando ele muda.
if [[ -z $_zpath_hooked ]] && zmodload -F zsh/stat b:zstat 2>/dev/null; then
  typeset -g _zpath_hooked=1 _zpath_stamp=
  _zpath_reload() {
    local -A st
    zstat -H st -- "$HOME/.config/zpath/paths.zsh" 2>/dev/null || return 0
    local old=$_zpath_stamp
    _zpath_stamp="$st[inode]:$st[mtime]:$st[size]"
    [[ -n $old && $old != $_zpath_stamp ]] && source "$HOME/.config/zpath/paths.zsh"
    return 0
  }
  precmd_functions+=(_zpath_reload)
  _zpath_reload
fi
"#;

/// Gera o conteúdo do `paths.zsh` a partir das entradas.
///
/// - Só entradas ativas, sem repetir o mesmo caminho.
/// - A primeira entrada da lista fica primeiro no PATH (maior prioridade):
///   como cada linha *prefixa* o PATH, as linhas são emitidas em ordem reversa.
/// - Pastas que já estão no PATH (por outro motivo) não são duplicadas.
/// - Terminais abertos recarregam o arquivo sozinhos quando ele muda.
pub fn generate(entries: &[Entry], home: &Path) -> String {
    let mut seen = Vec::<String>::new();
    let mut active: Vec<&Entry> = Vec::new();
    let mut sorted: Vec<&Entry> = entries.iter().collect();
    sorted.sort_by_key(|e| e.order);
    for e in sorted {
        let norm = normalize(&e.path);
        if !e.active || e.path.contains('\n') || seen.contains(&norm) {
            continue;
        }
        seen.push(norm);
        active.push(e);
    }

    let mut out = String::new();
    out.push_str(HEADER);
    for e in active.iter().rev() {
        let p = shell_path(&e.path, home);
        if let Some(alias) = &e.alias {
            out.push_str(&format!("# {}\n", alias.replace('\n', " ")));
        }
        out.push_str(&format!("_zpath_add \"{p}\"\n"));
    }
    if active.is_empty() {
        out.push_str("# (nenhuma pasta ativa)\n");
    }
    out.push_str(FOOTER);
    out
}

/// Regera o `paths.zsh` se ele existe mas está diferente do que a config
/// gera hoje (ex.: depois de atualizar o zpath). Retorna `true` se reescreveu.
pub fn refresh_paths_file(cfg: &Config, paths: &AppPaths) -> Result<bool> {
    let Ok(current) = fs::read_to_string(&paths.paths_zsh) else {
        return Ok(false);
    };
    if current == generate(&cfg.entries, &paths.home) {
        return Ok(false);
    }
    write_paths_file(cfg, paths)?;
    Ok(true)
}

/// Escreve o `paths.zsh` a partir da configuração.
pub fn write_paths_file(cfg: &Config, paths: &AppPaths) -> Result<()> {
    write_atomic(&paths.paths_zsh, &generate(&cfg.entries, &paths.home))
}

/// Verdadeiro se o conteúdo do .zshrc já carrega o paths.zsh (linha não comentada).
pub fn is_integrated(zshrc: &str) -> bool {
    zshrc.lines().any(is_source_line)
}

fn is_source_line(line: &str) -> bool {
    let t = line.trim();
    !t.starts_with('#')
        && t.contains("zpath/paths.zsh")
        && (t.contains("source ") || t.contains(". "))
}

/// Retorna o novo conteúdo do .zshrc com a integração, ou `None` se já está integrado.
pub fn add_integration(zshrc: &str) -> Option<String> {
    if is_integrated(zshrc) {
        return None;
    }
    let mut out = zshrc.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(MARKER);
    out.push('\n');
    out.push_str(SOURCE_LINE);
    out.push('\n');
    Some(out)
}

/// Remove a integração (linha de source e o comentário `# zpath` logo acima).
/// Retorna `None` se não havia nada para remover.
pub fn remove_integration(zshrc: &str) -> Option<String> {
    if !is_integrated(zshrc) {
        return None;
    }
    let lines: Vec<&str> = zshrc.lines().collect();
    let mut keep = vec![true; lines.len()];
    for (i, line) in lines.iter().enumerate() {
        if is_source_line(line) {
            keep[i] = false;
            if i > 0 && lines[i - 1].trim() == MARKER {
                keep[i - 1] = false;
                // Remove também a linha em branco que adicionamos antes do marcador.
                if i > 1 && lines[i - 2].trim().is_empty() && i + 1 == lines.len() {
                    keep[i - 2] = false;
                }
            }
        }
    }
    let mut out: String = lines
        .iter()
        .zip(&keep)
        .filter(|(_, k)| **k)
        .map(|(l, _)| format!("{l}\n"))
        .collect();
    if !zshrc.ends_with('\n') && out.ends_with('\n') {
        out.pop();
    }
    Some(out)
}

/// Estado da integração no arquivo real.
pub fn check_integration(paths: &AppPaths) -> bool {
    fs::read_to_string(&paths.zshrc)
        .map(|c| is_integrated(&c))
        .unwrap_or(false)
}

/// Integra ao .zshrc (fazendo backup antes). Retorna `true` se alterou o arquivo.
pub fn integrate(paths: &AppPaths) -> Result<bool> {
    let current = if paths.zshrc.exists() {
        fs::read_to_string(&paths.zshrc)
            .with_context(|| format!("falha ao ler {}", paths.zshrc.display()))?
    } else {
        String::new()
    };
    let Some(new) = add_integration(&current) else {
        return Ok(false);
    };
    if paths.zshrc.exists() {
        fs::write(&paths.zshrc_backup, &current)
            .with_context(|| format!("falha ao criar backup {}", paths.zshrc_backup.display()))?;
    }
    // fs::write segue links simbólicos (bom para quem versiona dotfiles).
    fs::write(&paths.zshrc, new)
        .with_context(|| format!("falha ao escrever {}", paths.zshrc.display()))?;
    Ok(true)
}

/// Remove a integração do .zshrc (com backup). Retorna `true` se alterou.
pub fn unintegrate(paths: &AppPaths) -> Result<bool> {
    if !paths.zshrc.exists() {
        return Ok(false);
    }
    let current = fs::read_to_string(&paths.zshrc)
        .with_context(|| format!("falha ao ler {}", paths.zshrc.display()))?;
    let Some(new) = remove_integration(&current) else {
        return Ok(false);
    };
    fs::write(&paths.zshrc_backup, &current)
        .with_context(|| format!("falha ao criar backup {}", paths.zshrc_backup.display()))?;
    fs::write(&paths.zshrc, new)
        .with_context(|| format!("falha ao escrever {}", paths.zshrc.display()))?;
    Ok(true)
}

/// Salva config + paths.zsh. Na primeira execução (paths.zsh ainda não
/// gerado), também integra ao .zshrc. Retorna `true` se o .zshrc foi alterado.
pub fn save_all(cfg: &mut Config, paths: &AppPaths) -> Result<bool> {
    let first_run = !paths.paths_zsh.exists();
    cfg.save(&paths.config_file)?;
    write_paths_file(cfg, paths)?;
    if first_run {
        integrate(paths)
    } else {
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn home() -> PathBuf {
        PathBuf::from("/home/ana")
    }

    fn entry(path: &str, active: bool, order: u32) -> Entry {
        Entry {
            path: path.into(),
            alias: None,
            active,
            order,
        }
    }

    #[test]
    fn usa_home_no_caminho() {
        assert_eq!(shell_path("/home/ana/go/bin", &home()), "$HOME/go/bin");
        assert_eq!(shell_path("/home/ana/go/bin/", &home()), "$HOME/go/bin");
        assert_eq!(shell_path("/home/ana", &home()), "$HOME");
        assert_eq!(
            shell_path("/home/anabela/bin", &home()),
            "/home/anabela/bin"
        );
        assert_eq!(
            shell_path("/usr/local/go/bin", &home()),
            "/usr/local/go/bin"
        );
    }

    #[test]
    fn escapa_caracteres_especiais() {
        assert_eq!(
            shell_path("/opt/a\"b$c`d\\e", &home()),
            "/opt/a\\\"b\\$c\\`d\\\\e"
        );
        assert_eq!(shell_path("/home/ana/$x", &home()), "$HOME/\\$x");
    }

    #[test]
    fn gera_somente_ativas_em_ordem_reversa() {
        let entries = vec![
            entry("/home/ana/go/bin", true, 0),
            entry("/opt/inativo/bin", false, 1),
            entry("/usr/local/go/bin", true, 2),
        ];
        let out = generate(&entries, &home());
        let lines: Vec<&str> = out
            .lines()
            .filter(|l| l.starts_with("_zpath_add \""))
            .collect();
        assert_eq!(
            lines,
            vec![
                r#"_zpath_add "/usr/local/go/bin""#,
                r#"_zpath_add "$HOME/go/bin""#,
            ]
        );
        assert!(!out.contains("inativo"));
    }

    #[test]
    fn respeita_campo_order() {
        let entries = vec![entry("/b", true, 1), entry("/a", true, 0)];
        let out = generate(&entries, &home());
        let pos_a = out.find("_zpath_add \"/a\"").unwrap();
        let pos_b = out.find("_zpath_add \"/b\"").unwrap();
        // /a tem prioridade → é prefixado por último → aparece depois no arquivo.
        assert!(pos_b < pos_a);
    }

    #[test]
    fn nao_duplica_entradas() {
        let entries = vec![
            entry("/home/ana/go/bin", true, 0),
            entry("/home/ana/go/bin/", true, 1),
        ];
        let out = generate(&entries, &home());
        assert_eq!(out.matches("_zpath_add \"$HOME/go/bin\"").count(), 1);
    }

    #[test]
    fn gera_comentario_com_apelido_e_vazio() {
        let mut e = entry("/x/bin", true, 0);
        e.alias = Some("Ferramentas".into());
        assert!(generate(&[e], &home()).contains("# Ferramentas\n"));
        assert!(generate(&[], &home()).contains("nenhuma pasta ativa"));
    }

    #[test]
    fn detecta_linha_no_zshrc() {
        assert!(!is_integrated(""));
        assert!(!is_integrated("export FOO=1\n"));
        assert!(is_integrated(&format!("x=1\n{SOURCE_LINE}\n")));
        assert!(is_integrated("  source ~/.config/zpath/paths.zsh\n"));
        assert!(is_integrated(". $HOME/.config/zpath/paths.zsh\n"));
        // Linha comentada não conta.
        assert!(!is_integrated(&format!("# {SOURCE_LINE}\n")));
    }

    #[test]
    fn nao_duplica_integracao() {
        let original = "export EDITOR=vim";
        let once = add_integration(original).unwrap();
        assert_eq!(
            once,
            format!("export EDITOR=vim\n\n{MARKER}\n{SOURCE_LINE}\n")
        );
        assert!(add_integration(&once).is_none());
        assert_eq!(once.matches(SOURCE_LINE).count(), 1);
        assert_eq!(
            add_integration("").unwrap(),
            format!("{MARKER}\n{SOURCE_LINE}\n")
        );
    }

    #[test]
    fn remove_integracao_restaura_original() {
        let original = "export EDITOR=vim\n";
        let with = add_integration(original).unwrap();
        assert_eq!(remove_integration(&with).unwrap(), original);
        assert!(remove_integration(original).is_none());
    }

    #[test]
    fn integra_no_arquivo_com_backup() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_home(dir.path().to_path_buf(), None);
        fs::write(&paths.zshrc, "alias ll='ls -l'\n").unwrap();

        assert!(integrate(&paths).unwrap());
        assert!(!integrate(&paths).unwrap()); // segunda vez não mexe
        let content = fs::read_to_string(&paths.zshrc).unwrap();
        assert_eq!(content.matches(SOURCE_LINE).count(), 1);
        assert_eq!(
            fs::read_to_string(&paths.zshrc_backup).unwrap(),
            "alias ll='ls -l'\n"
        );
        assert!(check_integration(&paths));

        assert!(unintegrate(&paths).unwrap());
        assert_eq!(
            fs::read_to_string(&paths.zshrc).unwrap(),
            "alias ll='ls -l'\n"
        );
    }

    #[test]
    fn primeira_execucao_integra() {
        let dir = tempfile::tempdir().unwrap();
        let paths = AppPaths::with_home(dir.path().to_path_buf(), None);
        let mut cfg = Config::default();
        cfg.add(Entry::new(
            dir.path().join("go/bin").to_string_lossy(),
            None,
        ))
        .unwrap();
        assert!(save_all(&mut cfg, &paths).unwrap());
        assert!(!save_all(&mut cfg, &paths).unwrap());
        let gen = fs::read_to_string(&paths.paths_zsh).unwrap();
        assert!(gen.contains("$HOME/go/bin"));
    }

    /// Procura um zsh para os testes de integração (pula se não houver).
    fn zsh() -> Option<PathBuf> {
        ["/usr/bin/zsh", "/bin/zsh", "/run/host/usr/bin/zsh"]
            .iter()
            .map(PathBuf::from)
            .find(|p| p.exists())
    }

    /// Roda um script no zsh com HOME apontando para `home`.
    fn run_zsh(zsh: &Path, home: &Path, script: &str) -> String {
        let out = std::process::Command::new(zsh)
            .args(["-f", "-c", script])
            .env("HOME", home)
            .env("PATH", "/usr/bin:/bin")
            .output()
            .unwrap();
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    #[test]
    fn zsh_aplica_ordem_e_nao_duplica() {
        let Some(zsh) = zsh() else { return };
        let dir = tempfile::tempdir().unwrap();
        let h = dir.path();
        let paths = AppPaths::with_home(h.to_path_buf(), None);
        let a = h.join("a/bin").to_string_lossy().into_owned();
        let b = h.join("b/bin").to_string_lossy().into_owned();
        let cfg = Config {
            entries: vec![
                entry(&a, true, 0),
                entry(&b, true, 1),
                entry("/usr/bin", true, 2),
            ],
            ..Default::default()
        };
        write_paths_file(&cfg, &paths).unwrap();
        let f = paths.paths_zsh.to_string_lossy();
        let out = run_zsh(
            &zsh,
            h,
            &format!("source '{f}'; source '{f}'; print -r -- $PATH"),
        );
        // /usr/bin já estava no PATH: não duplica nem muda de lugar.
        assert_eq!(out, format!("{a}:{b}:/usr/bin:/bin"));
    }

    #[test]
    fn zsh_recarrega_sozinho_quando_o_arquivo_muda() {
        let Some(zsh) = zsh() else { return };
        let dir = tempfile::tempdir().unwrap();
        let h = dir.path();
        let paths = AppPaths::with_home(h.to_path_buf(), None);
        let a = h.join("a/bin").to_string_lossy().into_owned();
        let b = h.join("b/bin").to_string_lossy().into_owned();
        let mut cfg = Config {
            entries: vec![entry(&a, true, 0)],
            ..Default::default()
        };
        write_paths_file(&cfg, &paths).unwrap();

        // Simula: terminal aberto → zpath salva (remove a, adiciona b) → próximo prompt.
        cfg.entries = vec![entry(&b, true, 0)];
        let next = generate(&cfg.entries, h);
        let tmp = h.join("next.zsh");
        fs::write(&tmp, next).unwrap();
        let f = paths.paths_zsh.to_string_lossy();
        let script = format!(
            "module_path+=(/run/host/usr/lib/x86_64-linux-gnu/zsh/5.9); \
             source '{f}'; print -r -- ${{_zpath_hooked:-sem-hook}}; print -r -- $PATH; \
             for fn in $precmd_functions; do $fn; done; print -r -- $PATH; \
             mv '{tmp}' '{f}'; \
             for fn in $precmd_functions; do $fn; done; print -r -- $PATH",
            tmp = tmp.display()
        );
        let out = run_zsh(&zsh, h, &script);
        let lines: Vec<&str> = out.lines().collect();
        if lines.first() == Some(&"sem-hook") {
            // zsh/stat indisponível neste ambiente: o hook não é ativado.
            return;
        }
        assert_eq!(
            lines,
            vec![
                "1".to_string(),
                format!("{a}:/usr/bin:/bin"),
                format!("{a}:/usr/bin:/bin"),
                format!("{b}:/usr/bin:/bin"),
            ]
        );
    }
}
