# repopack

**repopack turns a local repository into a Markdown or XML context pack that is guaranteed to fit one hard `cl100k_base` token budget: it keeps complete high-priority files and accounts for every omitted path.**

- **Hard budget, no late warning.** The complete delivered document — tree, paths, tags, escapes, fences, numbers, newlines, and omission details — is counted before delivery. It never prints first and warns afterward, never truncates a file, and never splits output into volumes.
- **Deterministic priority.** Explicit entries come first, followed by auto-detected entry points, manifests, source code, tests/examples, other text, and generated/vendor files. Ties use directory distance, original bytes, and raw path bytes.
- **Complete accounting.** Every file outside the output is reported as `too_large`, `binary`, or `budget` on stderr, even when the Markdown/XML body shows only the first few omission details.
- **Offline single binary.** `cl100k_base` is embedded; the program reads local files only, calls no subprocesses, uses no network or telemetry, and needs no Git repository.
- **Comparison.** Unlike whole-repository dumpers that only count source text, emit first and fail later, or leave overflow handling to the user, repopack enforces one limit on the whole artifact and gives a path-by-path reconciliation report.

repopack is an independent Rust implementation of the repository-packing idea popularized by [Repomix](https://github.com/yamadashy/repomix); its defining difference is that the token budget is a hard, whole-document guarantee verified before delivery, not an estimate reported afterwards.

## 中文简介

repopack 用 Rust 编写，把本地代码仓库打包成一份 Markdown 或 XML 上下文文件，方便喂给大模型。它最核心的约束是：**整份文档**（目录树、文件正文、标签、转义、省略清单全部计入）必须严守一个 `cl100k_base` token 硬预算——装不下的文件整份省略并逐个在 stderr 报告中对账，绝不截断文件、绝不先输出再警告。优先级顺序确定（显式入口 → 自动入口 → 清单文件 → 源码 → 测试/示例 → 其他文本 → 生成/厂商文件），同样的输入永远得到同样的输出。单二进制、离线运行、不调用子进程、不需要 Git 仓库。它是 Repomix 类工具的独立 Rust 替代实现，差异在于把预算当成交付前的硬校验。

## Install and quick start

From a checkout, one command installs the binary:

```sh
cargo install --path . --locked
```

Run with a hard 32,000-token budget and an explicit entry point. Keep output and report outside the scanned root so shell redirection cannot create an input file:

```sh
repopack . --budget 32k --entry src/main.rs -o ../context.md 2> ../repopack.tsv
```

The budget is enforced, not advisory. If an explicit entry such as `src/large.rs` does not fit, it is omitted as `budget` rather than truncated; later candidates are still tried and smaller files can be kept:

```sh
repopack . --budget 32k --entry src/large.rs -o ../context-large.md 2> ../repopack-large.tsv
awk -F '\t' '$1=="kept"{print $1, $2} $1=="omitted"{print $1, $2, $3}' ../repopack-large.tsv
```

Illustrative selected fields when `src/large.rs` is too big and `src/small.rs` fits:

```text
kept src/small.rs
omitted src/large.rs budget
```

## Installation

Release archives contain only the binary. Checksums for all archives are published in the release's `SHA256SUMS` file. Prebuilt archives are provided for Linux x86_64 and macOS Apple Silicon; on other platforms, build from source below.

### Linux x86_64

Download the `repopack-<version>-x86_64-unknown-linux-gnu.tar.gz` archive and the release's `SHA256SUMS` file into the same directory, then verify and extract:

```sh
grep repopack-<version>-x86_64-unknown-linux-gnu.tar.gz SHA256SUMS | sha256sum -c -
tar -xzf repopack-<version>-x86_64-unknown-linux-gnu.tar.gz
install -m 0755 repopack ~/.local/bin/
```

### macOS Apple Silicon

Download the `repopack-<version>-aarch64-apple-darwin.tar.gz` archive and the release's `SHA256SUMS` file into the same directory, then verify and extract:

```sh
grep repopack-<version>-aarch64-apple-darwin.tar.gz SHA256SUMS | shasum -a 256 -c -
tar -xzf repopack-<version>-aarch64-apple-darwin.tar.gz
install -m 0755 repopack /usr/local/bin/
```

### Build from source

Rust stable is required. No Git, Node, Python, external tokenizer, or user cache is needed at runtime.

```sh
cargo build --release --locked
./target/release/repopack --version
```

On Windows the binary is `target\release\repopack.exe`.

## Command line

```text
repopack [ROOT] --budget N[k] [--entry PATH]... [--format markdown|xml] [--max-file-bytes N] [--output FILE]
```

| Argument | Default | Rules |
|---|---|---|
| `ROOT` | `.` | Zero or one existing local directory, absolute paths allowed. Git initialization is not required. |
| `-b`, `--budget N[k]` | required | ASCII decimal positive integer with one optional `k` or `K`, multiplied by 1000. Allowed expanded range: `1..=2147483647`. No signs, whitespace, decimals, separators, or overflow. |
| `-e`, `--entry PATH` | none | Repeatable relative path to a regular file under `ROOT`. Tried first in first-specified order. No globs or directory expansion. Duplicates after path normalization keep only the first occurrence. |
| `-f`, `--format FORMAT` | `markdown` | Accepts only lowercase `markdown` or `xml`. |
| `--max-file-bytes N` | `1048576` | Decimal byte limit in `1..=16777216`, with no unit. Metadata size above this is `too_large`. |
| `-o`, `--output FILE` | `-` | `-` writes to stdout. Other paths are relative to the process working directory or absolute. The parent directory must exist, and only a new file is created; an existing target is an error. |
| `-h`, `--help` | off | Prints English help to stdout and exits 0. |
| `-V`, `--version` | off | Prints `repopack <Cargo package version>` and LF to stdout. |

Rules:

- `32k` and `32K` both mean `32000`; `64k` is `64000`; `128k` is `128000`.
- `--help` and `--version` may run alone. Other than repeatable `--entry`, switches must not repeat.
- There are no config files, environment overrides, or implicit unlimited budget.
- `--` ends option parsing.
- Output format comes only from `--format`; the output filename extension has no effect.
- All diagnostics go to stderr without color.

## Exit codes

| Code | Meaning |
|---|---|
| `0` | Help, version, or successful generation. Omitting any number of files is still success, including an empty repository or when every file is filtered or does not fit. |
| `2` | CLI parsing failure, malformed entry, missing entry, ignored entry, or entry is not a regular file. The parameter/entry and reason are reported. |
| `3` | Invalid `ROOT`, traversal or read failure, ignore-rule parse failure, path that cannot be represented losslessly, output already exists, or output write failure. Related path and reason are reported. |
| `4` | Even the minimal document exceeds the budget. Stderr contains `budget=<B> required=<T>`, where `T` is the measured cost of the initial skeleton. |
| `5` | Tokenizer initialization/counting failure or internal consistency check failure. The program does not fall back to a character estimate and does not deliver body text. |

Writes to stdout can be partially emitted before an interrupted write is detected; such a failure returns 3. When `-o FILE` succeeds, stdout is empty. An output file is exclusively created only after selection and final verification; a failed write removes the newly created partial file and never damages a pre-existing file.

## What gets scanned

`ROOT` is resolved as a real directory and traversed recursively. The universe `U` contains every ordinary file in the scan boundary, once per relative path; hard links count as separate paths. Symlinks, Windows junctions, other reparse points, devices, sockets, and pipes are skipped or not read. Any file or directory component named `.git` is always excluded. A file whose length changes during reading causes exit 3.

Traversal uses `ignore::WalkBuilder` with:

- `git_ignore` enabled;
- `require_git`, `parents`, `git_global`, `git_exclude`, `ignore`, `hidden`, and `follow_links` disabled;
- `.gitignore` rules honored at the root and nested directories, including directory rules, negation, nested overrides, case-sensitive matching, and no descent into excluded directories;
- rules also applied to tracked files;
- no extra built-in exclusion list, so ordinary dotfiles and `.gitignore` files themselves can be selected.

An explicit entry must belong to `U`; it cannot bypass ignore rules. Paths are compared using raw components without Unicode normalization or case folding. Entry parsing ignores `.` and repeated separators, rejects empty paths, trailing separators, absolute paths, drive prefixes, UNC prefixes, and any `..` component. On Windows both `/` and `\` are separators; on Unix a backslash is an ordinary filename character. Normalized duplicate entries keep only the first occurrence.

### Content classification

For every file in `U`, classification stops at the first match, recording original byte count `S`:

1. `S > --max-file-bytes` → `too_large` (size comes from metadata; over-limit files are not fully read).
2. Any NUL byte, or the whole file is not valid UTF-8 → `binary`.
3. Any XML 1.0-invalid character: U+0000–U+001F except TAB, LF, CR, or U+FFFE/U+FFFF → `binary` in both formats.
4. Otherwise the file is qualifying text, including an empty file.

A file extension never decides binary status. For qualifying text, at most one leading UTF-8 BOM is removed; CRLF and standalone CR become LF; a nonempty text without a final LF gets one; empty text stays empty. All other whitespace, comments, and blank lines are preserved. “Whole file” below means this normalized text.

## Priority and ranking

Only qualifying text files enter the ranking. Classification rules are checked in the table’s top-to-bottom order; the first match determines the group.

| Check order | Group | Files |
|---|---:|---|
| 1 | 0 | User explicit entries. Within this group, preserve first-specified order even if the path would otherwise be a test or generated file. |
| 2 | 1 | Automatic entries with complete relative path exactly one of `src/main.rs`, `src/lib.rs`, `main.go`, `main.py`, `app.py`, `index.js`, `index.ts`, `src/index.js`, `src/index.ts`, `src/main.js`, `src/main.ts`, `src/main.tsx`. |
| 3 | 2 | Root-level `Cargo.toml`, `package.json`, `pyproject.toml`, `go.mod`, `pom.xml`, `build.gradle`, `build.gradle.kts`, `Makefile`, `CMakeLists.txt`. |
| 4 | 6 | Any parent directory component is `vendor`, `node_modules`, `target`, `dist`, `build`, or `generated`; or filename ends with `.lock`, `.min.js`, `.min.css`, `.map`, `.generated.rs`, `.pb.go`; or filename is `package-lock.json`, `pnpm-lock.yaml`, or `go.sum`. |
| 5 | 4 | Any parent directory component is `test`, `tests`, `__tests__`, `spec`, `examples`, or `benches`; or filename starts with `test_`, contains `.test.` or `.spec.`, or, after removing the last extension, ends with `_test`. |
| 6 | 3 | Last extension is one of `rs go py js jsx ts tsx mjs cjs java kt kts c h cc cpp hpp cs swift rb php scala sh bash sql lua dart vue svelte html css scss zig ex exs`. |
| 7 | 5 | All remaining qualifying text, including READMEs, documentation, and other configuration. |

Retention order is by group number: **0 → 1 → 2 → 3 → 4 → 5 → 6**. Because generated-file detection is checked before test and source detection, `vendor/tests/x.rs` is group 6. Filename and suffix comparisons use ASCII lowercase only; path equality, directory proximity, and final ordering remain case-sensitive.

Within groups 1–6, sort ascending by:

1. **Directory distance.** Anchors are the parent directories of all qualifying explicit entries. If there are none, use the parent directories of all qualifying automatic entries; otherwise use `ROOT`. For candidate parent `D` and anchor `A`, distance is `components(D) + components(A) - 2 * common_prefix_components`; take the minimum over anchors. Root depth is 0.
2. **Original byte size `S`**, smaller first.
3. **Raw relative path UTF-8 byte order**, ascending.

For example, with the only explicit entry `src/a/main.rs`, ordinary source `src/a/z.rs` outranks `src/b/x.rs` even if larger. In the same directory with equal sizes, `a.rs` precedes `b.rs`.

## Token counting and budget selection

The tokenizer is `tiktoken-rs`’s embedded `cl100k_base()`, initialized once per process. `T(X)` is the number of tokens returned by `encode_ordinary` on the complete UTF-8 string `X`. Literal special-token text is ordinary text. There is no BOS, EOS, chat template, or message overhead. All counts use checked 64-bit arithmetic.

The counted object is the entire delivered body, including the tree, paths, tags, escaped content, fences, numbers, newlines, omission summary, and omission details. Stderr is not counted. Exact tolerance relative to this encoding is zero. Other models and chat wrappers may tokenize differently; reserve space for system prompts, questions, and replies. `ttok -m gpt-4` can independently check the delivered document.

Let `B` be the budget, `K` the ordered kept list, `N = |U| - |K|`, and `M` the number of omission details printed in the body. Selection proceeds as follows:

1. Render the initial document with empty `K`, `N = |U|`, and `M = 0`, retaining all sections and empty containers. If `T > B`, exit 4. Empty repositories use this same check.
2. Visit qualifying files in ranking order. Try adding the current file’s tree line and full file block at the end of `K`, decrementing `N` by one and keeping `M = 0`. Accept only if the entire trial document has `T <= B`; otherwise undo it, mark the file `budget`, and keep trying later files. Even a first entry that does not fit is handled the same way. There is no per-line/per-byte/per-token truncation, no stop on a large file, no backtracking replacement, no per-directory quota, and no reserved slack.
3. Sort all omitted files `O = U - K` by raw relative-path UTF-8 byte order. Keeping `K` and `N` fixed, try appending omission details from the start of `O`, incrementing `M` after each accepted line. Stop at the first detail that would make the new whole-document `T > B`. The body prints only the first `M` entries; when `N > M`, the two numbers state that `N - M` entries are not shown. The complete omission table is always written to stderr.
4. Independently recompute the token count of the final byte string. If cached fragment counts disagree with the whole-document check, discard the caches and rerun selection from step 1 using whole-document trials. Verify `T <= B`, tree/files match `K` in order and set, `K` and `O` are disjoint with union `U`, and `M <= N`. Any remaining inconsistency exits 5 without delivering an over-budget body. The report uses the recomputed count, and the body does not embed a self-referential token count.

Attempts to exceed budget never rely on character-length estimates. Implementation caching is allowed only at safe non-whitespace fragment boundaries; final validation always uses the complete candidate document.

## Output formats

Both formats are UTF-8 without BOM, use LF only, and end with a final LF. Paths shown in output use display encoding `P` described below.

### Markdown

Given `src/main.rs`, a 4-byte binary `asset.bin` containing NUL, and 2,000,000-byte `large.txt`, the body is:

````markdown
# repopack
## Tree
- `src/main.rs`
## Files
### `src/main.rs`
```
fn main() { println!("a < b & c"); }
```
## Omitted (total=2 shown=2)
- `asset.bin` binary 4
- `large.txt` too_large 2000000
````

The tree is a compact index: one line per kept relative path, with `/` expressing hierarchy and no empty directories, duplicate parent lines, or unkept paths. It is in the same order as Files. Each file has a level-three heading and an unlabelled backtick fence. Fence length is `max(3, longest consecutive backtick run in the text + 1)`, equal at start and end. Empty files have adjacent opening and closing fences. Omission lines contain path, reason, and decimal original byte count separated by single spaces. An empty section has only its heading; the omission heading always shows actual `N` and `M`.

### XML

```xml
<?xml version="1.0" encoding="UTF-8"?>
<repopack>
<tree>
<path>src/main.rs</path>
</tree>
<files>
<file path="src/main.rs">fn main() { println!("a &lt; b &amp; c"); }
</file>
</files>
<omitted total="2" shown="2">
<item path="asset.bin" reason="binary" bytes="4"/>
<item path="large.txt" reason="too_large" bytes="2000000"/>
</omitted>
</repopack>
```

No indentation is added. The `tree`, `files`, and `omitted` containers each have separate opening and closing lines even when empty. Text nodes escape `&`, `<`, and `>` once as `&amp;`, `&lt;`, and `&gt;`; double-quoted attributes additionally escape `"` as `&quot;`. CDATA is forbidden. The file text follows the opening tag immediately, and no character is inserted before the closing tag. An empty file is closed explicitly on the same line. After XML parsing, each file’s text must exactly equal its normalized input. Markdown and XML have different costs, so the same budget may select different kept sets.

## Paths and display encoding

Raw paths used for matching, sorting, and entry comparison are relative to `ROOT`, expressed as UTF-8 components joined with `/`, with no drive letter, UNC prefix, `./`, or root directory name. No Unicode normalization, case folding, or lossy replacement is performed. A path that cannot be represented losslessly causes exit 3.

For display only, replace everything except these characters with uppercase `%HH` bytes of its UTF-8 encoding:

- ASCII letters, digits, `/`, `.`, `_`, `-`;
- non-ASCII characters other than Unicode control characters, U+2028, and U+2029.

Percent itself becomes `%25`. For example, `a b/猫&狗.rs` displays as `a%20b/猫%26狗.rs`. Sorting and entry matching always use the undecoded raw path.

## Complete stderr report

On every successful run, write UTF-8 TSV to stderr. Fields are separated by one TAB and lines by one LF; there is no header, progress bar, color, or other log:

```text
summary	cl100k_base	<B>	<T>	<|U|>	<|K|>	<N>	<M>
kept	<P>	<S>
omitted	<P>	<reason>	<S>
```

- The `summary` line appears exactly once, with plain decimal digits (no units or leading zeros).
- Then one `kept` line per file in `K` order, followed by one `omitted` line per file in `O` order.
- No lines are written for an empty section.
- Reasons are exactly `too_large`, `binary`, or `budget`.
- Even when `M` is zero, the full `N`-entry omission table is written. The body’s shown entries are exactly the first `M` entries of this full table.
- Use the report only when exit code is 0.

Save the complete report and output outside `ROOT`:

```sh
mkdir -p ../repopack-out
repopack . --budget 32k --entry src/main.rs -o ../repopack-out/context.md 2> ../repopack-out/report.tsv
```

When writing the body to stdout:

```sh
repopack . --budget 32k --entry src/main.rs > ../repopack-out/context.md 2> ../repopack-out/report.tsv
```

Shell redirection creates the target before the program starts. If either redirection path is inside `ROOT`, that pre-created file can participate in scanning. Keep redirection targets outside the scanned tree. `-o` itself creates its file only after final verification, but the same outside-tree rule is recommended.

## Sensitive files

repopack v1 is not a secret scanner. It applies ignore rules only, so any unignored file — including `.env`, credential files, private keys, and tokens — can be selected and embedded. Add sensitive paths to `.gitignore` before running, and review the complete stderr report and output before sharing.

## Scope and limitations

v1 intentionally does not provide semantic retrieval, vector databases, MCP, LLM API calls, a GUI, remote fetching, Git-history ranking, dependency graph analysis, source compression, summaries, snippet extraction, multi-volume output, or tokenizer switching. It also does not detect secrets.

## Development and tests

```sh
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo build --release --locked
```

The release workflow is `.github/workflows/release.yml`. Pushing a `v*` tag or a `release/**` branch builds on Ubuntu x86_64 and macOS Apple Silicon, packages each binary as a `.tar.gz` archive, writes a combined `SHA256SUMS`, and creates a GitHub Release named after the Cargo package version once both platform builds succeed. Manual dispatch uploads workflow artifacts only.

## Benchmark

Performance is environment-dependent. The reference comparison is npm `repomix@1.19.0` on Linux x86_64 with 4 available CPU cores, 16 GiB RAM, a local SSD, and the same warm/cold cache conditions, using 5,000 files built from ripgrep 14.1.1 (about 88 MiB). The engineering targets are at least 3× wall-clock speedup for the full 5,000-file case and a stretch goal of 8×. Only compare the full case with repomix; the 32k case is a different workload.

Reproduction:

```sh
D=/tmp/repopack-bench
BIN=/absolute/path/to/target/release/repopack
git -c core.autocrlf=false clone --depth 1 --branch 14.1.1 https://github.com/BurntSushi/ripgrep.git "$D/rg"
npm install --prefix "$D/base" --no-audit --no-fund repomix@1.19.0
mkdir "$D/large"
seq 1 5000 | xargs -I NUM sh -c 'cat "$1/rg/crates/core/main.rs" >"$1/large/NUM.rs" && echo "// NUM" >>"$1/large/NUM.rs"' sh "$D"

export BIN D
export MIX="$D/base/node_modules/.bin/repomix"
"$MIX" --version
hyperfine --warmup 2 --runs 7 --export-json "$D/timing.json" \
  '"$MIX" "$D/large" --style markdown --no-security-check --no-git-sort-by-changes --token-count-encoding cl100k_base --quiet -o "$D/mix.md"' \
  '"$BIN" "$D/large" -b 200000000 >"$D/full.md" 2>"$D/full.tsv"' \
  '"$BIN" "$D/large" -b 32k >"$D/small.md" 2>"$D/small.tsv"'

head -n 1 "$D/full.tsv" "$D/small.tsv"
```

Validate token counts independently, for example:

```sh
ttok -m gpt-4 < "$D/full.md"
ttok -m gpt-4 < "$D/small.md"
```

A valid benchmark report must record hardware, OS, tool versions, commit, input bytes, raw timings, medians, file counts, output token counts, and the full-case speedup. No benchmark measurement is committed in this source tree; do not report a speedup without recording the run produced by the commands above.
