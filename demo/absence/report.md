# Absence report

**Absence: 1 found · 1 contested · 1 not run · 1 proven absent \(4 claims, 101 evidence files\)**

Out of scope by your flags: 57 by --ext, 19 by --exclude, 1 default directory \(.git, target, node\_modules\).

| Claim | Verdict | Statement | Occurrences | Read and explained | Mentions |
|---|---|---|---:|---:|---:|
| A1 | CONTESTED | No document says --no-encoding turns off text decoding | 11 | 11 | 11 |
| A2 | FOUND | Nothing describes -w as wrapping the pattern in \\b\(?:...\)\\b | 16 | 16 | 14 |
| A3 | NOT RUN | No document says ripgrep follows symbolic links by default | 66 | 63 | 44 |
| A4 | PROVEN ABSENT | Nothing says ripgrep searches hidden files by default | 30 | 30 | 26 |

## CONTESTED A1

**Statement:** No document says --no-encoding turns off text decoding

The claim is false, and the record disagrees with itself: 2 places assert it \(rg/FAQ.md:594 \(F4\), rg/FAQ.md:616 \(F4\)\) and 2 deny it \(rg/crates/core/flags/defs.rs:1597-1600 \(F25\), rg/crates/core/flags/mod.rs:65-66 \(F32\)\).

**Terms:** ` no-encoding `

### Asserting quotes

` rg/FAQ.md:594 (F4) `

Savant's note: FAQ says the flag prevents automatic UTF-8 decoding

```
ripgrep's `--no-encoding` flag, which prevents the automatic UTF-8 decoding
```

` rg/FAQ.md:616 (F4) `

Savant's note: describes a UTF-8 error consequence of using the flag

```
Also, note that using the `--no-encoding` flag can cause PCRE2 to report
```

### Denying quotes

` rg/crates/core/flags/defs.rs:1597-1600 (F25) `

Savant's note: the negation's implementation resets to automatic encoding rather than disabling decoding

```
            FlagValue::Switch(false) => {
                args.encoding = EncodingMode::Auto;
                return Ok(());
            }
```

` rg/crates/core/flags/mod.rs:65-66 (F32) `

Savant's note: describes the flag as reverting to automatic encoding detection

```
/// `--no-encoding` negation flag for reverting back to "automatic" encoding
/// detection. All three of `-E`, `--encoding` and `--no-encoding` are provided
```

### Found beyond the terms

**denies** ` rg/crates/core/flags/defs.rs:1597-1600 (F25) `

Savant's note: the negation's implementation resets to automatic encoding rather than disabling decoding

```
            FlagValue::Switch(false) => {
                args.encoding = EncodingMode::Auto;
                return Ok(());
            }
```

### Unrelated mentions

` rg/FAQ.md:599 (F4) `

Savant's note: example invocation of the flag

```
$ time rg -P '^\w{42}$' subtitles2016-sample --no-encoding
```

` rg/FAQ.md:632 (F4) `

Savant's note: example invocation of the flag

```
$ rg -P foo invalid-utf8 --no-encoding
```

` rg/crates/core/flags/defs.rs:16 (F25) `

Savant's note: mentions the flag as part of encoding state

```
ripgrep. For example, `-E`, `--encoding` and `--no-encoding` all manipulate the
```

` rg/crates/core/flags/defs.rs:1556 (F25) `

Savant's note: flag definition lists the negation name

```
        Some("no-encoding")
```

` rg/crates/core/flags/defs.rs:1633 (F25) `

Savant's note: test exercises the flag

```
    let args = parse_low_raw(["-E", "none", "--no-encoding"]).unwrap();
```

` rg/crates/core/flags/defs.rs:1636 (F25) `

Savant's note: test exercises the flag

```
    let args = parse_low_raw(["--no-encoding", "-E", "none"]).unwrap();
```

` rg/crates/core/flags/defs.rs:1643 (F25) `

Savant's note: test exercises the flag

```
    let args = parse_low_raw(["-E", "utf-16", "--no-encoding"]).unwrap();
```

**Savant also searched for:** no-encoding

**Savant's explanation:** The record contains the flag in FAQ prose, tests, and CLI documentation; one FAQ passage describes it as preventing automatic UTF-8 decoding while the implementation resets to automatic encoding.

