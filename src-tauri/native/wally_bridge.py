#!/usr/bin/env python3
# Copyright (c) 2026-27 tectune.in. All rights reserved.
# SPDX-License-Identifier: AGPL-3.0-only OR LicenseRef-Billify-Commercial
"""
Wally model bridge.

Development integration for on-device Gemma 4 through LiteRT-LM.

Rust spawns this once per session and speaks newline-delimited JSON over
stdin/stdout. Stdio is deliberate: no port is opened, no HTTP surface exists,
and the webview CSP (`connect-src 'self' ipc:`) stays untouched.

Protocol
--------
Request (one line):
    {"id": "...", "prompt": "...", "system": "...", "max_tokens": 512,
     "locale": "en", "history": [{"role": "user"|"assistant", "text": "..."}]}

Response lines:
    {"id": "...", "type": "ready", "model": "gemma-4-e2b", "backend": "cpu"}
    {"id": "...", "type": "reasoning", "delta": "..."}
    {"id": "...", "type": "text", "delta": "..."}
    {"id": "...", "type": "done", "output_tokens": 42, "latency_ms": 812}
    {"id": "...", "type": "error", "code": "AI_UNAVAILABLE", "message": "..."}

The model is loaded once, on the first request, and kept for the process
lifetime. Loading is the expensive step; inference is then repeated cheaply.
"""

import json
import os
import sys
import time


def emit(payload):
    """Write one protocol line and flush so Rust sees it immediately."""
    sys.stdout.write(json.dumps(payload, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def fail(request_id, code, message):
    emit({"id": request_id, "type": "error", "code": code, "message": message})


def main():
    model_path = None
    max_num_tokens = 8192

    # Configuration comes from argv so no environment variable can redirect a
    # shipped build; Rust passes exactly the verified file it recorded.
    for index, arg in enumerate(sys.argv[1:]):
        if arg == "--model" and index + 2 <= len(sys.argv) - 1:
            model_path = sys.argv[index + 2]
        elif arg == "--max-tokens" and index + 2 <= len(sys.argv) - 1:
            try:
                max_num_tokens = int(sys.argv[index + 2])
            except ValueError:
                pass

    if not model_path or not os.path.isfile(model_path):
        fail("", "AI_MODEL_MISSING", "The model file was not found.")
        return

    try:
        import litert_lm
    except Exception:
        fail(
            "",
            "AI_UNAVAILABLE",
            "The LiteRT-LM runtime is not installed for this Python environment.",
        )
        return

    engine = None
    conversation = None

    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            request = json.loads(line)
        except json.JSONDecodeError:
            continue

        request_id = request.get("id", "")
        prompt = (request.get("prompt") or "").strip()
        if not prompt:
            fail(request_id, "INVALID_INPUT", "The message was empty.")
            continue

        started = time.monotonic()

        try:
            if engine is None:
                held = os.environ.get("BILLIFY_LITERT_BACKEND", "cpu").lower()
                backend = (
                    litert_lm.Backend.GPU()
                    if held == "gpu"
                    else litert_lm.Backend.CPU()
                )
                # Compiled-graph cache beside the weights. LiteRT-LM requires
                # the directory to already exist; it does not create it.
                cache_dir = os.path.join(os.path.dirname(model_path), "cache")
                os.makedirs(cache_dir, exist_ok=True)
                engine = litert_lm.Engine(
                    model_path=model_path,
                    backend=backend,
                    max_num_tokens=max_num_tokens,
                    cache_dir=cache_dir,
                )
                emit(
                    {
                        "id": request_id,
                        "type": "ready",
                        "model": os.path.basename(model_path),
                        "backend": held,
                    }
                )

            system = request.get("system") or None
            # Rebuild the conversation per turn: the prompt already carries the
            # history from Rust, so a fresh session avoids duplicated context.
            conversation = engine.create_conversation(
                messages=None,
                system_message=system,
                max_output_tokens=int(request.get("max_tokens") or 512),
            )

            # The synchronous call is used deliberately: it was verified
            # end-to-end on this runtime, and a chat reply is short enough that
            # chunk-level streaming buys little over one emit per message.
            reply = conversation.send_message(prompt)
            channels = getattr(reply, "channels", None) or {}
            thought = ""
            if isinstance(channels, dict):
                thought = "".join(
                    value if isinstance(value, str) else "".join(value or [])
                    for value in channels.get("thought") or []
                )
            contents = getattr(reply, "contents", None)
            text = str(contents) if contents is not None else ""
            if thought:
                emit({"id": request_id, "type": "reasoning", "delta": thought})
            if text:
                # Split for a streaming-looking UI without changing semantics.
                for start_index in range(0, len(text), 48):
                    emit(
                        {
                            "id": request_id,
                            "type": "text",
                            "delta": text[start_index : start_index + 48],
                        }
                    )
            streamed = len(text)

            emit(
                {
                    "id": request_id,
                    "type": "done",
                    # chars→tokens is an estimate; Rust records its own timing.
                    "output_tokens": max(1, streamed // 4) if streamed else 0,
                    "latency_ms": int((time.monotonic() - started) * 1000),
                }
            )
        except Exception as error:  # noqa: BLE001 - the protocol needs a code
            fail(request_id, "INTERNAL", str(error)[:200])
        finally:
            if conversation is not None:
                try:
                    conversation.close()
                except Exception:
                    pass
                conversation = None


if __name__ == "__main__":
    main()
