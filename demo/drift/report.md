# Savant Verify

**Verdicts:** 20 verified, 4 contradicted, 1 not run, 1 downgraded, 9 repaired

**Status:** COMPLETE

## CONTRADICTED

### [C1] `-uuu` disables all automatic filtering

**Verdict:** CONTRADICTED

**Source:** `F1:4-6`

Quote:

```
By default, ripgrep will respect gitignore rules
and automatically skip hidden files/directories and binary files. (To disable
all automatic filtering by default, use `rg -uuu`.)
```

- check: OK

**Evidence 1:** `F18:7140-7143`

Quote:

```
The only filtering ripgrep still does when \fB-uuu\fP is given is to skip
symbolic links and to avoid printing matches from binary files. Symbolic links
can be followed via the \flag{follow} flag, and binary files can be treated as
text files via the \flag{text} flag.
```

- check: OK

**Explanation:** The README says `-uuu` disables all automatic filtering. The flag documentation says `-uuu` still skips symbolic links and suppresses binary matches unless `--follow` or `--text` is also given. This is drift in the documented scope of `-uuu`.

### [C2] `-w/--word-regexp` is equivalent to `\b(?:pattern)\b`

**Verdict:** CONTRADICTED

**Source:** `F2:1005-1007`

Quote:

```
* `-w/--word-regexp`: Require that all matches of the pattern be surrounded
  by word boundaries. That is, given `pattern`, the `--word-regexp` flag will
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

**Explanation:** The guide promises full word-boundary wrapping (`\b(?:pattern)\b`), but the implementation wraps patterns with half word boundaries (`WordStartHalf`/`WordEndHalf`). The behavior differs for patterns that begin or end with non-word characters.

### [C3] `--no-encoding` prevents automatic UTF-8 decoding

**Verdict:** CONTRADICTED

**Repaired in round 2.**

**History:**

- round 1: Savant said CONTRADICTED; citation failed: source citation: quote not found in F3 lines 593..594; source citation: hint: the exact quote does appear in F3 at line 594 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN; evidence citation 2: quote not found in F18 lines 1603..1606; evidence citation 2: hint: the exact quote does appear in F18 at line 160…[+89 chars]

**Source:** `F3:594-595`

Quote:

```
ripgrep's `--no-encoding` flag, which prevents the automatic UTF-8 decoding,
but will enable PCRE2's own UTF-8 validity checking.
```

- check: OK

**Evidence 1:** `F18:1597-1600`

Quote:

```
            FlagValue::Switch(false) => {
                args.encoding = EncodingMode::Auto;
                return Ok(());
            }
```

- check: OK

**Evidence 2:** `F18:1603-1607`

Quote:

```
        args.encoding = match label {
            "auto" => EncodingMode::Auto,
            "none" => EncodingMode::Disabled,
            _ => EncodingMode::Some(grep::searcher::Encoding::new(label)?),
        };
```

- check: OK

**Explanation:** The FAQ says `--no-encoding` prevents automatic decoding, but the flag is a negation that restores `EncodingMode::Auto` (BOM sniffing). Disabling encoding is done with `--encoding none`, which sets `EncodingMode::Disabled`.

### [C4] Example `--type-list` output for the `make` type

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

**Explanation:** The guide's example shows expanded literal names and omits the `.am`/`.in` patterns. The actual built-in `make` type uses bracketed case globs and includes more patterns, so the documented example output is stale.

## NOT RUN

### [C12] `--pre-glob` limits which paths go through the preprocessor

**Verdict:** NOT_RUN (downgraded from VERIFIED)

**History:**

- round 2: Savant said VERIFIED; citation failed: repair round 2 did not return this item; kept earlier version

**Downgrade reasons:**

- source citation: quote not found in F2 lines 955..957
- source citation: hint: this quote does not appear anywhere in F2
- evidence citation 1: quote not found in F31 lines 284..291
- evidence citation 1: hint: the exact quote does appear in F31 at line 284 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F2:955-957`

Quote:

```
speed down searches because of the overhead of launching new processors. You
can avoid this by telling ripgrep to only invoke the preprocessor when the file
path matches a glob.
```

- check: FAILED
  - quote not found in F2 lines 955..957
  - hint: this quote does not appear anywhere in F2

**Evidence 1:** `F31:284-291`

Quote:

