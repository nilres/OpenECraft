# Building, running and packaging

Commands beyond the three checks of `AGENTS.md`: the programs, the web pages, the benchmarks,
the installers, the Docker images, CI and releases.

- **GitHub Actions CI is off** ([D-H3](../roadmap/decisions.md#d-h3)): the checks of `AGENTS.md` are run locally. What this
  page says CI, its job `bench` or `bench.yml` runs describes the workflows as written; run the benchmarks by hand.
- Test profile: `cargo test` builds the workspace crates with `opt-level = 1` (`[profile.test]`
  of the root `Cargo.toml`, debug assertions kept), `cargo build` / `cargo run` with 0: a
  test run after a debug build compiles the workspace crates once more
- Patched crates (`vendor/`, each with its `PATCHED.md`) are no members of the workspace, so the three checks
  do not run their tests. **After every change under `vendor/snow`** (the encryption of shared folders) run
  `cargo test --manifest-path vendor/snow/Cargo.toml` too: only its `tests/zeroize.rs` checks that keys are overwritten
- Dependencies in debug and test builds: `opt-level = 2`, except `cadmpeg-ir`, `cadmpeg-codec-iges`,
  `cadmpeg-codec-step`, `monstertruck-io` and `acadrust` (STEP, IGES and DWG) with 0
  (`[profile.dev.package.…]` of the root `Cargo.toml`); reading such a file is slower in a debug
  build, the release profiles do not change
- One program after the workspace: Cargo resolves the features of the dependencies for the packages it
  builds, so `cargo build -p openecraft` after a build of the workspace compiles again what differs, with
  everything above it. `openecraft/Cargo.toml` names the features that made the most of it, for
  the editor only; the command line still compiles most of its dependencies again. A conventions test
  compares the features of the crates named there and of no others, and does not notice a named feature
  that only the editor still turns on
- Measured for the two points above (2026-12-26, Linux, 4 cores, Rust 1.100.1, `--locked`, nothing else
  running, one run each). Cold `cargo build --workspace --all-targets`: 24 min before, 19 min with both.
  `cargo build -p openecraft` straight after that build: 12 min 44 s before, 4 min 42 s with the features
  named except `parallel` of `cc`; 3 min 3 s with it, in a second run (cold build 20 min 35 s) with other work
  on the machine. Packages it compiles again: 182 before, 77 without `parallel`, 47 with it (30 of the workspace: tests turn on
  features of `openecraft-core` and others; 17 external), 22 after a build without `--all-targets`
- Patched crates (`vendor/`, each with its `PATCHED.md`) are no members of the workspace, so the three checks
  do not run their tests. **After every change under `vendor/snow`** (the encryption of shared folders) run
  `cargo test --manifest-path vendor/snow/Cargo.toml` too: only its `tests/zeroize.rs` checks that keys are overwritten
- Speed budgets: `cargo bench -p openecraft-analysis --bench speed` measures open, edit + analysis
  refresh, drawing and switching a page and the full checks on the generated 500-page project and exits
  with an error over a limit (`-- 2000`, `-- 5000` or `-- all` for the larger ones, minutes and several
  GB of memory); CI's job `bench` runs the 500-page one, `bench.yml` the 2,000- and 5,000-page ones
  nightly and on the label `bench-5000` (`docs/architecture.md`, "Benchmarks")
- Frame budgets: `cargo bench -p openecraft-canvas --bench frame` measures a frame of the page editor
  (`Editor::ui` and egui's tessellation; pan, zoom, drag and two scales) on a page of the 1,000-page
  project and exits with an error over a limit (`-- 5000`, `-- big`: the page of 100,000 entities,
  `-- all`); CI's job `bench` runs the 1,000-page one, `bench.yml` all three nightly
- 3D view budgets: `cargo bench -p openecraft-canvas --bench view3d` measures the 3D view of the panel
  layout of 500 pages (scene build, orbit, picking, clicks) and exits with an error over a limit
  (`-- 2000`: of another number of pages, only reported); CI's job `bench` runs the 500 pages
- `cargo bench -p openecraft-analysis --bench reads` measures what the declared reads of the checks and reports
  cost and save on the 2,000-page project (first run, and again after an edit of what they do not read); no limits
- `cargo bench -p openecraft-core --bench storage -- 500 2000 5000` measures the project files on disk
  (today's split format, the line format, kind blocks) saved, opened and committed to git, without limits,
  over an hour at all three sizes; `-- journal 500 2000 5000` only the fold and the save of a project folder (a few minutes),
  with an error over a limit; not run by CI (`docs/architecture/storage.md`)
- Desktop: `cargo run --release -p openecraft`
- Parts server: `cargo run -p openecraft-parts-server -- --token <secret>` (http://127.0.0.1:8090)
- Project server: `cargo run -p openecraft-project-server -- --token <secret>` (http://127.0.0.1:8091;
  `--web` serves its web page: projects read only, administration)
- Both servers also take `--config <file.toml>` with the settings of their options
  (`parts-server/parts-server.example.toml`, `project-server/project-server.example.toml`);
  a new option gets a key in the server's `settings.rs` `File` too
- Parts manager: `cargo run -p openecraft-parts-manager`; web: `cd parts-manager && trunk serve` (http://127.0.0.1:8082)
- Command line / MCP server: `cargo run -p openecraft-cli -- help`, `cargo run -p openecraft-cli -- mcp`
- Web: `cd openecraft && trunk serve` (dev server on http://127.0.0.1:8080), `cd openecraft && trunk build --release`
  (a release build of a page – editor, parts manager, website – uses the cargo profile
  `web`, optimised for size: `data-cargo-profile-release` in its `index.html`; the
  desktop builds keep `release`, optimised for speed; a debug build of a page uses `web-dev`, as without
  optimisation the editor has more functions than wasm-bindgen reads)
- Website: `cd website && trunk serve --release` (http://127.0.0.1:8084), `cd website && trunk build --release`
  (`docs/website.md`); `cargo run -p openecraft-website` shows its demos in a window
- Windows installer: `powershell -ExecutionPolicy Bypass -File installer/windows/build.ps1`
  (Inno Setup 6, script `installer/windows/openecraft.iss`, output `target/installer/`);
  installer texts are in all four languages too (`[CustomMessages]`)
- Linux packages: `bash installer/linux/build.sh [tar.gz] [deb] [rpm] [appimage] [flatpak] [snap]`
  (desktop entries, MIME types and AppStream metainfo in `installer/linux/`, translated
  into all four languages; a new version needs a `<release>` in the metainfo)
- macOS disk image: `bash installer/macos/build.sh` (universal app bundles, output
  `target/installer/`)
- MCP bundle and registry entry: `python installer/mcp/build.py bundle` (the MCP
  server of the build machine as `target/installer/OpenECraft-MCP-<version>-<platform>.mcpb`,
  manifest `installer/mcp/manifest.json`); a published release enters its bundles in
  the official MCP Registry (`installer/mcp/server.json`, `.github/workflows/mcp-registry.yml`,
  `docs/releasing.md`); `.github/workflows/mcp-bundles.yml` builds the three bundles
  alone, started by hand
- Docker images of the servers and the web editor: `docker build -f
  installer/docker/Dockerfile --target parts-server|project-server|editor-web|website .`
  (the servers' settings in `installer/docker/*.toml`, the nginx sites of the editor and
  the website in `installer/docker/editor-web.conf` and `website.conf`; CI pushes them
  to ghcr.io on master and for release tags; `.github/workflows/docker-parts-server.yml`,
  `docker-project-server.yml`, `docker-web.yml` and `docker-website.yml` rebuild one
  image alone, started by hand: they only name their image and call `docker-image.yml`,
  and every image has a check script `installer/docker/check-*.sh` that CI runs too)
- The installer scripts and `trunk build --release` need cargo-about for the third-party
  licenses (`cargo install cargo-about@0.9.3 --locked --features cli`, configuration
  `installer/about.toml`); the installer scripts take the version from
  `[workspace.package]` of the root `Cargo.toml`, which every crate inherits
  (`version.workspace = true`)
- CI (`.github/workflows/ci.yml`) compiles the programs once per platform and the web
  pages once; the packages and the images take those builds (`OPENECRAFT_BIN_DIR` of
  the installer scripts) while the tests run beside them (`docs/releasing.md#jobs`)
- Releases: a tag `v<version>` builds a draft GitHub release (`docs/releasing.md`);
  user-visible changes reach `CHANGELOG.md` through `changelog.d` fragments (`AGENTS.md`, "Commits")
- The web target needs `rustup target add wasm32-unknown-unknown` and `cargo install trunk --locked`.
- **eframe features:** default features are disabled in both app manifests; when changing
  the feature list keep `clipboard` (desktop copy/paste), `persistence`,
  `default_fonts` and `glow`.
