# Contributing to libeq with a coding agent

This is what a pull request needs before we merge it. It is written for coding agents
and holds for people too. Read all of it before you write code.

In short: read what the game's files hold, refuse what can't be read with an error, and
never let a damaged file crash or exhaust the program that opens it.

## Before you start

- This began as [cjab/libeq](https://github.com/cjab/libeq) and is now a project of its
  own. Open your pull request against `main` of `eq-p99-tools/libeq`: GitHub and `gh` may
  offer the original repository first.
- Look through the open pull requests for the same work. You need no issue: open a pull
  request.

## Set up

You need a current stable Rust with Clippy and rustfmt, and nothing else. We use 1.99.0.
The tests need no game files.

```console
cargo test --workspace
```

Do not pass `--all-features`. The `gamedata` feature needs game files that are not in the
repository.

## Where a change goes

| Change | Place |
| --- | --- |
| `.s3d` and other PFS archives: directory, blocks, sizes, writing | `crates/libeq_pfs`, with the format in its [FORMAT.md](crates/libeq_pfs/FORMAT.md) |
| The records of a `.wld` file | `crates/libeq_wld/src/parser`, one file for each fragment |
| The view of meshes, materials and models over those records | `crates/libeq_wld/src/lib.rs` |
| The files inside an `.eqg` archive: zones, models, terrain, water, baked light | `crates/libeq_eqg/src`, one module for each format, listed in its [README](crates/libeq_eqg/README.md) |
| Command line tools | `tools/s3d`, `tools/wld-cli` |

No rendering, no game rules and no paths of an installation belong here. Those are for the
program that uses the library.

## How the library must behave

1. **No input may panic, hang or run out of memory.** Every count, size, offset and
   reference in a file is untrusted. Take bytes through the parser, never by slicing at a
   number the file gave. Put a fixed limit on what you reserve before the bytes are read.
2. **Read lists through `parser/counted.rs`,** not through nom's own `count`. It limits
   the first reservation and refuses a list of too many items that take no bytes. A short
   list of such items is valid.
3. **A failure is an error with a cause.** Return `WldError`, `WldDocError` or the archive
   crate's `Error`. Don't print, and don't return a guess or an empty result in place of an
   error. A view function that can fail gives a `Result`, as `try_materials` does.
4. **Files that read today read the same tomorrow.** Keep unknown fields and flags, and
   write a record back with the bytes it was read from.
5. **Say what a claim about the format rests on**, in the pull request and at the code: which
   kind of file shows it, a published format description, or how the original client reads
   it. Write "inferred" where you inferred it.
6. **One general rule in one place.** If several fragments share a fault, correct what they
   share. Don't add the same check to each.

## Code

- Follow the module you are in, and look for an existing helper before you write one.
- Public items have documentation, with `# Errors` or `# Panics` where it applies.
- A changed public function, type or error breaks the programs that use the library. Add
  beside the old one if you can, and otherwise say in the pull request what they must change.
- A comment says what the rule is and what it rests on. It does not tell the history of the
  change.

## Tests

- **Prove each test.** Break the rule, see the test fail for the right reason, then restore
  it. A bug fix needs a test that fails with the old behaviour.
- Build the test data in the test: a small archive from `PfsWriter`, a few bytes for a
  fragment. No game file and no part of one goes into the repository.
- Test a fragment by reading it, writing it back and comparing the bytes. Add the file cut
  short, a count that is too large and a reference that points nowhere.
- `no_cut_or_changed_byte_panics_the_parser_or_the_view` and
  `no_fragment_reader_panics_on_bytes_that_are_not_a_fragment` try the readers on damaged
  data. If your change adds a kind of record or a view, see that they reach it.
- Do not weaken, delete or ignore a test to get a pass.

If you own the game, also read all of its archives with your change and with `main`, and
compare. Say in the pull request how many files you read and what differed, or that you did
not do it.

## Checks to run

```console
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo clippy -p libeq_wld --all-targets --features serde -- -D warnings
cargo test --workspace
```

The automatic checks run the first two and the tests on Linux and build on Linux, macOS and
Windows. On a first pull request they wait for a maintainer, so run them yourself.

## The pull request

Make one topic complete, with its tests and documents. Leave out unrelated clean-ups,
formatting, dependency updates and version numbers. Keep it a draft until the checks pass.

The title says what changes, as in "Return errors from the WLD load instead of panicking".
The description is short and in plain words:

1. **What was wrong**, and the cause.
2. **What changes**, and what stays the same for files that load today.
3. **Evidence** for how the format works, and what is inferred.
4. **Compatibility**: what a program that uses the library must change, if anything.
5. **Tests and checks**: what is new, what you ran, on which system, with the result.
6. **Not checked**, such as real files or Windows.

Only write what you did. "Not run" is a fine answer. A maintainer merges with a merge commit,
because other programs pin commits of this repository: don't rewrite commits that somebody
may already pin.

## Never commit or post

- Files, art, maps or extracted data of the game.
- Code copied from any other project, whatever its license, or decompiled code. Read how it
  behaves, then write your own. Using a project as a dependency is fine.
- Your own machine's paths, account or character names, or links to agent sessions and chats,
  also in commit messages.
