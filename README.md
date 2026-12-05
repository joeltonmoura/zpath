# zpath

![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust)
![egui](https://img.shields.io/badge/GUI-eframe%2Fegui-blue)
![Linux](https://img.shields.io/badge/Linux-zsh-lightgrey?logo=linux)
![Licença MIT](https://img.shields.io/badge/licen%C3%A7a-MIT-green)

Um configurador simples para gerenciar as pastas do `PATH` no **zsh**, com interface gráfica e linha de comando.

<p align="center">
  <img src="docs/screenshot-dark.png" alt="zpath no tema escuro" width="45%">
  &nbsp;
  <img src="docs/screenshot-light.png" alt="zpath no tema claro" width="45%">
</p>

## Por que este projeto existe

Toda vez que eu instalava uma ferramenta nova (Go, Flutter, Node pelo nvm, Android SDK, Bun…), era o mesmo ritual: abrir o `~/.zshrc` e escrever mais um `export PATH=...`. Depois era lembrar de rodar `source`, conferir se não tinha duplicado nada e, meses depois, descobrir linhas apontando para pastas que nem existiam mais.

Eu não gostava de ficar configurando isso na mão, então fiz o **zpath**: você escolhe a pasta e ele coloca no `PATH`. Para ativar, desativar, mudar a prioridade ou remover, basta um clique, sem abrir editor nenhum.

Ele também procura sozinho as pastas comuns que existem na máquina e sugere adicionar. Avisa quando uma pasta sumiu ou não tem executáveis. E os terminais que já estão abertos se atualizam sozinhos, sem `source`.

## Destaques técnicos

- **Rust** com `eframe`/`egui`. A interface segue o visual GNOME/libadwaita, com barra de título própria, ícones desenhados, arrastar para reordenar e temas claro e escuro.
- **Mexe pouco no sistema:** o `~/.zshrc` ganha uma única linha, com backup. Tudo o mais fica num arquivo gerado (`~/.config/zpath/paths.zsh`), escrito de forma atômica.
- **Recarga automática:** um hook `precmd` do zsh detecta mudanças no arquivo e atualiza o `PATH` dos terminais abertos. Desativar ou remover uma pasta também vale, porque o script desfaz o que ele mesmo adicionou.
- **CLI e GUI no mesmo binário,** com `clap`. Erros são tratados com `anyhow`, sem `unwrap` em código de produção.
- **Testes:**
  - unitários: geração do script, integração com o `.zshrc` e expansão de `~` e `$HOME`
  - de integração: rodam um **zsh real** para validar ordem, deduplicação e recarga
- **Instalação nativa:** `zpath install` coloca binário, ícone SVG e atalho `.desktop` no menu de aplicativos.

## Como funciona

O zpath **nunca** mexe no seu `~/.zshrc` além de uma única linha:

```zsh
# zpath
[ -f ~/.config/zpath/paths.zsh ] && source ~/.config/zpath/paths.zsh
```

Ela é adicionada no primeiro salvamento (ou pelo botão **Integrar ao zsh**), sempre com backup em `~/.zshrc.zpath.bak`. Se a linha já existe, nada é duplicado. Se você usa `$ZDOTDIR`, o zpath usa `$ZDOTDIR/.zshrc`.

| Arquivo | O que é |
|---|---|
| `~/.config/zpath/config.toml` | Suas pastas: caminho, apelido, ativo e ordem |
| `~/.config/zpath/paths.zsh` | Gerado a partir da config. Não edite à mão |

Trecho principal de um `paths.zsh` gerado:

```zsh
# Tira do PATH o que o zpath adicionou antes (recarregar sem duplicar).
typeset -ga _zpath_added
path=(${path:|_zpath_added})
...
_zpath_add "/usr/local/go/bin"
# Go
_zpath_add "$HOME/go/bin"
...
# Terminais já abertos recarregam este arquivo sozinhos quando ele muda.
precmd_functions+=(_zpath_reload)
```

- Só as pastas **ativas** entram.
- A **primeira** da lista fica primeiro no `PATH`. Por isso as linhas saem em ordem reversa: cada uma coloca a pasta na frente.
- Uma pasta que já está no `PATH` por outro motivo, como o `~/.profile`, não é duplicada nem muda de lugar.
- O zpath lembra o que ele mesmo adicionou. Ao recarregar, tira isso do `PATH` antes de aplicar de novo. Assim, desativar ou remover uma pasta também vale nos terminais abertos.
- Pastas dentro da home viram `$HOME/...`.

### Sem precisar de `source`

Um programa não consegue mudar o ambiente de um terminal que já está aberto. Por isso o próprio zsh faz isso: o `paths.zsh` registra um hook `precmd`, que roda antes de cada prompt.

O hook verifica se o arquivo mudou, comparando inode, data e tamanho. Isso usa o módulo nativo `zsh/stat`, sem criar nenhum processo. Se mudou, ele recarrega o arquivo. Na prática, depois de salvar no zpath, **cada terminal aberto atualiza o `PATH` no próximo comando**.

A única vez em que é preciso rodar `source ~/.zshrc`, ou abrir um terminal novo, é logo após a primeira integração. Os terminais que já estavam abertos ainda não carregaram o zpath.

## Instalação

Requisitos: Rust estável (`rustup`) e as bibliotecas gráficas comuns do desktop. No Pop!_OS elas já vêm instaladas.

```console
$ git clone https://github.com/joeltonmoura/zpath.git && cd zpath
$ make install
    Finished `release` profile [optimized] target(s) in 1m 12s
target/release/zpath install
✓ binário instalado em /home/ana/.local/bin/zpath
✓ ícone instalado em /home/ana/.local/share/icons/hicolor/scalable/apps/zpath.svg
✓ atalho criado em /home/ana/.local/share/applications/zpath.desktop
✓ update-desktop-database
✓ gtk-update-icon-cache

🎉 zpath instalado! Procure por "zpath" no menu de aplicativos ou rode `zpath`.
```

Também funciona sem o `make`: `cargo build --release && ./target/release/zpath install`.

Se `~/.local/bin` não estiver no seu `PATH`, o próprio zpath oferece resolver isso 😄:

```console
⚠ /home/ana/.local/bin não está no seu PATH.
Quer que o zpath adicione essa pasta ao PATH do zsh? [S/n] s
✓ ~/.local/bin adicionado. Abra um novo terminal ou rode (só desta vez): source ~/.zshrc
```

O `install` faz o seguinte:

1. Copia o binário para `~/.local/bin/zpath`.
2. Instala o ícone em `~/.local/share/icons/hicolor/scalable/apps/zpath.svg`.
3. Cria `~/.local/share/applications/zpath.desktop`.
4. Atualiza os caches do menu e dos ícones, se as ferramentas existirem.

O `Exec=` do atalho usa o caminho absoluto do binário. Assim o atalho funciona mesmo antes de a sessão gráfica enxergar `~/.local/bin`.

## Uso

### Interface gráfica

```console
$ zpath
```

Ou abra **zpath** no menu de aplicativos.

O visual segue o estilo GNOME/libadwaita, com tema escuro ou claro. Tudo é **salvo automaticamente** a cada mudança, e um aviso confirma: *"Salvo! Os terminais abertos atualizam no próximo comando."*

- **+** (canto superior esquerdo): abre o seletor nativo de pastas. Também dá para arrastar pastas do gerenciador de arquivos para a janela.
- **Switch**: ativa ou desativa a pasta sem removê-la.
- **⠿** (alça): arraste para mudar a ordem. A de cima tem prioridade.
- **⋮** (menu da linha): oferece estas ações:
  - Renomear…
  - Mover para cima ou para baixo
  - Abrir pasta
  - Copiar caminho
  - Remover. O aviso que aparece tem um botão **Desfazer**.
- **⚠**: aparece quando a pasta não existe mais ou não tem nenhum executável.
- **Sugestões**: pastas comuns que existem na sua máquina, adicionadas com um clique. A busca cobre:
  - `~/.cargo/bin`, `~/go/bin`, `/usr/local/go/bin`, `~/.local/bin`
  - `~/flutter/bin`, `~/development/flutter/bin`
  - `~/.nvm/versions/node/*/bin`, `~/.bun/bin`, `~/.deno/bin`
  - `~/Android/Sdk/platform-tools`
- **☰** (menu principal): reúne estes itens:
  - Prévia do `paths.zsh`, que mostra o arquivo gerado e a linha do `~/.zshrc`
  - Tema claro ou escuro
  - Procurar sugestões de novo
  - Abrir a pasta de configuração
  - Estado da integração. Mostra "✓ Integrado ao ~/.zshrc" ou o item "Integrar ao zsh".
- Se o `~/.zshrc` ainda não carrega o zpath, uma faixa no topo mostra o botão **Integrar ao zsh**.

### Linha de comando

```console
$ zpath add ~/go/bin --alias go
✓ ~/go/bin adicionada
✓ linha do zpath adicionada ao /home/ana/.zshrc (backup em /home/ana/.zshrc.zpath.bak)
Salvo! Abra um novo terminal ou rode (só desta vez): source ~/.zshrc

$ zpath add ~/flutter/bin
✓ ~/flutter/bin adicionada
Salvo! Os terminais abertos atualizam no próximo comando.

$ zpath list
 1. ● go       ~/go/bin
 2. ● flutter  ~/flutter/bin

● ativa  ○ inativa   —   ✅ integrado ao ~/.zshrc

$ zpath toggle flutter
✓ ~/flutter/bin agora está inativa
Salvo! Os terminais abertos atualizam no próximo comando.

$ zpath remove go          # pelo apelido…
$ zpath remove ~/go/bin    # …ou pelo caminho
✓ ~/go/bin removida
Salvo! Os terminais abertos atualizam no próximo comando.
```

| Comando | O que faz |
|---|---|
| `zpath` | Abre a interface |
| `zpath add <pasta> [--alias nome]` | Adiciona uma pasta. Aceita `~`, `$HOME` e caminhos relativos |
| `zpath remove <pasta\|apelido>` | Remove (alias: `rm`) |
| `zpath list` | Lista as pastas (alias: `ls`) |
| `zpath toggle <pasta\|apelido>` | Ativa ou desativa |
| `zpath install` | Instala no sistema |
| `zpath uninstall [--yes]` | Desinstala |

## Desinstalação

```console
$ make uninstall          # ou: zpath uninstall
✓ binário removido (/home/ana/.local/bin/zpath)
✓ ícone removido (/home/ana/.local/share/icons/hicolor/scalable/apps/zpath.svg)
✓ atalho removido (/home/ana/.local/share/applications/zpath.desktop)
✓ update-desktop-database
✓ gtk-update-icon-cache
Remover também a linha do zpath do ~/.zshrc? [s/N] s
✓ linha removida do /home/ana/.zshrc (backup em /home/ana/.zshrc.zpath.bak)
Remover também a configuração em /home/ana/.config/zpath? [s/N] n
👋 zpath desinstalado.
```

`zpath uninstall --yes` remove tudo sem perguntar.

## Solução de problemas

**Texto embaralhado ou ilegível na janela**: o zpath usa OpenGL por padrão, o backend mais compatível. Se ainda assim o texto aparecer embaralhado, teste o outro backend gráfico:

```console
$ ZPATH_RENDERER=wgpu zpath
```

**`GLIBC_x.yy not found`**: o binário foi compilado em outro sistema (container, toolbox…). Recompile na sua máquina com `cargo clean --release && make install`.

## Desenvolvimento

```console
$ make test    # cargo test
$ make lint    # cargo fmt --check + cargo clippy -D warnings
$ make run     # cargo run (abre a interface)
```

Estrutura:

```
src/
├── main.rs        # sem subcomando → GUI; senão → CLI
├── cli.rs         # clap: add/remove/list/toggle/install/uninstall
├── config.rs      # config.toml, expansão de ~ e $HOME
├── zsh.rs         # geração do paths.zsh e integração com o .zshrc
├── detect.rs      # sugestões e checagem das pastas
├── install.rs     # instalação no sistema (ícone e .desktop via include_str!)
└── gui/           # eframe/egui: app, tema e widgets
assets/
├── zpath.svg
└── zpath.desktop.in
```

Em builds de debug, `ZPATH_SCREENSHOT=/tmp/tela.ppm cargo run` salva uma captura da janela e fecha. Isso ajuda a revisar o visual.
