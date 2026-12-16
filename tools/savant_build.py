#!/usr/bin/env python3
"""Ask Savant to write code, and keep an honest log of every exchange.

Usage:
    python3 -I tools/savant_build.py <prompt.md> [--context FILE ...] [--apply]

* Reads SUBQ_API_KEY from the environment. Never prints or logs it.
* Sends the prompt (plus any --context files, inlined with their paths) to
  subq-savant-1.4 via the OpenAI-compatible Chat Completions endpoint.
* Writes savant-log/NNN-<slug>.json (request, response, usage, timing) and
  savant-log/NNN-<slug>.md (human-readable).
* With --apply, writes every file block in the reply to disk. A file block is:

      === FILE: relative/path ===
      ...contents...
      === END FILE ===

  Paths must be relative, inside the repo, and free of "..".

Standard library only, so it runs with no install or build step.
"""
import argparse
import datetime as dt
import json
import os
import re
import sys
import time
import urllib.error
import urllib.request

API_URL = "https://api.subq.ai/v1/chat/completions"
MODEL = "subq-savant-1.4"
REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
LOG_DIR = os.path.join(REPO, "savant-log")
MAX_REPLY_BYTES = 64 * 1024 * 1024
FILE_RE = re.compile(r"^=== FILE: (?P<path>[^\n]+?)(?: ===)?[ \t]*\n(?P<body>.*?)^=== END FILE ===[ \t]*$", re.S | re.M)
HEADER_RE = re.compile(r"^=== FILE: ", re.M)

SYSTEM = (
    "You are Savant, writing production code for an open-source Rust project. "
    "Return each file you write as a block that starts with a line "
    "'=== FILE: <relative path> ===' and ends with a line '=== END FILE ==='. "
    "Write complete files, never fragments or placeholders. Outside file blocks, "
    "keep notes short."
)


CONTINUE = (
    "Your reply above was cut off by the server's 30-minute limit, mid-file. Continue it "
    "from exactly the next character after the last one shown: do not repeat anything "
    "already written, do not restart the file, and do not add any preamble. Finish every "
    "file block you planned, with the same rules as before."
)


def next_log_index():
    os.makedirs(LOG_DIR, exist_ok=True)
    nums = [int(n[:3]) for n in os.listdir(LOG_DIR) if n[:3].isdigit()]
    return max(nums, default=0) + 1


def safe_path(rel):
    rel = rel.strip()
    if not rel or rel.startswith("/") or ".." in rel.split("/") or "\\" in rel:
        raise ValueError(f"refusing unsafe path from model: {rel!r}")
    full = os.path.normpath(os.path.join(REPO, rel))
    if not full.startswith(REPO + os.sep):
        raise ValueError(f"refusing path outside repo: {rel!r}")
    if rel.startswith(".git/") or rel.startswith("savant-log/"):
        raise ValueError(f"refusing protected path: {rel!r}")
    return full


def read_stream(resp, started, timing, progress_path):
    """Assemble an SSE chat-completion stream into one completion-shaped dict.

    Writes a one-line progress file every few seconds so a long call can be
    watched, and records time to first reasoning token and first content token.
    """
    content, reasoning, finish, usage, meta = [], [], None, {}, {}
    n_bytes, last_note = 0, 0.0
    for raw_line in resp:
        n_bytes += len(raw_line)
        if n_bytes > MAX_REPLY_BYTES:
            raise SystemExit("Stream exceeded the size cap; stopping.")
        line = raw_line.decode("utf-8", "replace").strip()
        if not line.startswith("data:"):
            continue
        data = line[5:].strip()
        if data == "[DONE]":
            break
        try:
            chunk = json.loads(data)
        except json.JSONDecodeError:
            continue
        meta.setdefault("id", chunk.get("id"))
        meta.setdefault("model", chunk.get("model"))
        if chunk.get("usage"):
            usage = chunk["usage"]
        for choice in chunk.get("choices") or []:
            delta = choice.get("delta") or {}
            now = round(time.time() - started, 2)
            if delta.get("reasoning"):
                if timing["first_reasoning_s"] is None:
                    timing["first_reasoning_s"] = now
                reasoning.append(delta["reasoning"])
            if delta.get("content"):
                if timing["first_content_s"] is None:
                    timing["first_content_s"] = now
                content.append(delta["content"])
            if choice.get("finish_reason"):
                finish = choice["finish_reason"]
        if time.time() - last_note > 3:
            last_note = time.time()
            with open(progress_path, "w", encoding="utf-8") as f:
                f.write(f"t={time.time() - started:.0f}s reasoning_chars={sum(map(len, reasoning))} "
                        f"content_chars={sum(map(len, content))}\n")
    return {
        **meta,
        "object": "chat.completion (assembled from stream)",
        "choices": [{"index": 0, "finish_reason": finish,
                     "message": {"role": "assistant", "content": "".join(content),
                                 "reasoning": "".join(reasoning)}}],
        "usage": usage,
    }


