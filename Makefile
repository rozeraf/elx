.PHONY: all build install uninstall clean changelog licenses dist

PREFIX ?= $(HOME)/.local
DESTDIR ?=
# cargo honours CARGO_TARGET_DIR, so the binary is looked for there too.
BIN := $(or $(CARGO_TARGET_DIR),target)/release/elx

all: build

# Through $(BIN), so a later `sudo make install` finds the binary fresh and does not run cargo as root.
build: $(BIN)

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

# dist/elx-X.Y.Z-x86_64-unknown-linux-gnu.tar.gz: the stripped binary, man page, completions,
# licenses and the docs README links to, plus .b2 and .sha256 checksums. CI attaches it to the GitHub release; elx-bin uses it.
VERSION := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)
DIST := elx-$(VERSION)-x86_64-unknown-linux-gnu
SOURCE_DATE_EPOCH ?= $(shell git log -1 --format=%ct 2>/dev/null || echo 0)
dist: $(BIN)
	rm -rf dist/$(DIST) dist/$(DIST).tar.gz*
	install -Dm755 $(BIN) dist/$(DIST)/elx
	strip dist/$(DIST)/elx
	$(BIN) --man > dist/$(DIST)/elx.1
	install -d dist/$(DIST)/completions
	$(BIN) --completions bash > dist/$(DIST)/completions/elx.bash
	$(BIN) --completions zsh > dist/$(DIST)/completions/_elx
	$(BIN) --completions fish > dist/$(DIST)/completions/elx.fish
	install -m644 LICENSE THIRD-PARTY-LICENSES.html README.md SPEC.md dist/$(DIST)/
	install -Dm644 -t dist/$(DIST)/docs/ docs/config.md docs/screenshot.png
	@# Reproducible: the same sources give the same tarball (mtimes from the last commit, no gzip
	@# timestamp), so a re-run release does not change the checksum elx-bin pins.
	tar -C dist --sort=name --owner=0 --group=0 --numeric-owner --mode=u+rwX,go+rX,go-w \
		--mtime=@$(SOURCE_DATE_EPOCH) -cf - $(DIST) | gzip -n > dist/$(DIST).tar.gz
	cd dist && b2sum $(DIST).tar.gz > $(DIST).tar.gz.b2 && sha256sum $(DIST).tar.gz > $(DIST).tar.gz.sha256

# The licenses of the crates compiled into the binary (needs cargo-about); regenerate on release.
licenses:
	cargo about generate --locked about.hbs -o THIRD-PARTY-LICENSES.html
