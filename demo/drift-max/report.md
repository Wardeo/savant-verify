# Savant Verify

**Verdicts:** 8 verified, 5 contradicted, 4 not run, 4 downgraded

**Status:** COMPLETE

## CONTRADICTED

### [C1] README: `rg -uuu` disables all automatic filtering

**Verdict:** CONTRADICTED

**Source:** `F1:126-127`

Quote:

```
Automatic filtering can be
disabled with `rg -uuu`.
```

- check: OK

**Evidence 1:** `F30:7135-7138`

Quote:

```
A single \flag{unrestricted} flag is equivalent to \flag{no-ignore}. Two
\flag{unrestricted} flags is equivalent to \flag{no-ignore} \flag{hidden}.
Three \flag{unrestricted} flags is equivalent to \flag{no-ignore} \flag{hidden}
\flag{binary}.
```

- check: OK

**Evidence 2:** `F30:7140-7143`

Quote:

```
The only filtering ripgrep still does when \fB-uuu\fP is given is to skip
symbolic links and to avoid printing matches from binary files.
```

- check: OK

**Explanation:** `-uuu` maps to `--binary` (`SearchAndSuppress`), not `--text`; symlinks are still skipped and binary matches are still suppressed, so it does not disable all automatic filtering.

### [C2] GUIDE: `-w` behaves like `\b(?:pattern)\b`

**Verdict:** CONTRADICTED

**Source:** `F2:1005-1007`

Quote:

```
cause ripgrep to behave as if `pattern` were actually `\b(?:pattern)\b`.
```

- check: OK

**Evidence 1:** `F30:7438-7440`

Quote:

```
When enabled, ripgrep will only show matches surrounded by word boundaries.
This is equivalent to surrounding every pattern with \fB\\b{start-half}\fP
and \fB\\b{end-half}\fP.
```

- check: OK

**Explanation:** The code documents half word-boundary wrapping (`\b{start-half}`/`\b{end-half}`), which differs from full `\b(?:pattern)\b`.

### [C3] GUIDE: `rg foo` is equivalent to `rg foo ./`

**Verdict:** CONTRADICTED

**Source:** `F2:153-155`

Quote:

```
`rg foo` is equivalent to `rg foo ./`.
```

- check: OK

**Evidence 1:** `F35:1104-1107`

Quote:

```
let is_readable_stdin = grep::cli::is_readable_stdin();
        let use_cwd = !is_readable_stdin
            || state.stdin_consumed
            || !matches!(low.mode, Mode::Search(_));
```

- check: OK

**Evidence 2:** `F35:1117-1123`

Quote:

```
let (path, is_one_file) = if use_cwd {
            log::debug!("heuristic chose to search ./");
            (PathBuf::from("./"), false)
        } else {
            log::debug!("heuristic chose to search stdin");
            (PathBuf::from("-"), true)
        };
```

- check: OK

**Explanation:** If stdin is readable, `rg foo` searches stdin (`-`) instead of `./`, so the two commands are not generally equivalent.

### [C4] FAQ: `*.tar.gz` files are skipped

**Verdict:** CONTRADICTED

**Source:** `F3:173-174`

Quote:

```
ripgrep currently does not search archive formats, so `*.tar.gz` files, for
example, are skipped.
```

- check: OK

**Evidence 1:** `F16:517-518`

Quote:

```
add("*.gz", ARGS_GZIP, &mut cmds);
    add("*.tgz", ARGS_GZIP, &mut cmds);
```

- check: OK

**Explanation:** A `.tar.gz` path matches `*.gz`, so `-z/--search-zip` will run gzip decompression and search the decompressed bytes rather than skipping it as an archive.

### [C5] globset README: globs are executed with the `regex` crate

**Verdict:** CONTRADICTED

**Source:** `F7:79-82`

Quote:

```
This crate implements globs by converting them to regular expressions, and
executing them with the
[`regex`](https://github.com/rust-lang/regex)
crate.
```

- check: OK

**Evidence 1:** `F46:4-4`

Quote:

```
use regex_automata::meta::Regex;
```

- check: OK

**Explanation:** The implementation imports `regex_automata::meta::Regex`, not the `regex` crate.

