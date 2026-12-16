# Contributing

OpenBoard for a team is kept small on purpose: a board for a small team, in one container, with no
accounts and nothing sent outside your network. Changes that keep it lean are the easiest to take.

## Before you start

- **Bugs:** open an issue with what you did, what you expected, and what happened. A screenshot
  helps for anything you see.
- **Features:** open an issue first, so we can agree it fits before you write it.
- **Small fixes** (typos, wording, a broken link) can go straight to a pull request.

## Making a change

1. Rules and data changes go in the Rust core (`core/`), each with a test: `cd core && cargo test`.
2. A new stored field needs a migration appended to `MIGRATIONS` in `core/src/db.rs`, so existing
   data keeps loading.
3. Server: `cd server && cargo test`. A new store method is admin-only until it's added to
   `server/src/access.rs`.
4. Web: `cd web && cargo test`, then look at the page in light and dark. Anything people can see
   updates its page in `docs/web/`.

The second half of `AGENTS.md` (Working on OpenBoard's code) is the map of the code and its rules;
it's written for AI agents, and it's just as useful for people.

Tests use their own data; they never touch a real board.

## Pull requests

- One thing per pull request.
- If it changes anything you can see, attach screenshots of before and after, in light and dark.
- `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` (for `web/`, with
  `--target wasm32-unknown-unknown`) and `cargo test` pass in `core/`, `server/` and `web/`.

By contributing you agree that your work is released under the [MIT license](LICENSE).
