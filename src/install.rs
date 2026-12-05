//! Instalação no sistema: binário, ícone e atalho no menu de aplicativos.

use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result};

use crate::config::{AppPaths, Config, Entry};
use crate::zsh;

pub const ICON_SVG: &str = include_str!("../assets/zpath.svg");
pub const DESKTOP_TEMPLATE: &str = include_str!("../assets/zpath.desktop.in");

struct Targets {
    bin_dir: PathBuf,
    bin: PathBuf,
    icon_root: PathBuf,
    icon: PathBuf,
    apps_dir: PathBuf,
    desktop: PathBuf,
}

impl Targets {
    fn new(home: &Path) -> Self {
        let bin_dir = home.join(".local/bin");
        let icon_root = home.join(".local/share/icons/hicolor");
        let apps_dir = home.join(".local/share/applications");
        Self {
            bin: bin_dir.join("zpath"),
            icon: icon_root.join("scalable/apps/zpath.svg"),
            desktop: apps_dir.join("zpath.desktop"),
            bin_dir,
            icon_root,
            apps_dir,
        }
    }
}

/// Conteúdo do .desktop com o caminho do executável.
pub fn desktop_entry(exec: &Path) -> String {
    // O caminho absoluto garante que o atalho funcione mesmo se a sessão
    // gráfica ainda não tiver ~/.local/bin no PATH.
    let exec = exec.to_string_lossy();
    let exec = if exec.contains(' ') {
        format!("\"{exec}\"")
    } else {
        exec.into_owned()
    };
    DESKTOP_TEMPLATE.replace("{{EXEC}}", &exec)
}

pub fn install(paths: &AppPaths) -> Result<()> {
    let t = Targets::new(&paths.home);

    // 1. Binário
    let current =
        std::env::current_exe().context("não foi possível localizar o executável atual")?;
    fs::create_dir_all(&t.bin_dir)
        .with_context(|| format!("falha ao criar {}", t.bin_dir.display()))?;
    let same = fs::canonicalize(&current).ok() == fs::canonicalize(&t.bin).ok();
    if same {
        println!("✓ binário já está em {}", t.bin.display());
    } else {
        // Copia para um temporário e renomeia: funciona mesmo se o zpath
        // instalado estiver aberto (evita "Text file busy").
        let tmp = t.bin_dir.join(".zpath.tmp");
        fs::copy(&current, &tmp)
            .with_context(|| format!("falha ao copiar o binário para {}", tmp.display()))?;
        let mut perm = fs::metadata(&tmp)?.permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
        fs::set_permissions(&tmp, perm)?;
        fs::rename(&tmp, &t.bin)
            .with_context(|| format!("falha ao instalar {}", t.bin.display()))?;
        println!("✓ binário instalado em {}", t.bin.display());
    }

    // 2. Ícone
    if let Some(dir) = t.icon.parent() {
        fs::create_dir_all(dir).with_context(|| format!("falha ao criar {}", dir.display()))?;
    }
    fs::write(&t.icon, ICON_SVG)
        .with_context(|| format!("falha ao escrever {}", t.icon.display()))?;
    println!("✓ ícone instalado em {}", t.icon.display());

    // 3. Atalho
    fs::create_dir_all(&t.apps_dir)
        .with_context(|| format!("falha ao criar {}", t.apps_dir.display()))?;
    fs::write(&t.desktop, desktop_entry(&t.bin))
        .with_context(|| format!("falha ao escrever {}", t.desktop.display()))?;
    println!("✓ atalho criado em {}", t.desktop.display());

    // 4. Caches
    refresh_caches(&t);

    // 5. ~/.local/bin no PATH?
    if !dir_in_env_path(&t.bin_dir) {
        println!();
        println!("⚠ {} não está no seu PATH.", t.bin_dir.display());
        if confirm("Quer que o zpath adicione essa pasta ao PATH do zsh?", true)? {
            add_local_bin(paths, &t.bin_dir)?;
        } else {
            println!("Tudo bem. Você pode fazer isso depois com: zpath add ~/.local/bin");
        }
    }

    println!();
    println!("🎉 zpath instalado! Procure por \"zpath\" no menu de aplicativos ou rode `zpath`.");
    Ok(())
}

