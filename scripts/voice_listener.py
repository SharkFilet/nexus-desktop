#!/usr/bin/env python3
"""Offline Vosk voice command & wake-word listener for Nexus Desktop.

Emits JSON lines on stdout:
  {"type": "ready"}
  {"type": "wake", "text": "..."}
  {"type": "transcript", "text": "..."}
  {"type": "error", "text": "..."}
"""
from __future__ import annotations

import argparse
import json
import signal
import subprocess
import sys
import time


def emit(kind: str, text: str = "") -> None:
    payload = {"type": kind}
    if text:
        payload["text"] = text
    sys.stdout.write(json.dumps(payload) + "\n")
    sys.stdout.flush()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--model", required=True, help="Path to Vosk model directory")
    parser.add_argument("--wake-word", default="nexus", help="Wake word for continuous mode")
    parser.add_argument("--mode", choices=["wake", "once"], default="once")
    parser.add_argument("--input", choices=["pw-record", "arecord"], default="pw-record")
    parser.add_argument("--device", default="", help="Optional PipeWire/ALSA input device name")
    parser.add_argument("--rate", type=int, default=16000)
    args = parser.parse_args()

    try:
        from vosk import KaldiRecognizer, Model, SetLogLevel
    except ImportError as exc:
        emit("error", f"vosk not installed: {exc}")
        return 1

    SetLogLevel(-1)
    try:
        model = Model(args.model)
    except Exception as exc:
        emit("error", f"Failed to load Vosk model at {args.model}: {exc}")
        return 1

    rec = KaldiRecognizer(model, args.rate)
    wake = args.wake_word.strip().lower()

    target_device = args.device.strip()
    if args.input == "pw-record":
        if not target_device:
            try:
                out = subprocess.check_output(
                    ["pactl", "list", "short", "sources"],
                    text=True,
                    stderr=subprocess.DEVNULL,
                )
                for line in out.splitlines():
                    cols = line.split("\t")
                    if len(cols) >= 2 and ".monitor" not in cols[1]:
                        target_device = cols[1].strip()
                        break
            except Exception:
                pass
            if not target_device:
                emit(
                    "error",
                    "No physical microphone detected. Connect a mic or switch Voice off in settings.",
                )
                return 1
        cmd = [
            "pw-record",
            "--target",
            target_device,
            "--rate", str(args.rate),
            "--channels", "1",
            "--format", "s16",
            "-",
        ]
    else:
        cmd = [
            "arecord",
            "-q",
            "-f", "S16_LE",
            "-r", str(args.rate),
            "-c", "1",
            "-t", "raw",
        ]
        if target_device:
            cmd.extend(["-D", target_device])
        cmd.append("-")

    try:
        proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    except FileNotFoundError:
        emit("error", f"Audio capture binary not found: {cmd[0]}")
        return 1

    stop_flag = False

    def _stop(_sig, _frame):
        nonlocal stop_flag
        stop_flag = True

    signal.signal(signal.SIGTERM, _stop)
    signal.signal(signal.SIGINT, _stop)

    emit("ready")
    armed_until = 0.0
    started_at = time.monotonic()

    try:
        assert proc.stdout is not None
        while not stop_flag:
            data = proc.stdout.read(4000)
            if not data:
                break
            if args.mode == "once" and time.monotonic() - started_at > 15.0:
                partial = json.loads(rec.FinalResult()).get("text", "").strip()
                if partial:
                    emit("transcript", partial)
                break

            if rec.AcceptWaveform(data):
                res = json.loads(rec.Result())
                text = (res.get("text") or "").strip()
                if not text:
                    continue
                if args.mode == "once":
                    emit("transcript", text)
                    break

                low = text.lower()
                now = time.monotonic()
                if wake and wake in low:
                    idx = low.find(wake)
                    after = text[idx + len(wake):].strip(" ,.:;!?")
                    if after:
                        emit("transcript", after)
                        armed_until = 0.0
                    else:
                        armed_until = now + 8.0
                        emit("wake", wake)
                elif now <= armed_until:
                    emit("transcript", text)
                    armed_until = 0.0
            elif args.mode == "wake" and wake:
                part = json.loads(rec.PartialResult()).get("partial", "").strip().lower()
                if wake in part and time.monotonic() > armed_until:
                    emit("wake", wake)
                    armed_until = time.monotonic() + 8.0
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=2)
        except Exception:
            proc.kill()

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
