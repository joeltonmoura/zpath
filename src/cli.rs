//! Interface de linha de comando.

use anyhow::{bail, Context, Result};
use clap::{Parser, Subcommand};

use crate::config::{absolutize, tildify, AppPaths, Config, Entry};
use crate::detect::{self, Health};
use crate::{install, zsh};

#[derive(Debug, Parser)]
#[command(
    name = "zpath",
    version,
    about = "Gerencie as pastas do PATH no zsh",
    long_about = "Gerencie as pastas do PATH no zsh.\n\nSem argumentos, abre a interface gráfica."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Cmd>,
}

#[derive(Debug, Subcommand)]
pub enum Cmd {
    /// Adiciona uma pasta ao PATH
    Add {
        /// Pasta a adicionar (aceita ~ e $HOME)
        pasta: String,
        /// Apelido para a pasta
        #[arg(short, long)]
        alias: Option<String>,
    },
    /// Remove uma pasta (pelo caminho ou apelido)
    #[command(alias = "rm")]
    Remove {
        /// Caminho ou apelido
        alvo: String,
    },
    /// Lista as pastas gerenciadas
    #[command(alias = "ls")]
    List,
    /// Ativa/desativa uma pasta (pelo caminho ou apelido)
    Toggle {
        /// Caminho ou apelido
        alvo: String,
    },
    /// Instala o zpath no sistema (binário, ícone e atalho no menu)
    Install,
    /// Remove o zpath do sistema
    Uninstall {
        /// Remove também a linha do ~/.zshrc e a configuração, sem perguntar
        #[arg(short, long)]
        yes: bool,
    },
}

pub fn run(cmd: Cmd) -> Result<()> {
    let paths = AppPaths::detect()?;
    match cmd {
        Cmd::Add { pasta, alias } => add(&paths, &pasta, alias),
        Cmd::Remove { alvo } => remove(&paths, &alvo),
        Cmd::List => list(&paths),
        Cmd::Toggle { alvo } => toggle(&paths, &alvo),
        Cmd::Install => install::install(&paths),
        Cmd::Uninstall { yes } => install::uninstall(&paths, yes),
    }
}

fn save(cfg: &mut Config, paths: &AppPaths) -> Result<()> {
    if zsh::save_all(cfg, paths)? {
        println!(
            "✓ linha do zpath adicionada ao {} (backup em {})",
            paths.zshrc.display(),
            paths.zshrc_backup.display()
        );
        println!("Salvo! {}", zsh::FIRST_TIME_HINT);
    } else if !zsh::check_integration(paths) {
        println!(
            "⚠ o ~/.zshrc ainda não carrega o zpath. Abra `zpath` e clique em \"Integrar ao zsh\"."
        );
    } else {
        println!("Salvo! {}", zsh::RELOAD_HINT);
    }
    Ok(())
}

fn add(paths: &AppPaths, pasta: &str, alias: Option<String>) -> Result<()> {
    let abs = absolutize(pasta, &paths.home)?;
    if !abs.is_dir() {
        bail!("{} não existe ou não é uma pasta", abs.display());
    }
    let mut cfg = Config::load(&paths.config_file)?;
    let shown = tildify(&abs.to_string_lossy(), &paths.home);
    cfg.add(Entry::new(abs.to_string_lossy(), alias))?;
    println!("✓ {shown} adicionada");
    if detect::health(&abs) == Health::NoExecutables {
        println!("⚠ atenção: a pasta não tem nenhum executável");
    }
    save(&mut cfg, paths)
}

fn find(cfg: &Config, paths: &AppPaths, alvo: &str) -> Result<usize> {
    cfg.find(alvo, &paths.home)
        .or_else(|| {
            // Aceita também caminhos relativos ao diretório atual.
            absolutize(alvo, &paths.home)
                .ok()
                .and_then(|p| cfg.find(&p.to_string_lossy(), &paths.home))
        })
        .with_context(|| format!("\"{alvo}\" não encontrado. Veja `zpath list`."))
}

fn remove(paths: &AppPaths, alvo: &str) -> Result<()> {
    let mut cfg = Config::load(&paths.config_file)?;
    let idx = find(&cfg, paths, alvo)?;
    let removed = cfg.entries.remove(idx);
    println!("✓ {} removida", tildify(&removed.path, &paths.home));
    save(&mut cfg, paths)
}

fn toggle(paths: &AppPaths, alvo: &str) -> Result<()> {
    let mut cfg = Config::load(&paths.config_file)?;
    let idx = find(&cfg, paths, alvo)?;
    let e = &mut cfg.entries[idx];
    e.active = !e.active;
    println!(
        "✓ {} agora está {}",
        tildify(&e.path, &paths.home),
        if e.active { "ativa" } else { "inativa" }
    );
    save(&mut cfg, paths)
}

fn list(paths: &AppPaths) -> Result<()> {
    let cfg = Config::load(&paths.config_file)?;
    if cfg.entries.is_empty() {
        println!("Nenhuma pasta ainda. Use `zpath add <pasta>` ou abra `zpath`.");
        return Ok(());
    }
    let name_w = cfg
        .entries
        .iter()
        .map(|e| e.display_name().chars().count())
        .max()
        .unwrap_or(0);
    for (i, e) in cfg.entries.iter().enumerate() {
        let mark = if e.active { "●" } else { "○" };
        let warn = detect::health(std::path::Path::new(&e.path))
            .message()
            .map(|m| format!("  ⚠ {m}"))
            .unwrap_or_default();
        println!(
            "{:>2}. {mark} {:<name_w$}  {}{warn}",
            i + 1,
            e.display_name(),
            tildify(&e.path, &paths.home),
        );
    }
    let status = if zsh::check_integration(paths) {
        "✅ integrado ao ~/.zshrc"
    } else {
        "⚠ não integrado ao ~/.zshrc"
    };
    println!("\n● ativa  ○ inativa   —   {status}");
    Ok(())
}
