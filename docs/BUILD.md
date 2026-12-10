# Build

You need Rust with the `x86_64-pc-windows-msvc` target. `Cargo.toml` takes VIper (with the menu
changes this mod needs) from GitHub, pinned by commit, so nothing else is needed:

```sh
rustup target add x86_64-pc-windows-msvc
cargo build --release --locked
```

The result is `target/x86_64-pc-windows-msvc/release/viper_appearance_menu.dll`. It goes to the game's `mods` folder together with `viper_appearance_menu.ui.html`.

The store builds every release on GitHub Actions (`.github/`, from the VIper template; don't edit it or `CODEOWNERS`). To release, bump `version` in `Cargo.toml`, add a `## v<version>` section to `CHANGELOG.md` and merge to `main` through a pull request. See [docs/mod-repos.md](https://github.com/viper-community/viper/blob/main/docs/mod-repos.md).

`framework/viper-0.2.7.patch` is the menu change as it was first written against VIper 0.2.7; VIper has it since.

## The wardrobe screen

`src/screen.gfx` is already built. To build it again you need Haxe 4 and Python 3. Run `screen/build.sh`.

## What is where

| Folder | What it has |
| --- | --- |
| `src` | The mod |
| `src/npc_cache.bin` | The built-in list of NPC clothes and body parts |
| `src/kinds.rs`, `npcs.rs`, `words.rs` | Tables of names |
| `screen` | The wardrobe screen |
| `viper_appearance_menu.ui.html` | The page in the launcher |
| `framework` | Changes to VIper, as a patch |
