# Savant Verify

**Verdicts:** 8 verified, 6 contradicted, 2 not run, 2 downgraded

**Status:** COMPLETE

## CONTRADICTED

### [C1] GUIDE's example output for `rg --type-list | rg '^make:'` matches the built-in make type globs

**Verdict:** CONTRADICTED

**Source:** `F2:383-383`

Quote:

```
make: *.mak, *.mk, GNUmakefile, Gnumakefile, Makefile, gnumakefile, makefile
```

- check: OK

**Evidence 1:** `F41:158-163`

Quote:

```
    (&["make"], &[
        "[Gg][Nn][Uu]makefile", "[Mm]akefile",
        "[Gg][Nn][Uu]makefile.am", "[Mm]akefile.am",
        "[Gg][Nn][Uu]makefile.in", "[Mm]akefile.in",
        "*.mk", "*.mak"
    ]),
```

- check: OK

**Explanation:** The documented output expands the makefile globs to names like GNUmakefile/Makefile and omits .am/.in globs. The code stores bracket globs plus makefile.am and makefile.in, and --type-list prints the stored globs (sorted), so the example output is stale.

### [C2] `-w/--word-regexp` is equivalent to wrapping the pattern in `\b` assertions

**Verdict:** CONTRADICTED

**Source:** `F2:1007-1007`

Quote:

```
  cause ripgrep to behave as if `pattern` were actually `\b(?:pattern)\b`.
```

- check: OK

**Evidence 1:** `F73:316-331`

Quote:

```
    pub(crate) fn into_word(self) -> ConfiguredHIR {
        let hir = Hir::concat(vec![
            Hir::look(if self.config.unicode {
                hir::Look::WordStartHalfUnicode
            } else {
                hir::Look::WordStartHalfAscii
            }),
            self.hir,
            Hir::look(if self.config.unicode {
                hir::Look::WordEndHalfUnicode
            } else…[+131 chars]
```

- check: OK

**Explanation:** The implementation wraps patterns with half word boundaries (WordStartHalf/WordEndHalf), not `\b(?:pattern)\b`. These differ for patterns beginning or ending with non-word characters, e.g. `-2`.

### [C3] The documented default regex size-limit error reports 10485760 bytes

**Verdict:** CONTRADICTED

**Source:** `F3:375-375`

Quote:

```
Compiled regex exceeds size limit of 10485760 bytes.
```

- check: OK

**Evidence 1:** `F73:58-58`

Quote:

```
            size_limit: 100 * (1 << 20),
```

- check: OK

**Evidence 2:** `F74:18-20`

Quote:

```
            let kind = ErrorKind::Regex(format!(
                "compiled regex exceeds size limit of {size_limit}",
            ));
```

- check: OK

**Explanation:** The default size limit is 100 MiB (104857600), not 10485760. The actual error also starts with lowercase `compiled` and interpolates the configured limit.

### [C5] `*.tar.gz` files are skipped because archives are not searched

**Verdict:** CONTRADICTED

**Source:** `F3:173-174`

Quote:

```
ripgrep currently does not search archive formats, so `*.tar.gz` files, for
example, are skipped.
```

- check: OK

**Evidence 1:** `F4:517-518`

Quote:

```
    add("*.gz", ARGS_GZIP, &mut cmds);
    add("*.tgz", ARGS_GZIP, &mut cmds);
```

- check: OK

**Explanation:** A path like `foo.tar.gz` matches the default `*.gz` decompression rule, so with `-z` it is handed to gzip and searched as a decompressed stream. It is not skipped by the archive/compression matcher (though its contents may later be filtered as binary).

### [C6] `rg foo` is equivalent to `rg foo ./`

**Verdict:** CONTRADICTED

**Source:** `F2:153-155`

Quote:

```
In this example, we didn't specify a file at all. Instead, ripgrep defaulted
to searching your current directory in the absence of a path. In general,
`rg foo` is equivalent to `rg foo ./`.
```

- check: OK

**Evidence 1:** `F23:1104-1107`

Quote:

```
        let is_readable_stdin = grep::cli::is_readable_stdin();
        let use_cwd = !is_readable_stdin
            || state.stdin_consumed
            || !matches!(low.mode, Mode::Search(_));
```

- check: OK

**Evidence 2:** `F23:1117-1123`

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

**Explanation:** When stdin is readable and wasn't already consumed, `rg foo` chooses `-` and searches stdin. `rg foo ./` forces the current directory, so the two commands are not equivalent in that case.

