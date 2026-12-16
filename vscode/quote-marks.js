"use strict";

// Quote marking for the report panel.
//
// This is a faithful port of the presentation helpers in web/app.js, which
// mirror crates/core/src/verify.rs: normalize_whitespace,
// contains_on_token_boundary and strip_line_number_prefixes. It is
// presentation only: a mark never changes a verdict, a count or a check.

const WORD_CHAR = /[\p{Alphabetic}\p{N}]/u;

function isRustWhitespaceCode(code) {
  return (
    (code >= 0x09 && code <= 0x0d) ||
    code === 0x20 ||
    code === 0x85 ||
    code === 0xa0 ||
    code === 0x1680 ||
    (code >= 0x2000 && code <= 0x200a) ||
    code === 0x2028 ||
    code === 0x2029 ||
    code === 0x202f ||
    code === 0x205f ||
    code === 0x3000
  );
}

// Rust's str::lines(): split on \n, drop a trailing \r before a line feed, and
// do not add an empty last line for a final newline. A lone \r stays.
function splitLines(text) {
  const value = typeof text === "string" ? text : String(text === undefined || text === null ? "" : text);
  if (value === "") return [];
  const parts = value.split("\n");
  const endsWithNewline = value.endsWith("\n");
  if (endsWithNewline) parts.pop();
  return parts.map((line, index) => {
    const isLastWithoutNewline = !endsWithNewline && index === parts.length - 1;
    if (!isLastWithoutNewline && line.endsWith("\r")) return line.slice(0, -1);
    return line;
  });
}

function isWordChar(ch) {
  return typeof ch === "string" && ch !== "" && WORD_CHAR.test(ch);
}

function codePointBefore(text, index) {
  if (index <= 0) return "";
  const low = text.charCodeAt(index - 1);
  if (low >= 0xdc00 && low <= 0xdfff && index >= 2) {
    const high = text.charCodeAt(index - 2);
    if (high >= 0xd800 && high <= 0xdbff) return text.slice(index - 2, index);
  }
  return text.slice(index - 1, index);
}

function codePointAfter(text, index) {
  if (index >= text.length) return "";
  const first = text.charCodeAt(index);
  if (first >= 0xd800 && first <= 0xdbff && index + 1 < text.length) {
    const low = text.charCodeAt(index + 1);
    if (low >= 0xdc00 && low <= 0xdfff) return text.slice(index, index + 2);
  }
  return text.slice(index, index + 1);
}

// Rust's normalize_whitespace, keeping where each normalized code unit came
// from so a match can be mapped back to raw UTF-16 offsets.
function normalizeWithMap(input) {
  const text = typeof input === "string" ? input : String(input === undefined || input === null ? "" : input);
  let normalized = "";
  const starts = [];
  const ends = [];
  let pendingStart = -1;
  let pendingEnd = -1;
  let index = 0;

  for (const ch of text) {
    const code = ch.codePointAt(0);
    const length = ch.length;
    if (isRustWhitespaceCode(code)) {
      if (normalized.length > 0) {
        if (pendingStart < 0) pendingStart = index;
        pendingEnd = index + length;
      }
    } else {
      if (pendingStart >= 0) {
        normalized += " ";
        starts.push(pendingStart);
        ends.push(pendingEnd);
        pendingStart = -1;
        pendingEnd = -1;
      }
      const rawStart = index;
      normalized += ch;
      for (let offset = 0; offset < length; offset += 1) {
        starts.push(rawStart);
        ends.push(rawStart + length);
      }
    }
    index += length;
  }
  return { text: normalized, starts, ends };
}

function findBoundaryOccurrence(haystack, needle) {
  if (!needle) return -1;
  const chars = Array.from(needle);
  const firstIsWord = isWordChar(chars[0]);
  const lastIsWord = isWordChar(chars[chars.length - 1]);

  let from = 0;
  while (from <= haystack.length - needle.length) {
    const at = haystack.indexOf(needle, from);
    if (at < 0) return -1;
    const before = codePointBefore(haystack, at);
    const after = codePointAfter(haystack, at + needle.length);
    const beforeOk = !firstIsWord || !before || !isWordChar(before);
    const afterOk = !lastIsWord || !after || !isWordChar(after);
    if (beforeOk && afterOk) return at;
    from = at + 1;
  }
  return -1;
}

// [[start, end]] in UTF-16 offsets into rawText, end exclusive, for the first
// token-boundary occurrence of the whitespace-normalized quote.
function markRanges(rawText, quote) {
  const haystack = normalizeWithMap(rawText);
  const needle = normalizeWithMap(quote).text;
  if (!needle) return [];

  const at = findBoundaryOccurrence(haystack.text, needle);
  if (at < 0) return [];
  const last = at + needle.length - 1;
  const start = haystack.starts[at];
  const end = haystack.ends[last];
  if (!Number.isInteger(start) || !Number.isInteger(end) || end <= start) return [];
  return [[start, end]];
}

function stripLineNumberPrefixes(quote) {
  const lines = String(quote === undefined || quote === null ? "" : quote).split("\n");
  let stripped = false;
  const out = lines.map((line) => {
    const tab = line.indexOf("\t");
    if (tab > 0) {
      const prefix = line.slice(0, tab);
      if (/^[0-9]+$/.test(prefix)) {
        stripped = true;
        return line.slice(tab + 1);
      }
    }
    return line;
  });
  return { quote: out.join("\n"), stripped };
}

function citedBlock(fileText, lineStart, lineEnd, quote, strippedLineNumbers) {
  const lines = splitLines(fileText);
  if (!Number.isInteger(lineStart) || !Number.isInteger(lineEnd)) return null;
  if (!(lineStart >= 1 && lineStart <= lineEnd && lineEnd <= lines.length)) return null;
  // The core refuses a range wider than 40 lines past its start (41 in all).
  if (lineEnd - lineStart > 40) return null;

  const cited = lines.slice(lineStart - 1, lineEnd);
  let wanted = typeof quote === "string" ? quote : "";
  if (strippedLineNumbers) wanted = stripLineNumberPrefixes(wanted).quote;

  const rawText = cited.join("\n");
  const ranges = markRanges(rawText, wanted);

  let offset = 0;
  const outLines = cited.map((line, index) => {
    const lineStartOffset = offset;
    const lineEndOffset = offset + line.length;
    const local = [];
    for (const [rangeStart, rangeEnd] of ranges) {
      const from = Math.max(rangeStart, lineStartOffset);
      const to = Math.min(rangeEnd, lineEndOffset);
      if (to > from) local.push([from - lineStartOffset, to - lineStartOffset]);
    }

    const segments = [];
    if (line.length > 0) {
      let cursor = 0;
      for (const [start, end] of local) {
        if (start > cursor) segments.push({ text: line.slice(cursor, start), marked: false });
        if (end > start) segments.push({ text: line.slice(start, end), marked: true });
        cursor = Math.max(cursor, end);
      }
      if (cursor < line.length) segments.push({ text: line.slice(cursor), marked: false });
    }

    offset = lineEndOffset + 1;
    return { number: lineStart + index, segments };
  });

  return { start_line: lineStart, marked: ranges.length > 0, lines: outLines };
}

module.exports = {
  splitLines,
  markRanges,
  stripLineNumberPrefixes,
  citedBlock,
};