## NOT RUN

### [C8] GUIDE: config file arguments are prepended to CLI arguments

**Verdict:** NOT_RUN (downgraded from VERIFIED)

**Downgrade reasons:**

- evidence citation 1: quote not found in F38 lines 100..101
- evidence citation 1: hint: the exact quote does appear in F38 at line 102 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F2:610-612`

Quote:

```
This works because ripgrep's configuration file is *prepended* to the
explicit arguments you give it on the command line. Since flags given later
override flags given earlier, everything works as expected.
```

- check: OK

**Evidence 1:** `F38:100-101`

Quote:

```
let mut final_args = config_args;
    final_args.extend(std::env::args_os().skip(1));
```

- check: FAILED
  - quote not found in F38 lines 100..101
  - hint: the exact quote does appear in F38 at line 102 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Explanation:** The parser appends the CLI arguments after the config-file arguments.

### [C9] GUIDE: `--no-config` always prevents config-file reading

**Verdict:** NOT_RUN (downgraded from VERIFIED)

**Downgrade reasons:**

- evidence citation 1: quote not found in F38 lines 88..90
- evidence citation 1: hint: the exact quote does appear in F38 at line 88 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F2:621-625`

Quote:

```
Finally, if you want to make absolutely sure that ripgrep *isn't* reading a
configuration file, then you can pass the `--no-config` flag, which will always
prevent ripgrep from reading extraneous configuration from the environment,
regardless of what other methods of configuration are added to ripgrep in the
future.
```

- check: OK

**Evidence 1:** `F38:88-90`

Quote:

```
if low.no_config {
        log::debug!("not reading config files because --no-config is present");
        return ParseResult::Ok(low);
    }
```

- check: FAILED
  - quote not found in F38 lines 88..90
  - hint: the exact quote does appear in F38 at line 88 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Explanation:** The config-reading path is short-circuited when `--no-config` is present.

### [C11] GUIDE: `-M0`/`--max-columns 0` overrides and disables the limit

**Verdict:** NOT_RUN (downgraded from VERIFIED)

**Downgrade reasons:**

- source citation: quote not found in F2 lines 607..609
- source citation: hint: the exact quote does appear in F2 at line 608 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F2:607-609`

Quote:

```
all you need to do is pass `--max-columns 0` (or `-M0`
for short) on the command line, which will override your configuration file's
setting.
```

- check: FAILED
  - quote not found in F2 lines 607..609
  - hint: the exact quote does appear in F2 at line 608 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Evidence 1:** `F30:3704-3707`

Quote:

```
let max = convert::u64(&v.unwrap_value())?;
        args.max_columns = if max == 0 { None } else { Some(max) };
```

- check: OK

**Explanation:** A zero value is stored as `None`, i.e. no maximum-column limit.

### [C12] GUIDE: default binary filtering only applies to recursive traversal

**Verdict:** NOT_RUN (downgraded from VERIFIED)

**Downgrade reasons:**

- source citation: quote not found in F2 lines 745..747
- source citation: hint: the exact quote does appear in F2 at line 743 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F2:745-747`

Quote:

```
This default mode
   **only applies to files searched by ripgrep as a result of recursive
   directory traversal**
```

- check: FAILED
  - quote not found in F2 lines 745..747
  - hint: the exact quote does appear in F2 at line 743 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Evidence 1:** `F35:1153-1164`

Quote:

```
let explicit = if none {
            grep::searcher::BinaryDetection::none()
        } else {
            grep::searcher::BinaryDetection::convert(b'\x00')
        };
        let implicit = if none {
            grep::searcher::BinaryDetection::none()
        } else if convert {
            grep::searcher::BinaryDetection::convert(b'\x00')
        } else {
            grep::searcher::BinaryDetecti…[+28 chars]
```

- check: OK

**Explanation:** Implicitly traversed files can use `quit` binary detection, while explicitly supplied files use `convert` or no detection.

## VERIFIED

### [C6] README: default filtering respects gitignore and skips hidden/binary files

**Verdict:** VERIFIED

**Source:** `F1:3-5`

Quote:

```
By default, ripgrep will respect gitignore rules
and automatically skip hidden files/directories and binary files.
```