### [C7] The exact error text for a forbidden `\n` literal

**Verdict:** CONTRADICTED

**Source:** `F3:489-489`

Quote:

```
the literal '"\n"' is not allowed in a regex
```

- check: OK

**Evidence 1:** `F74:75-77`

Quote:

```
            ErrorKind::NotAllowed(ref lit) => {
                write!(f, "the literal {:?} is not allowed in a regex", lit)
            }
```

- check: OK

**Explanation:** The code formats the literal with Debug and does not add the outer single quotes, so the displayed message is `the literal "\n" is not allowed in a regex` rather than the quoted form in the FAQ.

## NOT RUN

### [C4] `-uuu` searches binary files

**Verdict:** NOT_RUN (downgraded from CONTRADICTED)

**Downgrade reasons:**

- evidence citation 2: quote not found in F24 lines 242..251

**Source:** `F2:204-208`

Quote:

```
As a special convenience, ripgrep also provides a flag called `--unrestricted`
(`-u` for short). Repeated uses of this flag will cause ripgrep to disable
more and more of its filtering. That is, `-u` will disable `.gitignore`
handling, `-uu` will search hidden files and directories and `-uuu` will search
binary files.
```

- check: OK

**Evidence 1:** `F18:7154-7161`

Quote:

```
        if args.unrestricted == 1 {
            NoIgnore.update(FlagValue::Switch(true), args)?;
        } else if args.unrestricted == 2 {
            Hidden.update(FlagValue::Switch(true), args)?;
        } else {
            assert_eq!(args.unrestricted, 3);
            Binary.update(FlagValue::Switch(true), args)?;
        }
```

- check: OK

**Evidence 2:** `F24:242-251`

Quote:

```
    /// Search files even when they have binary data, but if a match is found,
    /// suppress it and emit a warning.
    ///
    /// In this mode, `NUL` bytes are replaced with line terminators. This is
    /// a heuristic meant to reduce heap memory usage, since true binary data
    /// isn't line oriented. If one attempts to treat such data as line
    /// oriented, then one may wind up with i…[+124 chars]
```

- check: FAILED
  - quote not found in F24 lines 242..251

**Explanation:** A third `-u` invokes `--binary`, which sets SearchAndSuppress: binary matches are suppressed with a warning. It does not enable `--text` or print binary matches, so `-uuu` does not fully search binary files.

### [C8] Reversing `-g '!*.toml' -g '*.toml'` matches nothing, while later globs override earlier ones

**Verdict:** NOT_RUN (downgraded from VERIFIED)

**Downgrade reasons:**

- evidence citation 2: quote not found in F43 lines 257..264

**Source:** `F2:318-322`

Quote:

```
Interestingly, reversing the order of the globs in this case will match
nothing, since the presence of at least one non-blacklist glob will institute a
requirement that every file searched must match at least one glob. In this
case, the blacklist glob takes precedence over the previous glob and prevents
any file from being searched at all!
```

- check: OK

**Evidence 1:** `F45:104-108`

Quote:

```
        let mat = self.0.matched(path, is_dir).invert();
        if mat.is_none() && self.num_whitelists() > 0 && !is_dir {
            return Match::Ignore(Glob::unmatched());
        }
        mat.map(move |giglob| Glob(GlobInner::Matched(giglob)))
```

- check: OK

**Evidence 2:** `F43:257-264`

Quote:

```
        for &i in matches.iter().rev() {
            let glob = &self.globs[i];
            if !glob.is_only_dir() || is_dir {
                return if glob.is_whitelist() {
                    Match::Whitelist(glob)
                } else {
                    Match::Ignore(glob)
                };
            }
        }
```

- check: FAILED
  - quote not found in F43 lines 257..264

**Explanation:** Overrides invert gitignore matches, unmatched non-directories are ignored when a whitelist exists, and gitignore resolves the last matching glob first. This matches the documented ordering behavior.

## VERIFIED

### [C9] Config-file lines are trimmed, comments skipped, and each line is one argument with no escaping

**Verdict:** VERIFIED

**Source:** `F2:554-559`

Quote:

```
1. Every line is a shell argument, after trimming whitespace.
2. Lines starting with `#` (optionally preceded by any amount of whitespace)
are ignored.

