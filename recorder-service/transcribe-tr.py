#!/usr/bin/env python3
"""Turkish D&D session transcription adapter for Huddle recorder-service.

Invoked by recorder-service/src/server.js as:
    transcribe-tr.py <session.webm> <subtitles.vtt.part>

Writes WebVTT subtitles to <subtitles.vtt.part> and also writes a clean
timestamped plain-text transcript to <session-dir>/transcript.txt.
"""

import os
import sys
from pathlib import Path
from faster_whisper import WhisperModel


def fmt_vtt(seconds: float) -> str:
    ms = max(0, int(round(seconds * 1000)))
    hours, rem = divmod(ms, 3_600_000)
    minutes, rem = divmod(rem, 60_000)
    secs, millis = divmod(rem, 1_000)
    return f"{hours:02d}:{minutes:02d}:{secs:02d}.{millis:03d}"


def fmt_txt(seconds: float) -> str:
    total = max(0, int(seconds))
    hours, rem = divmod(total, 3600)
    minutes, secs = divmod(rem, 60)
    return f"{hours:02d}:{minutes:02d}:{secs:02d}" if hours else f"{minutes:02d}:{secs:02d}"


def main() -> int:
    if len(sys.argv) != 3:
        sys.stderr.write("Usage: transcribe-tr.py <input-media> <output-vtt>\n")
        return 2

    input_path = sys.argv[1]
    output_vtt = Path(sys.argv[2])
    session_dir = output_vtt.parent
    output_txt = session_dir / "transcript.txt"
    output_txt_part = session_dir / "transcript.txt.part"

    # Hours of speech on a 2-core host: run behind the live capture and Hoffle itself.
    try:
        os.nice(int(os.environ.get("WHISPER_NICE", "19")))
    except (OSError, ValueError):
        pass

    model_name = os.environ.get("WHISPER_MODEL", "small")
    language = os.environ.get("WHISPER_LANGUAGE", "tr")
    cache_dir = os.environ.get("WHISPER_CACHE_DIR") or None
    threads = max(1, int(os.environ.get("WHISPER_THREADS", "2")))

    model = WhisperModel(
        model_name,
        device="cpu",
        compute_type="int8",
        cpu_threads=threads,
        download_root=cache_dir,
    )

    segments, _info = model.transcribe(
        input_path,
        language=language,
        beam_size=5,
        vad_filter=True,
        vad_parameters={"min_silence_duration_ms": 600},
        condition_on_previous_text=True,
    )

    vtt_lines = ["WEBVTT", ""]
    txt_lines = []

    for seg in segments:
        text = seg.text.strip()
        if not text:
            continue
        vtt_lines.append(f"{fmt_vtt(seg.start)} --> {fmt_vtt(seg.end)}")
        vtt_lines.append(text)
        vtt_lines.append("")
        txt_lines.append(f"[{fmt_txt(seg.start)}] {text}")

    output_vtt.write_text("\n".join(vtt_lines) + "\n", encoding="utf-8")
    if txt_lines:
        output_txt_part.write_text("\n".join(txt_lines) + "\n", encoding="utf-8")
        output_txt_part.replace(output_txt)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