fn add_local_bin(paths: &AppPaths, bin_dir: &Path) -> Result<()> {
    let mut cfg = Config::load(&paths.config_file)?;
    let p = bin_dir.to_string_lossy().into_owned();
    if !cfg.contains_path(&p) {
        cfg.add(Entry::new(p, Some("Binários locais".into())))?;
    }
    zsh::save_all(&mut cfg, paths)?;
    if zsh::integrate(paths)? {
        println!("✓ linha do zpath adicionada ao {}", paths.zshrc.display());
    }
    println!("✓ ~/.local/bin adicionado. {}", zsh::FIRST_TIME_HINT);
    Ok(())
}

pub fn uninstall(paths: &AppPaths, assume_yes: bool) -> Result<()> {
    let t = Targets::new(&paths.home);
    for (file, what) in [
        (&t.bin, "binário"),
        (&t.icon, "ícone"),
        (&t.desktop, "atalho"),
    ] {
        match fs::remove_file(file) {
            Ok(()) => println!("✓ {what} removido ({})", file.display()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                println!("· {what} não estava instalado ({})", file.display());
            }
            Err(e) => {
                return Err(e).with_context(|| format!("falha ao remover {}", file.display()))
            }
        }
    }
    refresh_caches(&t);

    if zsh::check_integration(paths)
        && (assume_yes || confirm("Remover também a linha do zpath do ~/.zshrc?", false)?)
        && zsh::unintegrate(paths)?
    {
        println!(
            "✓ linha removida do {} (backup em {})",
            paths.zshrc.display(),
            paths.zshrc_backup.display()
        );
    }

    if paths.config_dir.exists()
        && (assume_yes
            || confirm(
                &format!(
                    "Remover também a configuração em {}?",
                    paths.config_dir.display()
                ),
                false,
            )?)
    {
        fs::remove_dir_all(&paths.config_dir)
            .with_context(|| format!("falha ao remover {}", paths.config_dir.display()))?;
        println!("✓ configuração removida");
    }

    println!("👋 zpath desinstalado.");
    Ok(())
}

/// Atualiza os caches do desktop/ícones, se as ferramentas existirem.
fn refresh_caches(t: &Targets) {
    run_optional("update-desktop-database", &[t.apps_dir.as_os_str()]);
    run_optional(
        "gtk-update-icon-cache",
        &["-f".as_ref(), "-t".as_ref(), t.icon_root.as_os_str()],
    );
}

fn run_optional(cmd: &str, args: &[&std::ffi::OsStr]) {
    match Command::new(cmd).args(args).output() {
        Ok(out) if out.status.success() => println!("✓ {cmd}"),
        Ok(_) => println!("· {cmd} terminou com erro (ignorado)"),
        Err(_) => println!("· {cmd} não encontrado (ignorado)"),
    }
}

fn dir_in_env_path(dir: &Path) -> bool {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).any(|d| d == dir))
        .unwrap_or(false)
}

/// Pergunta sim/não no terminal. Sem resposta (EOF) usa o padrão.
pub fn confirm(question: &str, default_yes: bool) -> Result<bool> {
    let hint = if default_yes { "[S/n]" } else { "[s/N]" };
    print!("{question} {hint} ");
    io::stdout().flush()?;
    let mut line = String::new();
    if io::stdin().lock().read_line(&mut line)? == 0 {
        println!();
        return Ok(default_yes);
    }
    Ok(match line.trim().to_lowercase().as_str() {
        "" => default_yes,
        "s" | "sim" | "y" | "yes" => true,
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_tem_campos_obrigatorios() {
        let d = desktop_entry(Path::new("/home/ana/.local/bin/zpath"));
        for needle in [
            "Name=zpath",
            "Comment=Gerencie o PATH do zsh",
            "Exec=/home/ana/.local/bin/zpath",
            "Icon=zpath",
            "Terminal=false",
            "Categories=Development;Utility;",
        ] {
            assert!(d.contains(needle), "faltou {needle}");
        }
        assert!(!d.contains("{{"));
    }

    #[test]
    fn icone_e_svg() {
        assert!(ICON_SVG.contains("<svg"));
    }
}