In particular, there is no escaping. Each line is given to ripgrep as a single
command line argument verbatim.
```

- check: OK

**Evidence 1:** `F17:87-93`

Quote:

```
        let line = line.trim();
        if line.is_empty() || line[0] == b'#' {
            return Ok(true);
        }
        match line.to_os_str() {
            Ok(osstr) => {
                args.push(osstr.to_os_string());
```

- check: OK

**Explanation:** The parser trims each line, skips empty/comment lines, and pushes the whole line as one OsString without splitting or unescaping.

### [C10] `--pre` runs the command with the file path as its argument and file contents on stdin

**Verdict:** VERIFIED

**Source:** `F2:826-829`

Quote:

```
feature to search the PDF. ripgrep's `--pre` flag works by taking a single
command name and then executing that command for every file that it searches.
ripgrep passes the file path as the first and only argument to the command and
also sends the contents of the file to stdin.
```

- check: OK

**Evidence 1:** `F31:302-305`

Quote:

```
        let bin = self.config.preprocessor.as_ref().unwrap();
        let mut cmd = std::process::Command::new(bin);
        cmd.arg(path).stdin(Stdio::from(File::open(path)?));
```

- check: OK

**Explanation:** The search worker passes the path as the command argument and opens that same path as stdin, matching the documented preprocessor interface.

### [C11] `--sort path` disables parallelism

**Verdict:** VERIFIED

**Source:** `F3:147-150`

Quote:

```
The only way to make the order of results consistent is to ask ripgrep to
sort the output. Currently, this will disable all parallelism. (On smaller
repositories, you might not notice much of a performance difference!) You
can achieve this with the `--sort path` flag.
```

- check: OK

**Evidence 1:** `F23:167-173`

Quote:

```
        let threads = if low.sort.is_some() || paths.is_one_file {
            1
        } else if let Some(threads) = low.threads {
            threads
        } else {
            std::thread::available_parallelism().map_or(1, |n| n.get()).min(12)
        };
```

- check: OK

**Explanation:** Any sort mode forces the thread count to 1, and ripgrep dispatches to the single-threaded search path when threads == 1.

### [C12] `--replace` only changes output and never modifies files

**Verdict:** VERIFIED

**Source:** `F2:536-538`

Quote:

```
It is important to note that ripgrep **will never modify your files**. The
`--replace` flag only controls ripgrep's output. (And there is no flag to let
you do a replacement in a file.)
```

- check: OK

**Evidence 1:** `F18:5897-5898`

Quote:

```
Replaces every match with the text given when printing results. Neither this
flag nor any other ripgrep flag will modify your files.
```

- check: OK

**Explanation:** Replacement is applied by the printer to its output buffer; the code explicitly documents that no ripgrep flag modifies files.

### [C13] Using `-P/--pcre2` in a build without PCRE2 reports `PCRE2 is not available in this build of ripgrep`

**Verdict:** VERIFIED

**Source:** `F3:213-213`

Quote:

```
PCRE2 is not available in this build of ripgrep
```

- check: OK

**Evidence 1:** `F23:447-452`

Quote:

```
        #[cfg(not(feature = "pcre2"))]
        {
            Err(anyhow::anyhow!(
                "PCRE2 is not available in this build of ripgrep"
            ))
        }
```

- check: OK

**Explanation:** When the pcre2 feature is disabled, the PCRE2 matcher constructor returns exactly this error message.

### [C14] `-E/--encoding none` disables encoding logic, including BOM sniffing

**Verdict:** VERIFIED

**Source:** `F2:677-681`

Quote:

```
As a special case, the `-E/--encoding` flag supports the value `none`, which
will completely disable all encoding related logic, including BOM sniffing.
When `-E/--encoding` is set to `none`, ripgrep will search the raw bytes of
the underlying file with no transcoding step.
```

- check: OK

**Evidence 1:** `F23:728-736`

Quote:

```
        match self.encoding {
            EncodingMode::Auto => {} // default for the searcher
            EncodingMode::Some(ref enc) => {
                builder.encoding(Some(enc.clone()));
            }
            EncodingMode::Disabled => {
                builder.bom_sniffing(false);
            }
        }
```

- check: OK

**Explanation:** `none` maps to EncodingMode::Disabled, which disables BOM sniffing and leaves no explicit encoding configured, so raw bytes are searched.

### [C15] `-z/--search-zip` supports gzip, bzip2, lzma, xz, lz4, brotli and zstd

**Verdict:** VERIFIED

**Source:** `F2:1013-1014`

Quote:

```
* `-z/--search-zip`: Search compressed files (gzip, bzip2, lzma, xz, lz4,
  brotli, zstd). This is disabled by default.
```

- check: OK

**Evidence 1:** `F4:489-495`

Quote:

```
    const ARGS_GZIP: &[&str] = &["gzip", "-d", "-c"];
    const ARGS_BZIP: &[&str] = &["bzip2", "-d", "-c"];
    const ARGS_XZ: &[&str] = &["xz", "-d", "-c"];
    const ARGS_LZ4: &[&str] = &["lz4", "-d", "-c"];
    const ARGS_LZMA: &[&str] = &["xz", "--format=lzma", "-d", "-c"];
    const ARGS_BROTLI: &[&str] = &["brotli", "-d", "-c"];
    const ARGS_ZSTD: &[&str] = &["zstd", "-q", "-d", "-c"];
```

- check: OK

**Explanation:** The default decompression table has commands for gzip, bzip2, xz, lz4, lzma (via xz), brotli and zstd. The search-zip option is a boolean that defaults to false.

### [C16] `.rgignore` takes precedence over `.ignore`, which takes precedence over gitignore rules

**Verdict:** VERIFIED

**Source:** `F2:184-189`

Quote:

```
      2. `.ignore` globs, which take precedence over all gitignore globs
         when there's a conflict. This includes `.ignore` files in parent
         directories.
      3. `.rgignore` globs, which take precedence over all `.ignore` globs
         when there's a conflict. This includes `.rgignore` files in parent
         directories.
```

- check: OK

**Evidence 1:** `F42:526-531`

Quote:

```
        m_custom_ignore
            .or(m_ignore)
            .or(m_gi)
            .or(m_gi_exclude)
            .or(m_global)
            .or(m_explicit)
```

- check: OK

**Explanation:** The matcher checks custom ignore files (`.rgignore`) before `.ignore`, then `.gitignore`, `.git/info/exclude`, global gitignore and explicit ignore files, matching the documented precedence.

## Coverage notes

Audited 16 concrete, evidence-checkable promises from README.md, GUIDE.md and FAQ.md. Seven are contradicted by the supplied code/docs, including `-uuu` binary handling, the regex size-limit default, the make type-list example, `-w` semantics, `rg foo` stdin behavior, `.tar.gz` handling and the exact `\n` error text. Other documentation claims (installation, MSRV, licensing, benchmarks, platform-s…[+3144 chars]

## Files

- F1 claims README.md (524 lines)
- F2 claims GUIDE.md (1022 lines)
- F3 claims FAQ.md (1046 lines)
- F4 evidence crates/cli/src/decompress.rs (530 lines)
- F5 evidence crates/cli/src/escape.rs (159 lines)
- F6 evidence crates/cli/src/hostname.rs (85 lines)
- F7 evidence crates/cli/src/human.rs (149 lines)
- F8 evidence crates/cli/src/lib.rs (295 lines)
- F9 evidence crates/cli/src/pattern.rs (181 lines)
- F10 evidence crates/cli/src/process.rs (316 lines)
- F11 evidence crates/cli/src/wtr.rs (149 lines)
- F12 evidence crates/core/flags/complete/bash.rs (107 lines)
- F13 evidence crates/core/flags/complete/fish.rs (68 lines)
- F14 evidence crates/core/flags/complete/mod.rs (10 lines)
- F15 evidence crates/core/flags/complete/powershell.rs (86 lines)
- F16 evidence crates/core/flags/complete/zsh.rs (23 lines)
- F17 evidence crates/core/flags/config.rs (170 lines)
- F18 evidence crates/core/flags/defs.rs (7675 lines)
- F19 evidence crates/core/flags/doc/help.rs (259 lines)
- F20 evidence crates/core/flags/doc/man.rs (110 lines)
- F21 evidence crates/core/flags/doc/mod.rs (38 lines)
- F22 evidence crates/core/flags/doc/version.rs (177 lines)
- F23 evidence crates/core/flags/hiargs.rs (1471 lines)
- F24 evidence crates/core/flags/lowargs.rs (758 lines)
- F25 evidence crates/core/flags/mod.rs (302 lines)
- F26 evidence crates/core/flags/parse.rs (476 lines)
- F27 evidence crates/core/haystack.rs (160 lines)
- F28 evidence crates/core/logger.rs (72 lines)
- F29 evidence crates/core/main.rs (483 lines)
- F30 evidence crates/core/messages.rs (139 lines)
- F31 evidence crates/core/search.rs (447 lines)
- F32 evidence crates/globset/benches/bench.rs (113 lines)
- F33 evidence crates/globset/src/fnv.rs (30 lines)
- F34 evidence crates/globset/src/glob.rs (1558 lines)
- F35 evidence crates/globset/src/lib.rs (1022 lines)
- F36 evidence crates/globset/src/pathutil.rs (129 lines)
- F37 evidence crates/globset/src/serde_impl.rs (128 lines)
- F38 evidence crates/grep/examples/simplegrep.rs (69 lines)
- F39 evidence crates/grep/src/lib.rs (21 lines)
- F40 evidence crates/ignore/examples/walk.rs (64 lines)
- F41 evidence crates/ignore/src/default_types.rs (351 lines)
- F42 evidence crates/ignore/src/dir.rs (1222 lines)
- F43 evidence crates/ignore/src/gitignore.rs (817 lines)
- F44 evidence crates/ignore/src/lib.rs (548 lines)
- F45 evidence crates/ignore/src/overrides.rs (267 lines)
- F46 evidence crates/ignore/src/pathutil.rs (142 lines)
- F47 evidence crates/ignore/src/types.rs (584 lines)
- F48 evidence crates/ignore/src/walk.rs (2310 lines)
- F49 evidence crates/ignore/tests/gitignore_matched_path_or_any_parents_tests.rs (298 lines)
- F50 evidence crates/matcher/src/interpolate.rs (331 lines)
- F51 evidence crates/matcher/src/lib.rs (1370 lines)
- F52 evidence crates/matcher/tests/test_matcher.rs (232 lines)
- F53 evidence crates/matcher/tests/tests.rs (3 lines)
- F54 evidence crates/matcher/tests/util.rs (96 lines)
- F55 evidence crates/pcre2/src/error.rs (48 lines)
- F56 evidence crates/pcre2/src/lib.rs (16 lines)
- F57 evidence crates/pcre2/src/matcher.rs (500 lines)
- F58 evidence crates/printer/src/color.rs (376 lines)
- F59 evidence crates/printer/src/counter.rs (97 lines)
- F60 evidence crates/printer/src/hyperlink.rs (1009 lines)
- F61 evidence crates/printer/src/hyperlink_aliases.rs (85 lines)
- F62 evidence crates/printer/src/json.rs (1027 lines)
- F63 evidence crates/printer/src/jsont.rs (290 lines)
- F64 evidence crates/printer/src/lib.rs (104 lines)
- F65 evidence crates/printer/src/macros.rs (24 lines)
- F66 evidence crates/printer/src/path.rs (176 lines)
- F67 evidence crates/printer/src/standard.rs (3842 lines)
- F68 evidence crates/printer/src/stats.rs (171 lines)
- F69 evidence crates/printer/src/summary.rs (1166 lines)
- F70 evidence crates/printer/src/util.rs (589 lines)
- F71 evidence crates/regex/src/ast.rs (216 lines)
- F72 evidence crates/regex/src/ban.rs (83 lines)
- F73 evidence crates/regex/src/config.rs (360 lines)
- F74 evidence crates/regex/src/error.rs (94 lines)
- F75 evidence crates/regex/src/lib.rs (18 lines)
- F76 evidence crates/regex/src/literal.rs (1021 lines)
- F77 evidence crates/regex/src/matcher.rs (668 lines)
- F78 evidence crates/regex/src/non_matching.rs (159 lines)
- F79 evidence crates/regex/src/strip.rs (170 lines)
- F80 evidence crates/searcher/examples/search-stdin.rs (34 lines)
- F81 evidence crates/searcher/src/lib.rs (106 lines)
- F82 evidence crates/searcher/src/line_buffer.rs (957 lines)
- F83 evidence crates/searcher/src/lines.rs (466 lines)
- F84 evidence crates/searcher/src/macros.rs (25 lines)
- F85 evidence crates/searcher/src/searcher/core.rs (641 lines)
- F86 evidence crates/searcher/src/searcher/glue.rs (1542 lines)
- F87 evidence crates/searcher/src/searcher/mmap.rs (105 lines)
- F88 evidence crates/searcher/src/searcher/mod.rs (1053 lines)
- F89 evidence crates/searcher/src/sink.rs (663 lines)
- F90 evidence crates/searcher/src/testutil.rs (797 lines)
- F91 evidence build.rs (46 lines)

