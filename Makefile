.PHONY: help build run demo fmt lint test probe-lab package recovery dm-rejoin integration ci release clean pty
help:
	@echo "build run demo fmt lint test pty probe-lab package recovery dm-rejoin integration (private Berth) ci native-check native-lab native-probe native-bench native-faults reactions lighthouse release clean site-build site-preview site-test"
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
pty integration recovery dm-rejoin probe-lab: export PYTHONPATH := $(CURDIR)/target/py:$(PYTHONPATH)
integration recovery dm-rejoin probe-lab: export PATH := $(CURDIR)/target/lab/bin:$(PATH)
pty: build
	python3 tests/terminal.py
	python3 tests/native_offline.py disabled
	python3 tests/repaint.py
	python3 tests/distribution.py
	python3 tests/fake.py
	python3 tests/privacy.py
	python3 tests/crash.py
probe-lab: build
	python3 tests/lab.py --probe-only
recovery: build
	python3 tests/lab.py --recovery
dm-rejoin: build
	python3 tests/lab.py --dm-rejoin
integration: build
	python3 tests/lab.py
ci: lint test pty lighthouse
	cargo fmt --all -- --check
release:
	cargo build --locked --release
	mkdir -p dist
	cp target/release/tributary dist/
	cd dist && sha256sum tributary > SHA256SUMS
clean:
	cargo clean
	rm -rf dist

package:
	mkdir -p target
	python3 scripts/package.py

.PHONY: site-build site-preview site-test
site-build:
	mkdir -p dist/site/assets
	cp site/index.html site/CNAME dist/site/
	cp -R site/shortcuts site/get-started site/docs site/privacy dist/site/
	cp site/assets/favicon.svg site/assets/site.css site/assets/site.js site/assets/copy.js site/assets/theme.js dist/site/assets/
site-preview: site-build
	python3 -m http.server 8174 --bind 127.0.0.1 --directory dist/site
site-test: site-build
	python3 tests/site.py

.PHONY: native-check native-build native-lab native-probe native-bench native-faults reactions lighthouse
lighthouse:
	python3 tests/lighthouse.py

native-check: export PYTHONPATH := $(CURDIR)/target/py:$(PYTHONPATH)
native-check: lighthouse
	cargo clippy --locked --features native --all-targets -- -D warnings
	cargo test --locked --features native
	cargo build --locked --features native
	python3 tests/native_offline.py enabled
	python3 tests/fake.py
	python3 tests/privacy.py

native-build:
	cargo build --release --locked --features native
	mkdir -p target/m3
	cp target/release/tributary target/m3/native

native-lab native-probe native-bench native-faults reactions: export PATH := $(CURDIR)/target/lab/bin:$(PATH)
native-lab native-probe native-bench native-faults reactions: export PYTHONPATH := $(CURDIR)/target/py:$(PYTHONPATH)
native-lab native-probe native-bench native-faults reactions: build native-build
	python3 tests/lab.py --$(if $(filter native-lab,$@),native-smoke,$@)