```
    fn should_preprocess(&self, path: &Path) -> bool {
        if !self.config.preprocessor.is_some() {
            return false;
        }
        if self.config.preprocessor_globs.is_empty() {
            return true;
        }
        !self.config.preprocessor_globs.matched(path, false).is_ignore()
    }
```

- check: FAILED
  - quote not found in F31 lines 284..291
  - hint: the exact quote does appear in F31 at line 284 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Explanation:** When preprocessor globs are configured, preprocessing is limited to matching paths.

## VERIFIED

### [C5] PCRE2 can be selected with `-P/--pcre2`, `--auto-hybrid-regex` or `--engine`

**Verdict:** VERIFIED

**Repaired in round 2.**

**History:**

- round 1: Savant said VERIFIED; citation failed: evidence citation 1: quote not found in F18 lines 5254..5263; evidence citation 1: hint: the exact quote does appear in F18 at line 5256 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F1:136-141`

Quote:

```
* ripgrep has optional support for switching its regex engine to use PCRE2.
  Among other things, this makes it possible to use look-around and
  backreferences in your patterns, which are not supported in ripgrep's default
  regex engine. PCRE2 support can be enabled with `-P/--pcre2` (use PCRE2
  always) or `--auto-hybrid-regex` (use PCRE2 only if needed). An alternative
  syntax is provided via…[+44 chars]
```

- check: OK

**Evidence 1:** `F18:5256-5264`

Quote:

```
When this flag is present, ripgrep will use the PCRE2 regex engine instead of
its default regex engine.
.sp
This is generally useful when you want to use features such as look-around
or backreferences.
.sp
Using this flag is the same as passing \fB\-\-engine=pcre2\fP. Users may
instead elect to use \fB\-\-engine=auto\fP to ask ripgrep to automatically
select the right regex engine based on the pat…[+30 chars]
```

- check: OK

**Explanation:** The PCRE2 flag documentation confirms the same engine-selection behavior and accepted `--engine` values.

### [C6] `-z/--search-zip` supports brotli, bzip2, gzip, lz4, lzma, xz and zstd

**Verdict:** VERIFIED

**Source:** `F1:148-149`

Quote:

```
* ripgrep supports searching files compressed in a common format (brotli,
  bzip2, gzip, lz4, lzma, xz, or zstandard) with the `-z/--search-zip` flag.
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

**Explanation:** The decompression command table contains commands for every format named in the README (and also `uncompress` for `.Z`).

### [C7] Ignore precedence: `.rgignore` over `.ignore` over `.gitignore`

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

**Evidence 2:** `F23:897-899`

Quote:

```
        if !self.no_ignore_dot {
            builder.add_custom_ignore_filename(".rgignore");
        }
```

- check: OK

**Explanation:** Custom ignore files (`.rgignore`) are checked before `.ignore`, which is checked before `.gitignore`, matching the guide's precedence order.

### [C8] Config file format: one shell argument per line, trimmed, `#` comments, no escaping

**Verdict:** VERIFIED

**Repaired in round 2.**

**History:**

- round 1: Savant said VERIFIED; citation failed: evidence citation 1: quote not found in F17 lines 84..93; evidence citation 1: hint: the exact quote does appear in F17 at line 84 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F2:551-559`

Quote:

```
There are only two rules for
describing the format of the config file:

1. Every line is a shell argument, after trimming whitespace.
2. Lines starting with `#` (optionally preceded by any amount of whitespace)
are ignored.

