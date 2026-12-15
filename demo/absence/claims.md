# Absence demo: negative claims about ripgrep 14.1.1

Each claim says something appears nowhere in ripgrep's docs and code.
Run with `--dry-run` first to see where its terms occur.

## A1 No document says --no-encoding turns off text decoding
terms: no-encoding

## A2 Nothing describes -w as wrapping the pattern in \b(?:...)\b
terms: \b(?: | word-regexp

## A3 No document says ripgrep follows symbolic links by default
terms: symlink | symlinks | symbolic link | symbolic links | --follow

## A4 Nothing says ripgrep searches hidden files by default
terms: hidden files | --hidden