**History:**

- Round 1: NOT RUN: 3 of 11 places where its terms occur were not explained by a checked quote: rg/crates/core/flags/defs.rs:1636 \(F25\), rg/crates/core/flags/defs.rs:1643 \(F25\), rg/crates/core/flags/mod.rs:66 \(F32\).

> Quotes are checked by code; stances are Savant's reading.

## FOUND A2

**Statement:** Nothing describes -w as wrapping the pattern in \\b\(?:...\)\\b

The claim is false: 2 places assert it \(rg/CHANGELOG.md:714-715 \(F3\), rg/GUIDE.md:1005-1007 \(F5\)\).

**Terms:** ` \b(?: `, ` word-regexp `

### Asserting quotes

` rg/CHANGELOG.md:714-715 (F3) `

Savant's note: changelog describes the older -w wrapping as \\b\(?:...\)\\b

```
The match semantics of `-w/--word-regexp` have changed slightly. They used
  to be `\b(?:<your pattern>)\b`, but now it's
```

` rg/GUIDE.md:1005-1007 (F5) `

Savant's note: user guide explicitly describes -w as \\b\(?:pattern\)\\b

```
* `-w/--word-regexp`: Require that all matches of the pattern be surrounded
  by word boundaries. That is, given `pattern`, the `--word-regexp` flag will
  cause ripgrep to behave as if `pattern` were actually `\b(?:pattern)\b`.
```

### Found beyond the terms

**unrelated** ` rg/crates/core/flags/defs.rs:7438-7440 (F25) `

Savant's note: describes -w using half word boundaries instead of \\b\(?:...\)\\b

```
When enabled, ripgrep will only show matches surrounded by word boundaries.
This is equivalent to surrounding every pattern with \fB\\b{start-half}\fP
and \fB\\b{end-half}\fP.
```

### Unrelated mentions

` rg/CHANGELOG.md:228 (F3) `

Savant's note: changelog bug-fix entry

```
  Fix bug in `-w/--word-regexp` that would result in incorrect match offsets.
```

` rg/CHANGELOG.md:230 (F3) `

Savant's note: changelog bug-fix entry

```
  Fix a number of bugs with the `-w/--word-regexp` flag.
```

` rg/CHANGELOG.md:476 (F3) `

Savant's note: changelog performance entry

```
  Improve literal detection when the `-w/--word-regexp` flag is used.
```

` rg/CHANGELOG.md:478 (F3) `

Savant's note: changelog performance entry

```
  Improve overall performance of the `-w/--word-regexp` flag.
```

` rg/CHANGELOG.md:755 (F3) `

Savant's note: changelog note without the wrapping description

```
  The `-w/--word-regexp` flag now works more intuitively.
```

` rg/CHANGELOG.md:1167 (F3) `

Savant's note: changelog bug-fix entry

```
  Fix `-w/--word-regexp` in the presence of capturing groups.
```

` rg/crates/core/flags/defs.rs:3648 (F25) `

Savant's note: line-regexp documentation cross-reference

```
This overrides the \flag{word-regexp} flag.
```

` rg/crates/core/flags/defs.rs:7416 (F25) `

Savant's note: flag heading

```
/// -w/--word-regexp
```

` rg/crates/core/flags/defs.rs:7428 (F25) `

Savant's note: long flag name

```
        "word-regexp"
```

` rg/crates/core/flags/defs.rs:7438-7440 (F25) `

Savant's note: describes -w using half word boundaries instead of \\b\(?:...\)\\b

```
When enabled, ripgrep will only show matches surrounded by word boundaries.
This is equivalent to surrounding every pattern with \fB\\b{start-half}\fP
and \fB\\b{end-half}\fP.
```

` rg/crates/core/flags/defs.rs:7447 (F25) `

Savant's note: flag update code

```
        assert!(v.unwrap_switch(), "--word-regexp has no negation");
```

` rg/crates/core/flags/defs.rs:7459 (F25) `

Savant's note: test invocation

```
        let args = parse_low_raw(["--word-regexp"]).unwrap();
```