- check: OK

**Evidence 1:** `F54:595-602`

Quote:

```
hidden: true,
                ignore: true,
                parents: true,
                git_global: true,
                git_ignore: true,
                git_exclude: true,
                ignore_case_insensitive: false,
                require_git: true,
```

- check: OK

**Explanation:** The ignore builder defaults enable hidden-file filtering and gitignore handling, and the walker applies those defaults.

### [C7] GUIDE: `--sort path` disables parallelism

**Verdict:** VERIFIED

**Source:** `F2:1016-1017`

Quote:

```
`--sort path`: Force ripgrep to sort its output by file name. (This disables
  parallelism, so it might be slower.)
```

- check: OK

**Evidence 1:** `F35:167-169`

Quote:

```
let threads = if low.sort.is_some() || paths.is_one_file {
            1
        } else if let Some(threads) = low.threads {
```

- check: OK

**Explanation:** Any active sort forces the thread count to 1.

### [C10] GUIDE: `-E none` disables encoding logic including BOM sniffing

**Verdict:** VERIFIED

**Source:** `F2:677-679`

Quote:

```
As a special case, the `-E/--encoding` flag supports the value `none`, which
will completely disable all encoding related logic, including BOM sniffing.
```

- check: OK

**Evidence 1:** `F35:733-735`

Quote:

```
EncodingMode::Disabled => {
                builder.bom_sniffing(false);
            }
```

- check: OK

**Explanation:** `EncodingMode::Disabled` turns off BOM sniffing on the searcher.

### [C13] GUIDE: `--debug` shows the config file and its arguments

**Verdict:** VERIFIED

**Source:** `F2:616-619`

Quote:

```
If you're confused about what configuration file ripgrep is reading arguments
from, then running ripgrep with the `--debug` flag should help clarify things.
The debug output should note what config file is being loaded and the arguments
that have been read from the configuration.
```

- check: OK

**Evidence 1:** `F29:41-45`

Quote:

```
log::debug!(
        "{}: arguments loaded from config file: {:?}",
        config_path.display(),
        args
    );
```

- check: OK

**Explanation:** The config loader logs both the config path and the loaded arguments at debug level.

### [C14] GUIDE: `--pre` passes the file path as an argument and file contents on stdin

**Verdict:** VERIFIED

**Source:** `F2:826-829`

Quote:

```
ripgrep's `--pre` flag works by taking a single
command name and then executing that command for every file that it searches.
ripgrep passes the file path as the first and only argument to the command and
also sends the contents of the file to stdin.
```

- check: OK

**Evidence 1:** `F43:303-304`

Quote:

```
let mut cmd = std::process::Command::new(bin);
        cmd.arg(path).stdin(Stdio::from(File::open(path)?));
```

- check: OK

**Explanation:** The preprocessor command receives the path argument and the file as stdin.

### [C15] GUIDE: `--pre-glob` limits preprocessor invocation to matching files

**Verdict:** VERIFIED

**Source:** `F2:956-957`

Quote:

```
can avoid this by telling ripgrep to only invoke the preprocessor when the file
path matches a glob.
```

- check: OK

**Evidence 1:** `F43:288-291`

Quote:

```
if self.config.preprocessor_globs.is_empty() {
            return true;
        }
        !self.config.preprocessor_globs.matched(path, false).is_ignore()
```

- check: OK

**Explanation:** When pre-globs are configured, the preprocessor is run only for non-ignored matches.

### [C16] FAQ: unavailable PCRE2 reports `PCRE2 is not available in this build of ripgrep`

**Verdict:** VERIFIED

**Source:** `F3:212-213`

Quote:

```
$ rg -P '(\w{10})\1'
PCRE2 is not available in this build of ripgrep
```

- check: OK

**Evidence 1:** `F35:447-451`

Quote:

```
#[cfg(not(feature = "pcre2"))]
        {
            Err(anyhow::anyhow!(
                "PCRE2 is not available in this build of ripgrep"
            ))
```

- check: OK

**Explanation:** Building a PCRE2 matcher without the feature returns that exact message.

### [C17] FAQ: `--color` values and default

