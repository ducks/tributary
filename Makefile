.PHONY: help build run demo fmt lint test integration ci release clean pty
help:
	@echo "build run demo fmt lint test pty integration (private Berth) ci release clean"
build:
	cargo build --locked
run:
	cargo run --locked
demo:
	cargo run --locked -- --demo
fmt:
	cargo fmt --all
lint:
	cargo clippy --locked --all-targets -- -D warnings
test:
	cargo test --locked
pty integration: export PYTHONPATH := $(CURDIR)/target/py:$(PYTHONPATH)
integration: export PATH := $(CURDIR)/target/lab/bin:$(PATH)
pty: build
	python3 tests/terminal.py
	python3 tests/fake.py
	python3 tests/crash.py
integration: build
	python3 tests/lab.py
ci: lint test pty
	cargo fmt --all -- --check
release:
	cargo build --locked --release
	mkdir -p dist
	cp target/release/tributary dist/
	cd dist && sha256sum tributary > SHA256SUMS
clean:
	cargo clean
	rm -rf dist
