.PHONY: all build install uninstall clean changelog licenses

PREFIX ?= $(HOME)/.local
DESTDIR ?=
BIN := target/release/elx

all: build

build:
	cargo build --release --locked

# Rebuilt when sources change, so a stale binary is never installed.
$(BIN): Cargo.toml Cargo.lock $(shell find src -name '*.rs')
	cargo build --release --locked
	@# cargo leaves the binary alone when nothing really changed; refresh its time for make.
	touch $@

# make install                      -> ~/.local/bin/elx (+ man page and completions)
# make install PREFIX=/usr DESTDIR=pkg   for packaging
# Depends on the binary, not on `build`, so `make && sudo make install` does not run cargo as root.
install: $(BIN)
	install -Dm755 $(BIN) $(DESTDIR)$(PREFIX)/bin/elx
	$(BIN) --man | install -Dm644 /dev/stdin $(DESTDIR)$(PREFIX)/share/man/man1/elx.1
	$(BIN) --completions bash | install -Dm644 /dev/stdin $(DESTDIR)$(PREFIX)/share/bash-completion/completions/elx
	$(BIN) --completions zsh | install -Dm644 /dev/stdin $(DESTDIR)$(PREFIX)/share/zsh/site-functions/_elx
	$(BIN) --completions fish | install -Dm644 /dev/stdin $(DESTDIR)$(PREFIX)/share/fish/vendor_completions.d/elx.fish
	@echo "Installed to $(DESTDIR)$(PREFIX)/bin/elx"

uninstall:
	rm -f $(DESTDIR)$(PREFIX)/bin/elx $(DESTDIR)$(PREFIX)/share/man/man1/elx.1 \
		$(DESTDIR)$(PREFIX)/share/bash-completion/completions/elx \
		$(DESTDIR)$(PREFIX)/share/zsh/site-functions/_elx \
		$(DESTDIR)$(PREFIX)/share/fish/vendor_completions.d/elx.fish

clean:
	cargo clean

# TAG=vX.Y.Z labels unreleased commits with the upcoming version.
changelog:
	git-cliff $(if $(TAG),--tag $(TAG)) -o CHANGELOG.md

# The licenses of the crates compiled into the binary (needs cargo-about); regenerate on release.
licenses:
	cargo about generate --locked about.hbs -o THIRD-PARTY-LICENSES.html