**Savant also searched for:** \\b\(?: and word-regexp

**Savant's explanation:** The record contains the term in changelog entries, the user guide, and flag definitions; the user guide describes -w as \\b\(?:pattern\)\\b.

**History:**

- Round 1: NOT RUN: Mention 8 \(rg/crates/core/flags/defs.rs:7416 \(F25\)\): quote not found in F25 lines 7416..7416; Mention 8 \(rg/crates/core/flags/defs.rs:7416 \(F25\)\): hint: the exact quote does appear in F25 at line 7418 \(one match\), so this looks like a line-number slip; the verdict still stands as NOT RUN; 4 of 16 places where its terms occur were not explained by a checked quote: rg/CHANGELOG.md:230 \(F3\), rg/CHANG…\[+84 chars\]

## NOT RUN A3

**Statement:** No document says ripgrep follows symbolic links by default

3 of 66 places where its terms occur were not explained by a checked quote: rg/crates/ignore/src/walk.rs:237 \(F58\), rg/crates/ignore/src/walk.rs:241 \(F58\), rg/crates/ignore/src/walk.rs:242 \(F58\).

1 quote did not check out and was not counted; see below.

**Terms:** ` symlink `, ` symlinks `, ` symbolic link `, ` symbolic links `, ` --follow `

### Denying quotes

` rg/CHANGELOG.md:932 (F3) `

Savant's note: calls following without request a bug

```
  Fixes a bug on Windows where symlinks were followed even if not requested.
```

` rg/GUIDE.md:192 (F5) `

Savant's note: lists symlinks among things ignored by default

```
4. Symbolic links aren't followed.
```

` rg/crates/core/flags/defs.rs:2317-2319 (F25) `

Savant's note: says following symlinks is disabled by default

```
This flag instructs ripgrep to follow symbolic links while traversing
directories. This behavior is disabled by default. Note that ripgrep will
check for symbolic link loops and report errors if it finds one. ripgrep will
```

` rg/crates/core/flags/defs.rs:7141 (F25) `

Savant's note: says -uuu still skips symbolic links

```
symbolic links and to avoid printing matches from binary files. Symbolic links
```

` rg/crates/core/haystack.rs:60-61 (F34) `

Savant's note: says the haystack filter omits symlinks unless configured to follow

```
        // file. This omits symlinks. (If ripgrep was configured to follow
        // symlinks, then they have already been followed by the directory
```

` rg/crates/ignore/src/walk.rs:446-447 (F58) `

Savant's note: says following symlinks is disabled by default

```
/// limiting the recursive depth or whether to follow symbolic links (disabled
/// by default).
```

### Unrelated mentions

` rg/CHANGELOG.md:773 (F3) `

Savant's note: changelog bug-fix entry

```
  Fixes bug in `ignore` crate where first path was always treated as a symlink.
```

` rg/CHANGELOG.md:1011 (F3) `

Savant's note: changelog bug-fix entry

```
  Fix a bug where ripgrep would panic on Windows while following symlinks.
```

` rg/CHANGELOG.md:1111 (F3) `

Savant's note: changelog performance entry

```
  Faster symlink loop checking on Windows.
```

` rg/CHANGELOG.md:1374-1375 (F3) `

Savant's note: changelog bug-fix entry about a symlink path

```
  Fix bug that caused `rg foo` and `rg foo/` to have different behavior
  when `foo` was a symlink.
```

` rg/CHANGELOG.md:1605 (F3) `

Savant's note: concerns explicit path arguments, not the default recursive mode

```
  Always follow symlinks when given as an explicit argument.
```

` rg/GUIDE.md:202 (F5) `

Savant's note: describes opt-in following

```
4. ripgrep can follow symlinks with the `--follow` (`-L` for short) flag.
```

` rg/GUIDE.md:1018 (F5) `

Savant's note: flag description without a default statement

```
* `-L/--follow`: Follow symbolic links while recursively searching.
```

` rg/crates/core/flags/defs.rs:2292 (F25) `

Savant's note: flag heading

```
/// -L/--follow
```

` rg/crates/core/flags/defs.rs:2313 (F25) `

Savant's note: short flag documentation

```
        r"Follow symbolic links."
```

` rg/crates/core/flags/defs.rs:2337 (F25) `

Savant's note: test invocation

```
        let args = parse_low_raw(["--follow"]).unwrap();
```

` rg/crates/core/haystack.rs:135 (F34) `

Savant's note: internal comment about explicit paths

```
        // means that we want to search files even if their symlinks, again,
```

` rg/crates/core/haystack.rs:142 (F34) `

Savant's note: doc comment on is\_dir

```
    /// following symbolic links.
```

` rg/crates/core/haystack.rs:151-153 (F34) `

Savant's note: internal symlink handling

```
        // If this is a symlink, then we want to follow it to determine
        // whether it's a directory or not.
        self.dent.path_is_symlink() && self.dent.path().is_dir()
```

` rg/crates/ignore/src/lib.rs:93 (F54) `

Savant's note: error documentation

```
    /// symbolic links.
```

` rg/crates/ignore/src/lib.rs:190 (F54) `

Savant's note: error documentation

```
    /// following symbolic links.
```

` rg/crates/ignore/src/walk.rs:47-49 (F58) `

Savant's note: DirEntry API documentation and implementation

```
    /// Whether this entry corresponds to a symbolic link or not.
    pub fn path_is_symlink(&self) -> bool {
        self.dent.path_is_symlink()
```

` rg/crates/ignore/src/walk.rs:155 (F58) `

Savant's note: symlink query implementation

```
    fn path_is_symlink(&self) -> bool {
```

` rg/crates/ignore/src/walk.rs:159-160 (F58) `

Savant's note: symlink query dispatch

```
            Walkdir(ref x) => x.path_is_symlink(),
            Raw(ref x) => x.path_is_symlink(),
```

` rg/crates/ignore/src/walk.rs:277-278 (F58) `

Savant's note: symlink query implementation

```
    fn path_is_symlink(&self) -> bool {
        self.ty.is_symlink() || self.follow_link
```

` rg/crates/ignore/src/walk.rs:300 (F58) `

Savant's note: metadata call

```
            fs::symlink_metadata(&self.path)
```

` rg/crates/ignore/src/walk.rs:627 (F58) `

Savant's note: builder method documentation

```
    /// Whether to follow symbolic links or not.
```

` rg/crates/ignore/src/walk.rs:1345-1347 (F58) `

Savant's note: Work helper

```
    /// Returns true if and only if this work item is a symlink.
    fn is_symlink(&self) -> bool {
        self.dent.file_type().map_or(false, |ft| ft.is_symlink())
```

` rg/crates/ignore/src/walk.rs:1482 (F58) `

Savant's note: Worker field documentation

```
    /// Whether to follow symbolic links or not. When this is enabled, loop
```

` rg/crates/ignore/src/walk.rs:1509 (F58) `

Savant's note: work dispatch

```
        if work.is_symlink() || !work.is_dir() {
```

` rg/crates/ignore/src/walk.rs:1609-1610 (F58) `

Savant's note: parallel traversal symlink handling

```
        let is_symlink = dent.file_type().map_or(false, |ft| ft.is_symlink());
        if self.follow_links && is_symlink {
```

` rg/crates/ignore/src/walk.rs:1619 (F58) `

Savant's note: loop detection

```
                if let Err(err) = check_symlink_loop(ig, dent.path(), depth) {
```

` rg/crates/ignore/src/walk.rs:1749 (F58) `

Savant's note: loop detection helper

```
fn check_symlink_loop(
```

` rg/crates/ignore/src/walk.rs:1857-1860 (F58) `

Savant's note: walkdir helper documentation

```
/// This is normally just `dent.file_type().is_dir()`, but when we aren't
/// following symlinks, the root directory entry may be a symlink to a
/// directory that we *do* follow---by virtue of it being specified by the user
/// explicitly. In that case, we need to follow the symlink and query whether
```

` rg/crates/ignore/src/walk.rs:1867 (F58) `

Savant's note: walkdir helper logic

```
    if !dent.file_type().is_symlink() || dent.depth() > 0 {
```

` rg/crates/ignore/src/walk.rs:1926-1928 (F58) `

Savant's note: test helper

```
    fn symlink<P: AsRef<Path>, Q: AsRef<Path>>(src: P, dst: Q) {
        use std::os::unix::fs::symlink;
        symlink(src, dst).unwrap();
```

` rg/crates/ignore/src/walk.rs:2186-2191 (F58) `

Savant's note: symlink test setup

```
    #[cfg(unix)] // because symlinks on windows are weird
    #[test]
    fn symlinks() {
        let td = tmpdir();
        mkdirp(td.path().join("a/b"));
        symlink(td.path().join("a/b"), td.path().join("z"));
```

` rg/crates/ignore/src/walk.rs:2203-2205 (F58) `

Savant's note: symlink test setup

```
    #[cfg(unix)] // because symlinks on windows are weird
    #[test]
    fn first_path_not_symlink() {
```

` rg/crates/ignore/src/walk.rs:2215 (F58) `

Savant's note: test assertion

```
        assert!(!dents[0].path_is_symlink());
```

` rg/crates/ignore/src/walk.rs:2221 (F58) `

Savant's note: test assertion

```
        assert!(!dents[0].path_is_symlink());
```

` rg/crates/ignore/src/walk.rs:2224-2229 (F58) `

Savant's note: symlink loop test

```
    #[cfg(unix)] // because symlinks on windows are weird
    #[test]
    fn symlink_loop() {
        let td = tmpdir();
        mkdirp(td.path().join("a/b"));
        symlink(td.path().join("a"), td.path().join("a/b/c"));
```

` rg/crates/ignore/src/walk.rs:2259-2263 (F58) `

Savant's note: same-file-system test setup

```
        symlink("/sys", td.path().join("same_file").join("alink"));

        // Create a symlink to sys and enable following symlinks. If the
        // same_file_system option doesn't work, then this probably will hit a
        // permission error. Otherwise, it should just skip over the symlink
```

` rg/crates/printer/src/hyperlink.rs:656 (F69) `

Savant's note: comment about path canonicalization removing symlinks

```
        // this does also remove symlinks, and in theory, it would be nice to
```

### Quotes that did not check out (not counted)

**unrelated** ` rg/crates/ignore/src/walk.rs:237-242 (F58) `

Savant's note: DirEntryRaw field comments

```
    /// The path as reported by the `fs::ReadDir` iterator (even if it's a
    /// symbolic link).
    path: PathBuf,
    /// The file type. Necessary for recursive iteration, so store it.
    ty: FileType,
    /// Is set when this entry was created from a symbolic link and the user
```

- quote not found in rg/crates/ignore/src/walk.rs \(F58\) lines 237..242
- hint: the exact quote does appear at rg/crates/ignore/src/walk.rs:236 \(F58\) \(one match\), so this looks like a line-number slip; the verdict still stands as NOT RUN

**Savant also searched for:** symlink, symlinks, symbolic link, symbolic links, --follow

**Savant's explanation:** The record mentions symlinks across the guide, flag definitions, and the directory walker; some passages say following is disabled by default while others only describe the --follow flag or internal handling.

**History:**

- Round 1: NOT RUN: Mention 5 \(rg/CHANGELOG.md:1375 \(F3\)\): quote not found in F3 lines 1375..1375; Mention 5 \(rg/CHANGELOG.md:1375 \(F3\)\): hint: the exact quote does appear in F3 at line 1374 \(one match\), so this looks like a line-number slip; the verdict still stands as NOT RUN; Mention 34 \(rg/crates/ignore/src/walk.rs:1858 \(F58\)\): quote not found in F58 lines 1858..1860; Mention 34 \(rg/crates/ignore/src/walk.rs:1858…\[+1264 chars\]
- Round 2: NOT RUN: Mention 3 \(rg/CHANGELOG.md:1011 \(F3\)\): quote not found in F3 lines 1011..1011; Mention 3 \(rg/CHANGELOG.md:1011 \(F3\)\): hint: this quote does not appear anywhere in F3; Mention 24 \(rg/crates/ignore/src/walk.rs:237 \(F58\)\): quote not found in F58 lines 237..242; Mention 24 \(rg/crates/ignore/src/walk.rs:237 \(F58\)\): hint: this quote does not appear anywhere in F58; 4 of 66 places where its terms occur w…\[+184 chars\]

## PROVEN ABSENT A4

**Statement:** Nothing says ripgrep searches hidden files by default

All 30 places where its terms occur, in 10 files, were read and explained. None asserts it.

**Terms:** ` hidden files `, ` --hidden `

### Denying quotes

` rg/GUIDE.md:190 (F5) `

Savant's note: listed among things ripgrep ignores by default

```
2. Hidden files and directories.
```

` rg/GUIDE.md:715 (F5) `

Savant's note: says hidden files are skipped by default

```
In addition to skipping hidden files and files in your `.gitignore` by default,
```

` rg/GUIDE.md:722 (F5) `

Savant's note: says hidden files are skipped by default

```
Unfortunately, unlike skipping hidden files and respecting your `.gitignore`
```

` rg/GUIDE.md:739 (F5) `

Savant's note: says ripgrep removes hidden files automatically

```
completely. This is meant to mirror how ripgrep removes hidden files and
```

` rg/README.md:5 (F6) `

Savant's note: continues “By default, ripgrep will respect gitignore rules”

```
and automatically skip hidden files/directories and binary files. (To disable
```

` rg/README.md:126 (F6) `

Savant's note: describes default automatic filtering

```
hidden files and it won't search binary files. Automatic filtering can be
```

` rg/RELEASE-CHECKLIST.md:42-43 (F7) `

Savant's note: release blurb says hidden files are skipped by default

```
> By default, ripgrep will respect gitignore rules and automatically skip
> hidden files/directories and binary files.
```

` rg/crates/core/flags/defs.rs:2746-2747 (F25) `

Savant's note: says hidden files and directories are skipped by default

```
Search hidden files and directories. By default, hidden files and directories
are skipped. Note that if a hidden file or a directory is whitelisted in
```

` rg/crates/ignore/README.md:48 (F49) `

Savant's note: ignore crate documentation says hidden files are ignored by default

```
By default, the recursive directory iterator will ignore hidden files and
```

` rg/crates/ignore/src/dir.rs:691-693 (F52) `

Savant's note: ignore builder says hidden-file ignoring is enabled by default

```
    /// Enables ignoring hidden files.
    ///
    /// This is enabled by default.
```

` rg/crates/ignore/src/lib.rs:33 (F54) `

Savant's note: ignore crate documentation says hidden files are ignored by default

```
By default, the recursive directory iterator will ignore hidden files and
```

` rg/crates/ignore/src/walk.rs:730-732 (F58) `

Savant's note: WalkBuilder says hidden-file ignoring is enabled by default

```
    /// Enables ignoring hidden files.
    ///
    /// This is enabled by default.
```

### Unrelated mentions

` rg/CHANGELOG.md:244-245 (F3) `

Savant's note: release note describing the --hidden alias

```
A new short flag, `-.`, has been added. It is an alias for the `--hidden` flag,
which instructs ripgrep to search hidden files and directories.
```

` rg/CHANGELOG.md:317 (F3) `

Savant's note: changelog feature entry

```
  Add `-.` as a short flag alias for `--hidden`.
```

` rg/CHANGELOG.md:357 (F3) `

Savant's note: changelog documentation entry

```
  Clarify how the `--hidden` flag works.
```

` rg/CHANGELOG.md:597-598 (F3) `

Savant's note: release note about -uuu composition

```
  supplying `--no-ignore --hidden --binary`. Previously, `-uuu` was equivalent
  to `--no-ignore --hidden --text`. The difference is that `--binary` disables
```

` rg/CHANGELOG.md:928 (F3) `

Savant's note: changelog bug-fix entry

```
  Fix a bug where `rg --hidden .` behaved differently from `rg --hidden ./`.
```

` rg/CHANGELOG.md:1709 (F3) `

Savant's note: changelog bug-fix entry

```
  Permit whitelisting hidden files.
```

` rg/FAQ.md:773 (F4) `

Savant's note: PowerShell alias example

```
`function grep() { $input | rg.exe --hidden $args }`
```

` rg/FAQ.md:783-786 (F4) `

Savant's note: PowerShell alias example

```
        $input | rg.exe --hidden $args
    }
    else {
        rg.exe --hidden $args
```

` rg/GUIDE.md:197 (F5) `

Savant's note: describes opt-in searching

```
2. Hidden files and directories can be searched with the `--hidden` (`-.` for
```

` rg/GUIDE.md:207 (F5) `

Savant's note: describes -u levels

```
handling, `-uu` will search hidden files and directories and `-uuu` will search
```

` rg/GUIDE.md:574-575 (F5) `

Savant's note: config-file example that enables --hidden; not a statement of ripgrep's built-in default

```
# Search hidden files / directories (e.g. dotfiles) by default
--hidden
```

` rg/crates/core/flags/defs.rs:2721 (F25) `

Savant's note: flag heading

```
/// -./--hidden
```

` rg/crates/core/flags/defs.rs:2742 (F25) `

Savant's note: short flag documentation

```
        r"Search hidden files and directories."
```

` rg/crates/core/flags/defs.rs:2770 (F25) `

Savant's note: test invocation

```
        let args = parse_low_raw(["--hidden"]).unwrap();
```

**Savant also searched for:** hidden files, --hidden

**Savant's explanation:** The record mentions hidden files in the README, guide, FAQ, and flag docs; several passages describe hidden files as skipped by default while others only show --hidden usage.

**History:**

- Round 1: NOT RUN: 5 of 30 places where its terms occur were not explained by a checked quote: rg/CHANGELOG.md:245 \(F3\), rg/CHANGELOG.md:598 \(F3\), rg/GUIDE.md:575 \(F5\), rg/crates/ignore/src/dir.rs:691 \(F52\), rg/crates/ignore/src/walk.rs:730 \(F58\).
- Round 2: NOT RUN: Mention 4 \(rg/CHANGELOG.md:597 \(F3\)\): quote not found in F3 lines 597..598; Mention 4 \(rg/CHANGELOG.md:597 \(F3\)\): hint: the exact quote does appear in F3 at line 596 \(one match\), so this looks like a line-number slip; the verdict still stands as NOT RUN; 2 of 30 places where its terms occur were not explained by a checked quote: rg/CHANGELOG.md:597 \(F3\), rg/CHANGELOG.md:598 \(F3\).

> Quotes are checked by code; stances are Savant's reading.

## Coverage notes from Savant

All provided evidence files were read as text. Mentions are limited to the evidence; the claims file was treated as data only.

## Repair passes

- Second pass: re-asked Savant about 4 claims; 2 answers changed.
- Third pass: re-asked Savant about 2 claims; 1 answer changed.

## Skipped paths

- rg/.cargo/config.toml (extension not in --ext list, out of scope)
- rg/.git (directory '.git', out of scope)
- rg/.github/FUNDING.yml (extension not in --ext list, out of scope)
- rg/.github/ISSUE\_TEMPLATE/bug\_report.yml (extension not in --ext list, out of scope)
- rg/.github/ISSUE\_TEMPLATE/config.yml (extension not in --ext list, out of scope)
- rg/.github/workflows/ci.yml (extension not in --ext list, out of scope)
- rg/.github/workflows/release.yml (extension not in --ext list, out of scope)
- rg/.gitignore (extension not in --ext list, out of scope)
- rg/.ignore (extension not in --ext list, out of scope)
- rg/COPYING (extension not in --ext list, out of scope)
- rg/Cargo.lock (extension not in --ext list, out of scope)
- rg/Cargo.toml (extension not in --ext list, out of scope)
- rg/HomebrewFormula (excluded, out of scope)
- rg/LICENSE-MIT (extension not in --ext list, out of scope)
- rg/UNLICENSE (extension not in --ext list, out of scope)
- rg/benchsuite/benchsuite (excluded, out of scope)
- rg/benchsuite/runs (excluded, out of scope)
- rg/ci/build-and-publish-m2 (extension not in --ext list, out of scope)
- rg/ci/sha256-releases (extension not in --ext list, out of scope)
- rg/ci/test-complete (extension not in --ext list, out of scope)
- rg/ci/ubuntu-install-packages (extension not in --ext list, out of scope)
- rg/ci/utils.sh (extension not in --ext list, out of scope)
- rg/crates/cli/Cargo.toml (extension not in --ext list, out of scope)
- rg/crates/cli/LICENSE-MIT (extension not in --ext list, out of scope)
- rg/crates/cli/UNLICENSE (extension not in --ext list, out of scope)
- rg/crates/core/flags/complete/encodings.sh (extension not in --ext list, out of scope)
- rg/crates/core/flags/complete/rg.zsh (extension not in --ext list, out of scope)
- rg/crates/core/flags/doc/template.long.help (extension not in --ext list, out of scope)
- rg/crates/core/flags/doc/template.rg.1 (extension not in --ext list, out of scope)
- rg/crates/core/flags/doc/template.short.help (extension not in --ext list, out of scope)
- rg/crates/globset/COPYING (extension not in --ext list, out of scope)
- rg/crates/globset/Cargo.toml (extension not in --ext list, out of scope)
- rg/crates/globset/LICENSE-MIT (extension not in --ext list, out of scope)
- rg/crates/globset/UNLICENSE (extension not in --ext list, out of scope)
- rg/crates/grep/COPYING (extension not in --ext list, out of scope)
- rg/crates/grep/Cargo.toml (extension not in --ext list, out of scope)
- rg/crates/grep/LICENSE-MIT (extension not in --ext list, out of scope)
- rg/crates/grep/UNLICENSE (extension not in --ext list, out of scope)
- rg/crates/ignore/COPYING (extension not in --ext list, out of scope)
- rg/crates/ignore/Cargo.toml (extension not in --ext list, out of scope)
- rg/crates/ignore/LICENSE-MIT (extension not in --ext list, out of scope)
- rg/crates/ignore/UNLICENSE (extension not in --ext list, out of scope)
- rg/crates/ignore/tests/gitignore\_matched\_path\_or\_any\_parents\_tests.gitignore (excluded, out of scope)
- rg/crates/ignore/tests/gitignore\_matched\_path\_or\_any\_parents\_tests.rs (excluded, out of scope)
- rg/crates/matcher/Cargo.toml (extension not in --ext list, out of scope)
- rg/crates/matcher/LICENSE-MIT (extension not in --ext list, out of scope)
- rg/crates/matcher/UNLICENSE (extension not in --ext list, out of scope)
- rg/crates/matcher/tests/test\_matcher.rs (excluded, out of scope)
- rg/crates/matcher/tests/tests.rs (excluded, out of scope)
- rg/crates/matcher/tests/util.rs (excluded, out of scope)
- rg/crates/pcre2/Cargo.toml (extension not in --ext list, out of scope)
- rg/crates/pcre2/LICENSE-MIT (extension not in --ext list, out of scope)
- rg/crates/pcre2/UNLICENSE (extension not in --ext list, out of scope)
- rg/crates/printer/Cargo.toml (extension not in --ext list, out of scope)
- rg/crates/printer/LICENSE-MIT (extension not in --ext list, out of scope)
- rg/crates/printer/UNLICENSE (extension not in --ext list, out of scope)
- rg/crates/regex/Cargo.toml (extension not in --ext list, out of scope)
- rg/crates/regex/LICENSE-MIT (extension not in --ext list, out of scope)
- rg/crates/regex/UNLICENSE (extension not in --ext list, out of scope)
- rg/crates/searcher/Cargo.toml (extension not in --ext list, out of scope)
- rg/crates/searcher/LICENSE-MIT (extension not in --ext list, out of scope)
- rg/crates/searcher/UNLICENSE (extension not in --ext list, out of scope)
- rg/pkg/brew/ripgrep-bin.rb (extension not in --ext list, out of scope)
- rg/pkg/windows/Manifest.xml (extension not in --ext list, out of scope)
- rg/rustfmt.toml (extension not in --ext list, out of scope)
- rg/scripts/copy-examples (extension not in --ext list, out of scope)
- rg/tests/binary.rs (excluded, out of scope)
- rg/tests/data (excluded, out of scope)
- rg/tests/feature.rs (excluded, out of scope)
- rg/tests/hay.rs (excluded, out of scope)
- rg/tests/json.rs (excluded, out of scope)
- rg/tests/macros.rs (excluded, out of scope)
- rg/tests/misc.rs (excluded, out of scope)
- rg/tests/multiline.rs (excluded, out of scope)
- rg/tests/regression.rs (excluded, out of scope)
- rg/tests/tests.rs (excluded, out of scope)
- rg/tests/util.rs (excluded, out of scope)

## What this proves

Code checked every quote against the cited lines, and checked that every place the terms occur is covered by a passing quote that holds the term on that line. It does not prove Savant's stances are right: `asserts`, `denies` and `unrelated` are Savant's reading. It also cannot see a mention that uses none of the terms unless Savant reports it.
