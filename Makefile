# zpath — atalhos de desenvolvimento e instalação
CARGO ?= cargo
BIN   := target/release/zpath

.PHONY: all build release run test lint fmt install uninstall clean

all: release

build:
	$(CARGO) build

release:
	$(CARGO) build --release

run:
	$(CARGO) run

test:
	$(CARGO) test

lint:
	$(CARGO) fmt --check
	$(CARGO) clippy --all-targets -- -D warnings

fmt:
	$(CARGO) fmt

## Compila em modo release e instala binário, ícone e atalho no menu
install: release
	$(BIN) install

## Remove binário, ícone e atalho (pergunta sobre .zshrc e config)
uninstall:
	@if command -v zpath >/dev/null 2>&1; then zpath uninstall; \
	elif [ -x "$(BIN)" ]; then $(BIN) uninstall; \
	else echo "zpath não encontrado; rode 'make release' primeiro"; fi

clean:
	$(CARGO) clean