**Verdict:** VERIFIED

**Source:** `F3:232-235`

Quote:

```
The `--color` flag accepts one of the following possible values: `never`,
`auto`, `always` or `ansi`. The `auto` value is the default and will cause
ripgrep to only enable colors when it is printing to a terminal.
```

- check: OK

**Evidence 1:** `F30:759-760`

Quote:

```
&["never", "auto", "always", "ansi"]
```

- check: OK

**Evidence 2:** `F36:339-341`

Quote:

```
fn default() -> ColorChoice {
        ColorChoice::Auto
    }
```

- check: OK

## Coverage notes

I covered the main README/GUIDE/FAQ/CHANGELOG behavioral promises and several crate README claims. The most important drifts are: `-uuu` does not disable all filtering, `-w` uses half word boundaries rather than `\b(?:pattern)\b`, `rg foo` may search stdin rather than `./`, and `*.tar.gz` is not skipped under `-z`. Cargo-dependent claims such as the MSRV are marked NOT_RUN because no Cargo manifes…[+3735 chars]

## Files

- F1 claims README.md (524 lines)
- F2 claims GUIDE.md (1022 lines)
- F3 claims FAQ.md (1046 lines)
- F4 claims CHANGELOG.md (1711 lines)
- F5 claims crates/cli/README.md (31 lines)
- F6 claims crates/core/README.md (15 lines)
- F7 claims crates/globset/README.md (119 lines)
- F8 claims crates/grep/README.md (34 lines)
- F9 claims crates/ignore/README.md (59 lines)
- F10 claims crates/matcher/README.md (29 lines)
- F11 claims crates/pcre2/README.md (32 lines)
- F12 claims crates/printer/README.md (28 lines)
- F13 claims crates/regex/README.md (28 lines)
- F14 claims crates/searcher/README.md (30 lines)
- F15 claims /deps/regex/README.md (332 lines)
- F16 evidence crates/cli/src/decompress.rs (530 lines)
- F17 evidence crates/cli/src/escape.rs (159 lines)
- F18 evidence crates/cli/src/hostname.rs (85 lines)
- F19 evidence crates/cli/src/human.rs (149 lines)
- F20 evidence crates/cli/src/lib.rs (295 lines)
- F21 evidence crates/cli/src/pattern.rs (181 lines)
- F22 evidence crates/cli/src/process.rs (316 lines)
- F23 evidence crates/cli/src/wtr.rs (149 lines)
- F24 evidence crates/core/flags/complete/bash.rs (107 lines)
- F25 evidence crates/core/flags/complete/fish.rs (68 lines)
- F26 evidence crates/core/flags/complete/mod.rs (10 lines)
- F27 evidence crates/core/flags/complete/powershell.rs (86 lines)
- F28 evidence crates/core/flags/complete/zsh.rs (23 lines)
- F29 evidence crates/core/flags/config.rs (170 lines)
- F30 evidence crates/core/flags/defs.rs (7675 lines)
- F31 evidence crates/core/flags/doc/help.rs (259 lines)
- F32 evidence crates/core/flags/doc/man.rs (110 lines)
- F33 evidence crates/core/flags/doc/mod.rs (38 lines)
- F34 evidence crates/core/flags/doc/version.rs (177 lines)
- F35 evidence crates/core/flags/hiargs.rs (1471 lines)
- F36 evidence crates/core/flags/lowargs.rs (758 lines)
- F37 evidence crates/core/flags/mod.rs (302 lines)
- F38 evidence crates/core/flags/parse.rs (476 lines)
- F39 evidence crates/core/haystack.rs (160 lines)
- F40 evidence crates/core/logger.rs (72 lines)
- F41 evidence crates/core/main.rs (483 lines)
- F42 evidence crates/core/messages.rs (139 lines)
- F43 evidence crates/core/search.rs (447 lines)
- F44 evidence crates/globset/benches/bench.rs (113 lines)
- F45 evidence crates/globset/src/fnv.rs (30 lines)
- F46 evidence crates/globset/src/glob.rs (1558 lines)
- F47 evidence crates/globset/src/lib.rs (1022 lines)
- F48 evidence crates/globset/src/pathutil.rs (129 lines)
- F49 evidence crates/globset/src/serde_impl.rs (128 lines)
- F50 evidence crates/grep/examples/simplegrep.rs (69 lines)
- F51 evidence crates/grep/src/lib.rs (21 lines)
- F52 evidence crates/ignore/examples/walk.rs (64 lines)
- F53 evidence crates/ignore/src/default_types.rs (351 lines)
- F54 evidence crates/ignore/src/dir.rs (1222 lines)
- F55 evidence crates/ignore/src/gitignore.rs (817 lines)
- F56 evidence crates/ignore/src/lib.rs (548 lines)
- F57 evidence crates/ignore/src/overrides.rs (267 lines)
- F58 evidence crates/ignore/src/pathutil.rs (142 lines)
- F59 evidence crates/ignore/src/types.rs (584 lines)
- F60 evidence crates/ignore/src/walk.rs (2310 lines)
- F61 evidence crates/ignore/tests/gitignore_matched_path_or_any_parents_tests.rs (298 lines)
- F62 evidence crates/matcher/src/interpolate.rs (331 lines)
- F63 evidence crates/matcher/src/lib.rs (1370 lines)
- F64 evidence crates/matcher/tests/test_matcher.rs (232 lines)
- F65 evidence crates/matcher/tests/tests.rs (3 lines)
- F66 evidence crates/matcher/tests/util.rs (96 lines)
- F67 evidence crates/pcre2/src/error.rs (48 lines)
- F68 evidence crates/pcre2/src/lib.rs (16 lines)
- F69 evidence crates/pcre2/src/matcher.rs (500 lines)
- F70 evidence crates/printer/src/color.rs (376 lines)
- F71 evidence crates/printer/src/counter.rs (97 lines)
- F72 evidence crates/printer/src/hyperlink.rs (1009 lines)
- F73 evidence crates/printer/src/hyperlink_aliases.rs (85 lines)
- F74 evidence crates/printer/src/json.rs (1027 lines)
- F75 evidence crates/printer/src/jsont.rs (290 lines)
- F76 evidence crates/printer/src/lib.rs (104 lines)
- F77 evidence crates/printer/src/macros.rs (24 lines)
- F78 evidence crates/printer/src/path.rs (176 lines)
- F79 evidence crates/printer/src/standard.rs (3842 lines)
- F80 evidence crates/printer/src/stats.rs (171 lines)
- F81 evidence crates/printer/src/summary.rs (1166 lines)
- F82 evidence crates/printer/src/util.rs (589 lines)
- F83 evidence crates/regex/src/ast.rs (216 lines)
- F84 evidence crates/regex/src/ban.rs (83 lines)
- F85 evidence crates/regex/src/config.rs (360 lines)
- F86 evidence crates/regex/src/error.rs (94 lines)
- F87 evidence crates/regex/src/lib.rs (18 lines)
- F88 evidence crates/regex/src/literal.rs (1021 lines)
- F89 evidence crates/regex/src/matcher.rs (668 lines)
- F90 evidence crates/regex/src/non_matching.rs (159 lines)
- F91 evidence crates/regex/src/strip.rs (170 lines)
- F92 evidence crates/searcher/examples/search-stdin.rs (34 lines)
- F93 evidence crates/searcher/src/lib.rs (106 lines)
- F94 evidence crates/searcher/src/line_buffer.rs (957 lines)
- F95 evidence crates/searcher/src/lines.rs (466 lines)
- F96 evidence crates/searcher/src/macros.rs (25 lines)
- F97 evidence crates/searcher/src/searcher/core.rs (641 lines)
- F98 evidence crates/searcher/src/searcher/glue.rs (1542 lines)
- F99 evidence crates/searcher/src/searcher/mmap.rs (105 lines)
- F100 evidence crates/searcher/src/searcher/mod.rs (1053 lines)
- F101 evidence crates/searcher/src/sink.rs (663 lines)
- F102 evidence crates/searcher/src/testutil.rs (797 lines)
- F103 evidence tests/binary.rs (306 lines)
- F104 evidence tests/feature.rs (1174 lines)
- F105 evidence tests/hay.rs (17 lines)
- F106 evidence tests/json.rs (373 lines)
- F107 evidence tests/macros.rs (61 lines)
- F108 evidence tests/misc.rs (1130 lines)
- F109 evidence tests/multiline.rs (121 lines)
- F110 evidence tests/regression.rs (1219 lines)
- F111 evidence tests/tests.rs (22 lines)
- F112 evidence tests/util.rs (508 lines)
- F113 evidence build.rs (46 lines)
- F114 evidence src/builders.rs (2539 lines)
- F115 evidence src/bytes.rs (91 lines)
- F116 evidence src/error.rs (102 lines)
- F117 evidence src/find_byte.rs (17 lines)
- F118 evidence src/lib.rs (1346 lines)
- F119 evidence src/pattern.rs (63 lines)
- F120 evidence src/regex/bytes.rs (2702 lines)
- F121 evidence src/regex/mod.rs (2 lines)
- F122 evidence src/regex/string.rs (2604 lines)
- F123 evidence src/regexset/bytes.rs (710 lines)
- F124 evidence src/regexset/mod.rs (2 lines)
- F125 evidence src/regexset/string.rs (706 lines)
- F126 evidence src/dfa/accel.rs (517 lines)
- F127 evidence src/dfa/automaton.rs (2260 lines)
- F128 evidence src/dfa/dense.rs (5153 lines)
- F129 evidence src/dfa/determinize.rs (599 lines)
- F130 evidence src/dfa/minimize.rs (463 lines)
- F131 evidence src/dfa/mod.rs (360 lines)
- F132 evidence src/dfa/onepass.rs (3192 lines)
- F133 evidence src/dfa/regex.rs (871 lines)
- F134 evidence src/dfa/remapper.rs (242 lines)
- F135 evidence src/dfa/search.rs (644 lines)
- F136 evidence src/dfa/sparse.rs (2635 lines)
- F137 evidence src/dfa/special.rs (494 lines)
- F138 evidence src/dfa/start.rs (74 lines)
- F139 evidence src/hybrid/dfa.rs (4418 lines)
- F140 evidence src/hybrid/error.rs (242 lines)
- F141 evidence src/hybrid/id.rs (354 lines)
- F142 evidence src/hybrid/mod.rs (144 lines)
- F143 evidence src/hybrid/regex.rs (895 lines)
- F144 evidence src/hybrid/search.rs (802 lines)
- F145 evidence src/lib.rs (648 lines)
- F146 evidence src/macros.rs (20 lines)
- F147 evidence src/meta/error.rs (241 lines)
- F148 evidence src/meta/limited.rs (255 lines)
- F149 evidence src/meta/literal.rs (81 lines)
- F150 evidence src/meta/mod.rs (62 lines)
- F151 evidence src/meta/regex.rs (3649 lines)
- F152 evidence src/meta/reverse_inner.rs (220 lines)
- F153 evidence src/meta/stopat.rs (212 lines)
- F154 evidence src/meta/strategy.rs (1914 lines)
- F155 evidence src/meta/wrappers.rs (1351 lines)
- F156 evidence src/nfa/mod.rs (55 lines)
- F157 evidence src/nfa/thompson/backtrack.rs (1908 lines)
- F158 evidence src/nfa/thompson/builder.rs (1337 lines)
- F159 evidence src/nfa/thompson/compiler.rs (2346 lines)
- F160 evidence src/nfa/thompson/error.rs (185 lines)
- F161 evidence src/nfa/thompson/literal_trie.rs (528 lines)
- F162 evidence src/nfa/thompson/map.rs (296 lines)
- F163 evidence src/nfa/thompson/mod.rs (81 lines)
- F164 evidence src/nfa/thompson/nfa.rs (2099 lines)
- F165 evidence src/nfa/thompson/pikevm.rs (2359 lines)
- F166 evidence src/nfa/thompson/range_trie.rs (1051 lines)
- F167 evidence src/util/alphabet.rs (1139 lines)
- F168 evidence src/util/captures.rs (2548 lines)
- F169 evidence src/util/determinize/mod.rs (682 lines)
- F170 evidence src/util/determinize/state.rs (907 lines)
- F171 evidence src/util/empty.rs (265 lines)
- F172 evidence src/util/escape.rs (84 lines)
- F173 evidence src/util/int.rs (246 lines)
- F174 evidence src/util/interpolate.rs (579 lines)
- F175 evidence src/util/iter.rs (1027 lines)
- F176 evidence src/util/lazy.rs (461 lines)
- F177 evidence src/util/look.rs (2547 lines)
- F178 evidence src/util/memchr.rs (93 lines)
- F179 evidence src/util/mod.rs (57 lines)
- F180 evidence src/util/pool.rs (1199 lines)
- F181 evidence src/util/prefilter/aho_corasick.rs (149 lines)
- F182 evidence src/util/prefilter/byteset.rs (58 lines)
- F183 evidence src/util/prefilter/memchr.rs (186 lines)
- F184 evidence src/util/prefilter/memmem.rs (88 lines)
- F185 evidence src/util/prefilter/mod.rs (719 lines)
- F186 evidence src/util/prefilter/teddy.rs (160 lines)
- F187 evidence src/util/primitives.rs (776 lines)
- F188 evidence src/util/search.rs (1993 lines)
- F189 evidence src/util/sparse_set.rs (239 lines)
- F190 evidence src/util/start.rs (479 lines)
- F191 evidence src/util/syntax.rs (482 lines)
- F192 evidence src/util/unicode_data/mod.rs (17 lines)
- F193 evidence src/util/unicode_data/perl_word.rs (781 lines)
- F194 evidence src/util/utf8.rs (196 lines)
- F195 evidence src/util/wire.rs (958 lines)
- F196 evidence src/ast/mod.rs (1809 lines)
- F197 evidence src/ast/parse.rs (6377 lines)
- F198 evidence src/ast/print.rs (577 lines)
- F199 evidence src/ast/visitor.rs (522 lines)
- F200 evidence src/debug.rs (107 lines)
- F201 evidence src/either.rs (8 lines)
- F202 evidence src/error.rs (311 lines)
- F203 evidence src/hir/interval.rs (564 lines)
- F204 evidence src/hir/literal.rs (3214 lines)
- F205 evidence src/hir/mod.rs (3873 lines)
- F206 evidence src/hir/print.rs (608 lines)
- F207 evidence src/hir/translate.rs (3723 lines)
- F208 evidence src/hir/visitor.rs (215 lines)
- F209 evidence src/lib.rs (431 lines)
- F210 evidence src/parser.rs (254 lines)
- F211 evidence src/rank.rs (258 lines)
- F212 evidence src/unicode.rs (1039 lines)
- F213 evidence src/unicode_tables/age.rs (1791 lines)
- F214 evidence src/unicode_tables/case_folding_simple.rs (2888 lines)
- F215 evidence src/unicode_tables/general_category.rs (6552 lines)
- F216 evidence src/unicode_tables/grapheme_cluster_break.rs (1416 lines)
- F217 evidence src/unicode_tables/mod.rs (57 lines)
- F218 evidence src/unicode_tables/perl_decimal.rs (77 lines)
- F219 evidence src/unicode_tables/perl_space.rs (23 lines)
- F220 evidence src/unicode_tables/perl_word.rs (781 lines)
- F221 evidence src/unicode_tables/property_bool.rs (11367 lines)
- F222 evidence src/unicode_tables/property_names.rs (264 lines)
- F223 evidence src/unicode_tables/property_values.rs (924 lines)
- F224 evidence src/unicode_tables/script.rs (1263 lines)
- F225 evidence src/unicode_tables/script_extension.rs (1457 lines)
- F226 evidence src/unicode_tables/sentence_break.rs (2477 lines)
- F227 evidence src/unicode_tables/word_break.rs (1120 lines)
- F228 evidence src/utf8.rs (592 lines)
- F229 evidence src/dent.rs (352 lines)
- F230 evidence src/error.rs (262 lines)
- F231 evidence src/lib.rs (1194 lines)
- F232 evidence src/tests/mod.rs (4 lines)
- F233 evidence src/tests/recursive.rs (1092 lines)
- F234 evidence src/tests/util.rs (252 lines)
- F235 evidence src/util.rs (25 lines)