In particular, there is no escaping. Each line is given to ripgrep as a single
command line argument verbatim.
```

- check: OK

**Evidence 1:** `F17:87-94`

Quote:

```
        let line = line.trim();
        if line.is_empty() || line[0] == b'#' {
            return Ok(true);
        }
        match line.to_os_str() {
            Ok(osstr) => {
                args.push(osstr.to_os_string());
            }
```

- check: OK

**Explanation:** The parser trims each line, skips empty/comment lines, and pushes each remaining line as one OS string argument without any escaping.

### [C9] Config file arguments are prepended to CLI arguments

**Verdict:** VERIFIED

**Repaired in round 2.**

**History:**

- round 1: Savant said VERIFIED; citation failed: evidence citation 1: quote not found in F17 lines 100..103; evidence citation 1: hint: this quote does not appear anywhere in F17

**Source:** `F2:610-612`

Quote:

```
setting. This works because ripgrep's configuration file is *prepended* to the
explicit arguments you give it on the command line. Since flags given later
override flags given earlier, everything works as expected.
```

- check: OK

**Evidence 1:** `F26:100-103`

Quote:

```
    // The final arguments are just the arguments from the CLI appending to
    // the end of the config arguments.
    let mut final_args = config_args;
    final_args.extend(std::env::args_os().skip(1));
```

- check: OK

**Explanation:** The parser builds the final argument list by starting with config arguments and appending CLI arguments, so config arguments come first and are overridden by later CLI flags.

### [C10] `--no-config` always prevents reading configuration files

**Verdict:** VERIFIED

**Repaired in round 2.**

**History:**

- round 1: Savant said VERIFIED; citation failed: evidence citation 1: quote not found in F17 lines 87..91; evidence citation 1: hint: this quote does not appear anywhere in F17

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

**Evidence 1:** `F26:87-91`

Quote:

```
    // If the end user says no config, then respect it.
    if low.no_config {
        log::debug!("not reading config files because --no-config is present");
        return ParseResult::Ok(low);
    }
```

- check: OK

**Explanation:** `--no-config` short-circuits before the config file is read.

### [C11] Preprocessor gets the file path as its only argument and file contents on stdin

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

**Evidence 1:** `F31:302-304`

Quote:

```
        let bin = self.config.preprocessor.as_ref().unwrap();
        let mut cmd = std::process::Command::new(bin);
        cmd.arg(path).stdin(Stdio::from(File::open(path)?));
```

- check: OK

**Explanation:** The preprocessor command is spawned with the path as an argument and the file opened as stdin.

### [C13] `--type-add` is not persisted

**Verdict:** VERIFIED

**Source:** `F2:412-414`

Quote:

```
It is important to stress here that the `--type-add` flag only applies to the
current command. It does not add a new file type and save it somewhere in a
persistent form.
```

- check: OK

**Evidence 1:** `F18:6864-6865`

Quote:

```
Note that this must be passed to every invocation of ripgrep. Type settings are
not persisted. See \fBCONFIGURATION FILES\fP for a workaround.
```

- check: OK

**Explanation:** The flag documentation says the same: type settings are not persisted across invocations.

### [C14] `--type all` includes types added with `--type-add`

**Verdict:** VERIFIED

**Repaired in round 2.**

**History:**

- round 1: Savant said VERIFIED; citation failed: evidence citation 1: quote not found in F47 lines 381..388; evidence citation 1: hint: the exact quote does appear in F47 at line 381 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F2:426-430`

Quote:

```
A special option supported by the `--type` flag is `all`. `--type all` looks
for a match in any of the supported file types listed by `--type-list`,
including those added on the command line using `--type-add`. It's equivalent
to the command `rg --type agda --type asciidoc --type asm ...`, where `...`
stands for a list of `--type` flags for the rest of the types in `--type-list`.
```

- check: OK

**Evidence 1:** `F47:381-390`

Quote:

```
    pub fn select(&mut self, name: &str) -> &mut TypesBuilder {
        if name == "all" {
            for name in self.types.keys() {
                self.selections.push(Selection::Select(name.to_string(), ()));
            }
        } else {
            self.selections.push(Selection::Select(name.to_string(), ()));
        }
        self
    }
```

- check: OK

**Explanation:** Selecting `all` iterates over the builder's current type keys, so types added earlier in the invocation are included.

### [C15] Replacement never modifies files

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

**Explanation:** The `--replace` documentation explicitly says no ripgrep flag modifies files.

### [C16] Default binary mode applies only to recursive traversal; explicit files search in binary mode

**Verdict:** VERIFIED

**Repaired in round 2.**

**History:**

- round 1: Savant said VERIFIED; citation failed: evidence citation 1: quote not found in F23 lines 1150..1165; evidence citation 1: hint: the exact quote does appear in F23 at line 1150 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F2:738-748`

Quote:

```
1. The default mode is to attempt to remove binary files from a search
   completely. This is meant to mirror how ripgrep removes hidden files and
   files in your `.gitignore` automatically. That is, as soon as a file is
   detected as binary, searching stops. If a match was already printed (because
   it was detected long before a `NUL` byte), then ripgrep will print a warning
   message indicat…[+391 chars]
```

- check: OK

**Evidence 1:** `F23:1150-1157`

Quote:

```
    fn from_low_args(_: &State, low: &LowArgs) -> BinaryDetection {
        let none = matches!(low.binary, BinaryMode::AsText) || low.null_data;
        let convert = matches!(low.binary, BinaryMode::SearchAndSuppress);
        let explicit = if none {
            grep::searcher::BinaryDetection::none()
        } else {
            grep::searcher::BinaryDetection::convert(b'\x00')
        };
```

- check: OK

**Evidence 2:** `F23:1158-1164`

Quote:

```
        let implicit = if none {
            grep::searcher::BinaryDetection::none()
        } else if convert {
            grep::searcher::BinaryDetection::convert(b'\x00')
        } else {
            grep::searcher::BinaryDetection::quit(b'\x00')
        };
```

- check: OK

**Evidence 3:** `F31:248-252`

Quote:

```
        let bin = if haystack.is_explicit() {
            self.config.binary_explicit.clone()
        } else {
            self.config.binary_implicit.clone()
        };
```

- check: OK

**Explanation:** Explicitly provided paths use the `explicit` detection (convert), while recursively found paths use `implicit` (quit by default).

### [C17] Repeated `-u` flags progressively disable filtering

**Verdict:** VERIFIED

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

**Evidence 1:** `F18:7135-7138`

Quote:

```
A single \flag{unrestricted} flag is equivalent to \flag{no-ignore}. Two
\flag{unrestricted} flags is equivalent to \flag{no-ignore} \flag{hidden}.
Three \flag{unrestricted} flags is equivalent to \flag{no-ignore} \flag{hidden}
\flag{binary}.
```

- check: OK

**Explanation:** The flag documentation confirms the same one/two/three `-u` equivalences.

### [C18] `--color` accepts never, auto, always, ansi; auto is default

**Verdict:** VERIFIED

**Source:** `F3:232-235`

Quote:

```
The `--color` flag accepts one of the following possible values: `never`,
`auto`, `always` or `ansi`. The `auto` value is the default and will cause
ripgrep to only enable colors when it is printing to a terminal. But if you
pipe ripgrep to a file or some other process, then it will suppress colors.
```

- check: OK

**Evidence 1:** `F18:759-761`

Quote:

```
    fn doc_choices(&self) -> &'static [&'static str] {
        &["never", "auto", "always", "ansi"]
    }
```

- check: OK

**Evidence 2:** `F24:338-342`

Quote:

```
impl Default for ColorChoice {
    fn default() -> ColorChoice {
        ColorChoice::Auto
    }
}
```

- check: OK

**Explanation:** The accepted color choices and the `Auto` default match the FAQ.

### [C19] `--colors` format uses path/line/column/match and fg/bg/style

**Verdict:** VERIFIED

**Repaired in round 2.**

**History:**

- round 1: Savant said VERIFIED; citation failed: evidence citation 1: quote not found in F58 lines 99..105; evidence citation 1: hint: this quote does not appear anywhere in F58

**Source:** `F3:243-248`

Quote:

```
* `{type}` should be one of `path`, `line`, `column` or `match`. Each of these
  correspond to the four different types of things that ripgrep will add color
  to in its output. Select the type whose color you want to change.
* `{attribute}` should be one of `fg`, `bg` or `style`, corresponding to
  foreground color, background color, or miscellaneous styling (such as whether
  to bold the output …[+8 chars]
```

- check: OK

**Evidence 1:** `F58:99-105`

Quote:

```
/// The format of a `Spec` is a triple: `{type}:{attribute}:{value}`. Each
/// component is defined as follows:
///
/// * `{type}` can be one of `path`, `line`, `column` or `match`.
/// * `{attribute}` can be one of `fg`, `bg` or `style`. `{attribute}` may also
///   be the special value `none`, in which case, `{value}` can be omitted.
/// * `{value}` is either a color name (for `fg`/`bg`) or a st…[+16 chars]
```

- check: OK

**Explanation:** The color-spec documentation and parser accept the same type and attribute names.

### [C20] Sorting results disables all parallelism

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

**Explanation:** When a sort mode is present, ripgrep forces the thread count to one.

### [C21] `-0/--null` emits NUL-delimited file paths for use with `xargs -0`

**Verdict:** VERIFIED

**Source:** `F3:889-895`

Quote:

````
Finally, if any of your file paths contain whitespace in them, then you might
need to delimit your file paths with a NUL terminator. This requires telling
ripgrep to output NUL bytes between each path, and telling xargs to read paths
delimited by NUL bytes:

```
rg foo --files-with-matches -0 | xargs -0 sed -i 's/foo/bar/g'
````

- check: OK

**Evidence 1:** `F18:4886-4889`

Quote:

```
Whenever a file path is printed, follow it with a \fBNUL\fP byte. This includes
printing file paths before matches, and when printing a list of matching files
such as with \flag{count}, \flag{files-with-matches} and \flag{files}. This
option is useful for use with \fBxargs\fP.
```

- check: OK

**Explanation:** The `--null` documentation confirms NUL termination after printed paths and the `xargs` use case.

### [C22] Binary detection differs with memory maps; `--no-mmap` makes it consistent

**Verdict:** VERIFIED

**Source:** `F2:771-780`

Quote:

```
* When ripgrep uses memory maps, then binary detection is only performed on the
  first few kilobytes of the file in addition to every matching line.
* When ripgrep doesn't use memory maps, then binary detection is performed on
  all bytes searched.

This means that whether a file is detected as binary or not can change based
on the internal search strategy used by ripgrep. If you prefer to keep
r…[+202 chars]
```

- check: OK

**Evidence 1:** `F88:43-53`

Quote:

```
/// Unfortunately, binary detection works differently depending on the type of
/// search being executed:
///
/// 1. When performing a search using a fixed size buffer, binary detection is
///    applied to the buffer's contents as it is filled. Binary detection must
///    be applied to the buffer directly because binary files may not contain
///    line terminators, which could result in exorbit…[+303 chars]
```

- check: OK

**Explanation:** The searcher documentation describes the mmap/slice strategy as checking only the first few KB plus match regions, while the reader strategy checks the whole buffer.

### [C23] By default, BOM sniffing handles UTF-16 and transcodes to UTF-8

**Verdict:** VERIFIED

**Source:** `F2:654-661`

Quote:

```
* To handle the UTF-16 case, ripgrep will do something called "BOM sniffing"
  by default. That is, the first three bytes of a file will be read, and if
  they correspond to a UTF-16 BOM, then ripgrep will transcode the contents of
  the file from UTF-16 to UTF-8, and then execute the search on the transcoded
  version of the file. (This incurs a performance penalty since transcoding
  is needed i…[+158 chars]
```

- check: OK

**Evidence 1:** `F88:538-550`

Quote:

```
    /// Enable automatic transcoding based on BOM sniffing.
    ///
    /// When this is enabled and an explicit encoding is not set, then this
    /// searcher will try to detect the encoding of the bytes being searched
    /// by sniffing its byte-order mark (BOM). In particular, when this is
    /// enabled, UTF-16 encoded files will be searched seamlessly.
    ///
    /// When this is disabled…[+210 chars]
```

- check: OK

**Explanation:** The searcher's BOM-sniffing option is enabled by default and seamlessly searches UTF-16 input.

### [C24] `-E/--encoding none` disables encoding logic including BOM sniffing

**Verdict:** VERIFIED

**Repaired in round 2.**

**History:**

- round 1: Savant said VERIFIED; citation failed: evidence citation 2: quote not found in F18 lines 1603..1606; evidence citation 2: hint: the exact quote does appear in F18 at line 1603 (one match), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Source:** `F2:677-680`

Quote:

```
As a special case, the `-E/--encoding` flag supports the value `none`, which
will completely disable all encoding related logic, including BOM sniffing.
When `-E/--encoding` is set to `none`, ripgrep will search the raw bytes of
the underlying file with no transcoding step.
```

- check: OK

**Evidence 1:** `F23:733-735`

Quote:

```
            EncodingMode::Disabled => {
                builder.bom_sniffing(false);
            }
```

- check: OK

**Evidence 2:** `F18:1603-1607`

Quote:

```
        args.encoding = match label {
            "auto" => EncodingMode::Auto,
            "none" => EncodingMode::Disabled,
            _ => EncodingMode::Some(grep::searcher::Encoding::new(label)?),
        };
```

- check: OK

**Explanation:** `--encoding none` maps to `EncodingMode::Disabled`, and the searcher disables BOM sniffing in that mode.

### [C25] Symbolic links are not followed by default

**Verdict:** VERIFIED

**Source:** `F2:192-192`

Quote:

```
4. Symbolic links aren't followed.
```

- check: OK

**Evidence 1:** `F18:2317-2318`

Quote:

```
This flag instructs ripgrep to follow symbolic links while traversing
directories. This behavior is disabled by default.
```

- check: OK

**Explanation:** The `--follow` documentation states that following links is disabled by default.

## Repair rounds

- Round 2: asked 10, changed 9

## Coverage notes

Audited 25 concrete promises from README.md, GUIDE.md and FAQ.md against the supplied evidence files. Four show drift: the scope of `-uuu`, the semantics of `-w`, the meaning of `--no-encoding`, and the stale `--type-list` example for `make`. Installation, release timing, licensing and Rust-version claims were omitted because they are not checkable from the provided evidence.\u{0A}Skipped inputs (…[+3133 chars]

## Coverage

**Coverage: 13 of 88 evidence files cited**

Uncited evidence files (75):

- F5 crates/cli/src/escape.rs
- F6 crates/cli/src/hostname.rs
- F7 crates/cli/src/human.rs
- F8 crates/cli/src/lib.rs
- F9 crates/cli/src/pattern.rs
- F10 crates/cli/src/process.rs
- F11 crates/cli/src/wtr.rs
- F12 crates/core/flags/complete/bash.rs
- F13 crates/core/flags/complete/fish.rs
- F14 crates/core/flags/complete/mod.rs
- F15 crates/core/flags/complete/powershell.rs
- F16 crates/core/flags/complete/zsh.rs
- F19 crates/core/flags/doc/help.rs
- F20 crates/core/flags/doc/man.rs
- F21 crates/core/flags/doc/mod.rs
- F22 crates/core/flags/doc/version.rs
- F25 crates/core/flags/mod.rs
- F27 crates/core/haystack.rs
- F28 crates/core/logger.rs
- F29 crates/core/main.rs
- F30 crates/core/messages.rs
- F32 crates/globset/benches/bench.rs
- F33 crates/globset/src/fnv.rs
- F34 crates/globset/src/glob.rs
- F35 crates/globset/src/lib.rs
- F36 crates/globset/src/pathutil.rs
- F37 crates/globset/src/serde_impl.rs
- F38 crates/grep/examples/simplegrep.rs
- F39 crates/grep/src/lib.rs
- F40 crates/ignore/examples/walk.rs
- F43 crates/ignore/src/gitignore.rs
- F44 crates/ignore/src/lib.rs
- F45 crates/ignore/src/overrides.rs
- F46 crates/ignore/src/pathutil.rs
- F48 crates/ignore/src/walk.rs
- F49 crates/ignore/tests/gitignore_matched_path_or_any_parents_tests.rs
- F50 crates/matcher/src/interpolate.rs
- F51 crates/matcher/src/lib.rs
- F52 crates/matcher/tests/test_matcher.rs
- F53 crates/matcher/tests/tests.rs
- F54 crates/matcher/tests/util.rs
- F55 crates/pcre2/src/error.rs
- F56 crates/pcre2/src/lib.rs
- F57 crates/pcre2/src/matcher.rs
- F59 crates/printer/src/counter.rs
- F60 crates/printer/src/hyperlink.rs
- F61 crates/printer/src/hyperlink_aliases.rs
- F62 crates/printer/src/json.rs
- F63 crates/printer/src/jsont.rs
- F64 crates/printer/src/lib.rs
- F65 crates/printer/src/macros.rs
- F66 crates/printer/src/path.rs
- F67 crates/printer/src/standard.rs
- F68 crates/printer/src/stats.rs
- F69 crates/printer/src/summary.rs
- F70 crates/printer/src/util.rs
- F71 crates/regex/src/ast.rs
- F72 crates/regex/src/ban.rs
- F74 crates/regex/src/error.rs
- F75 crates/regex/src/lib.rs
- F76 crates/regex/src/literal.rs
- F77 crates/regex/src/matcher.rs
- F78 crates/regex/src/non_matching.rs
- F79 crates/regex/src/strip.rs
- F80 crates/searcher/examples/search-stdin.rs
- F81 crates/searcher/src/lib.rs
- F82 crates/searcher/src/line_buffer.rs
- F83 crates/searcher/src/lines.rs
- F84 crates/searcher/src/macros.rs
- F85 crates/searcher/src/searcher/core.rs
- F86 crates/searcher/src/searcher/glue.rs
- F87 crates/searcher/src/searcher/mmap.rs
- F89 crates/searcher/src/sink.rs
- F90 crates/searcher/src/testutil.rs
- F91 build.rs

**Coverage: 3 of 3 claims files cited**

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