def apply_blocks(content):
    """Write every file block in a reply. Warn loudly if any header was not applied."""
    written = []
    for m in FILE_RE.finditer(content):
        full = safe_path(m.group("path"))
        os.makedirs(os.path.dirname(full), exist_ok=True)
        with open(full, "w", encoding="utf-8") as f:
            f.write(m.group("body"))
        written.append(os.path.relpath(full, REPO))
    headers = len(HEADER_RE.findall(content))
    if headers != len(written):
        print(f"WARNING: reply has {headers} file headers but {len(written)} files were written; "
              "check the log for a malformed block.")
    return written


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("prompt", nargs="?")
    ap.add_argument("--context", action="append", default=[])
    ap.add_argument("--apply", action="store_true")
    ap.add_argument("--effort", default="high", choices=["low", "high", "max"])
    ap.add_argument("--from-log", help="re-extract files from a saved savant-log/NNN-*.json; no API call")
    ap.add_argument("--continue-log", help="resume a reply cut off mid-stream: resend the same request with "
                    "the partial reply as the assistant's turn and ask Savant to go on from the last character")
    args = ap.parse_args()

    if args.from_log:
        with open(args.from_log, encoding="utf-8") as f:
            rec = json.load(f)
        content = rec.get("stitched_content") or rec["response"]["choices"][0]["message"]["content"]
        written = apply_blocks(content)
        print("re-extracted from log (no API call): " + ", ".join(written))
        return
    prior = None
    if args.continue_log:
        with open(args.continue_log, encoding="utf-8") as f:
            prior = json.load(f)
        if prior["response"]["choices"][0].get("finish_reason") == "stop":
            sys.exit("That reply finished cleanly; there is nothing to continue.")
        args.prompt = args.prompt or prior["prompt_file"]
        args.context = args.context or prior["context_files"]
    if not args.prompt:
        ap.error("prompt is required unless --from-log is given")

    key = os.environ.get("SUBQ_API_KEY", "")
    if not key:
        sys.exit("SUBQ_API_KEY is not set. Stopping: no Savant call was made.")

    with open(args.prompt, encoding="utf-8") as f:
        prompt = f.read()
    parts = [prompt]
    for path in args.context:
        with open(path, encoding="utf-8") as f:
            rel = os.path.relpath(os.path.abspath(path), REPO)
            parts.append(f"\n\n=== CONTEXT FILE: {rel} ===\n{f.read()}\n=== END CONTEXT FILE ===")
    user = "".join(parts)
    messages = [{"role": "system", "content": SYSTEM}, {"role": "user", "content": user}]
    partial = ""
    if prior:
        # Resend the original request unchanged, then the cut-off reply and one
        # plain instruction, so the stitched reply reads as one answer.
        messages = list(prior["request"]["messages"])
        partial = (prior.get("stitched_content")
                   or prior["response"]["choices"][0]["message"]["content"])
        messages.append({"role": "assistant", "content": partial})
        messages.append({"role": "user", "content": CONTINUE})

    body = {
        "model": MODEL,
        "messages": messages,
        "reasoning_effort": args.effort,
        "stream": True,
        "stream_options": {"include_usage": True},
    }
    req = urllib.request.Request(
        API_URL,
        data=json.dumps(body, allow_nan=False).encode(),
        headers={"Authorization": "Bearer " + key, "Content-Type": "application/json"},
        method="POST",
    )
    started = time.time()
    timing = {"first_reasoning_s": None, "first_content_s": None}
    progress_path = os.path.join(LOG_DIR, "in-progress.txt")
    os.makedirs(LOG_DIR, exist_ok=True)
    try:
        with urllib.request.urlopen(req, timeout=1800) as resp:
            status = resp.status
            reply = read_stream(resp, started, timing, progress_path)
    except urllib.error.HTTPError as e:
        raw, status = e.read(MAX_REPLY_BYTES + 1), e.code
        try:
            reply = json.loads(raw)
        except json.JSONDecodeError:
            reply = {"unparsed_body": raw.decode("utf-8", "replace")}
    elapsed = round(time.time() - started, 1)
    if os.path.exists(progress_path):
        os.remove(progress_path)
    reply["timing"] = {**timing, "total_s": elapsed}

    idx = next_log_index()
    slug = re.sub(r"[^a-z0-9]+", "-", os.path.splitext(os.path.basename(args.prompt))[0].lower()).strip("-")
    if prior:
        slug += "-continued"
    stem = os.path.join(LOG_DIR, f"{idx:03d}-{slug}")
    record = {
        "when_utc": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "endpoint": API_URL,
        "http_status": status,
        "elapsed_seconds": elapsed,
        "prompt_file": os.path.relpath(os.path.abspath(args.prompt), REPO),
        "context_files": [os.path.relpath(os.path.abspath(p), REPO) for p in args.context],
        "request": body,
        "response": reply,
    }
    if prior:
        record["continues"] = os.path.relpath(os.path.abspath(args.continue_log), REPO)
    with open(stem + ".json", "w", encoding="utf-8") as f:
        json.dump(record, f, indent=2, ensure_ascii=False, allow_nan=False)

    content, finish = "", "none"
    try:
        choice = reply["choices"][0]
        content = choice["message"].get("content") or ""
        finish = choice.get("finish_reason")
    except (KeyError, IndexError, TypeError):
        pass
    usage = reply.get("usage", {}) if isinstance(reply, dict) else {}
    if prior:
        content = partial + content
        record["stitched_content"] = content
        with open(stem + ".json", "w", encoding="utf-8") as f:
            json.dump(record, f, indent=2, ensure_ascii=False, allow_nan=False)

    written = []
    if args.apply and status == 200 and finish == "stop":
        written = apply_blocks(content)
    elif args.apply:
        print(f"NOT APPLIED: reply did not finish cleanly (http={status}, finish={finish}). "
              "Nothing was written; inspect the log, then use --from-log to apply on purpose.")

    with open(stem + ".md", "w", encoding="utf-8") as f:
        f.write(f"# Savant exchange {idx:03d}: {slug}\n\n")
        f.write(f"- When (UTC): {record['when_utc']}\n- Model: {MODEL}\n- HTTP: {status}\n")
        f.write(f"- Seconds: {elapsed}\n- finish_reason: {finish}\n- Usage: `{json.dumps(usage)}`\n")
        f.write(f"- Timing: `{json.dumps(reply.get('timing', {}))}`\n")
        f.write(f"- Files written from reply: {', '.join(written) or 'none'}\n\n")
        f.write("## Prompt\n\n" + prompt + "\n\n")
        if args.context:
            f.write("Context files sent: " + ", ".join(record["context_files"]) + "\n\n")
        f.write("## Reply\n\n" + content + "\n")

    print(f"log: {os.path.relpath(stem, REPO)}.{{json,md}}  http={status}  finish={finish}  "
          f"seconds={elapsed}  usage={json.dumps(usage)}")
    # Reasoning tokens are not streamed as they are produced, so the only honest
    # throughput figure is total output tokens over total wall time.
    t = reply.get("timing", {})
    out_tok = (usage or {}).get("completion_tokens") or 0
    reasoning_tok = ((usage or {}).get("completion_tokens_details") or {}).get("reasoning_tokens") or 0
    if out_tok and elapsed > 0:
        print(f"speed: {out_tok} output tokens ({reasoning_tok} reasoning) in {elapsed:.0f}s wall = "
              f"{out_tok / elapsed:.0f} tok/s overall; first visible token at {t.get('first_content_s')}s")
    if written:
        print("wrote: " + ", ".join(written))
    if status != 200 or finish != "stop":
        print("WARNING: call did not finish cleanly; review the log before trusting the reply.")
        sys.exit(2)


if __name__ == "__main__":
    main()
