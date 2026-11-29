#!/usr/bin/env python3
"""Hoffle Oracle Prep Worker — lightweight spare-CPU tasks on Oracle.

Handles 5 background jobs on idle CPU (paused on failover):
  1. music_lufs     : EBU R128 LUFS, true peak, intro/outro silence trim, 64-bin waveform peaks
  2. music_clusters : CLAP embedding top-10 similar tracks + K-means vibe clusters
  3. bard_loops     : Seamless crossfaded Opus loops of the bard's ambience recordings
  4. dnd_rag        : Turkish+English hybrid char-ngram/token search index over
                      campaign_notes, world_locations, and Oracle session transcripts
  5. backup_verify  : Daily restore check: unpack the newest backup's SQLite files, integrity_check them

Writes /work/status.json and /work/summary.json for oracle.hoffle.online.
"""

import hashlib
import json
import math
import os
import re
import shutil
import sqlite3
import subprocess
import tarfile
import time
import unicodedata
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path
import numpy as np

WORK = Path(os.environ.get("PREP_WORK_DIR", "/work"))
INBOX = WORK / "inbox"
OUTBOX = WORK / "outbox"
RECORDER_DATA = Path(os.environ.get("RECORDER_DATA_DIR", "/recorder-data"))
BACKUP_DIR = Path(os.environ.get("BACKUP_DIR", "/backups"))
STATUS_PATH = WORK / "status.json"
SUMMARY_PATH = WORK / "summary.json"
STOP_PATH = WORK / "STOP"
FFMPEG = os.environ.get("FFMPEG_EXECUTABLE", "ffmpeg")


def log(*parts):
    ts = datetime.now(timezone.utc).strftime("%H:%M:%S")
    print(f"[prep {ts}]", *parts, flush=True)


def atomic_json(path: Path, data: dict):
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(".json.tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    tmp.replace(path)


def counts() -> dict:
    return {
        "music_lufs": len(list((OUTBOX / "music_lufs").glob("*.json"))) if (OUTBOX / "music_lufs").exists() else 0,
        "music_clusters": 1 if (OUTBOX / "music_clusters.json").exists() else 0,
        "bard_loops": len(list((OUTBOX / "bard_loops").glob("*.ogg"))) if (OUTBOX / "bard_loops").exists() else 0,
        "dnd_rag_docs": _rag_doc_count(),
        "backup_verify": _load_json(OUTBOX / "backup_verify.json"),
    }


def _load_json(path: Path) -> dict | None:
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except Exception:
        return None


def _rag_doc_count() -> int:
    idx = _load_json(OUTBOX / "dnd_rag" / "meta.json")
    return int(idx.get("doc_count", 0)) if idx else 0


def write_status(state: str, task: str | None = None, detail: str | None = None):
    c = counts()
    payload = {
        "state": state,
        "at": int(time.time()),
        "task": task,
        "detail": detail,
        "counts": c,
    }
    atomic_json(STATUS_PATH, payload)
    atomic_json(SUMMARY_PATH, {
        "updated_at": datetime.now(timezone.utc).isoformat(),
        "counts": c,
    })


# ── 1. Music LUFS + Silence Trim + 64-bin Waveform Peaks ────────────────────

def analyze_music_track(audio_path: Path, meta: dict) -> dict:
    # Single FFmpeg pass for EBU R128 + silencedetect
    cmd = [
        FFMPEG, "-hide_banner", "-nostats", "-i", str(audio_path),
        "-af", "ebur128=peak=true,silencedetect=noise=-42dB:d=0.4",
        "-f", "null", "-",
    ]
    res = subprocess.run(cmd, capture_output=True, text=True, timeout=90)
    stderr = res.stderr

    lufs = None
    lra = None
    true_peak = None
    m_i = re.findall(r"I:\s*(-?\d+(?:\.\d+)?)\s*LUFS", stderr)
    if m_i:
        lufs = float(m_i[-1])
    m_lra = re.findall(r"LRA:\s*(\d+(?:\.\d+)?)\s*LU", stderr)
    if m_lra:
        lra = float(m_lra[-1])
    m_tp = re.findall(r"Peak:\s*(-?\d+(?:\.\d+)?)\s*dBFS", stderr)
    if m_tp:
        true_peak = float(m_tp[-1])

    # Duration from ffmpeg
    duration = None
    m_dur = re.search(r"Duration:\s*(\d+):(\d+):(\d+(?:\.\d+)?)", stderr)
    if m_dur:
        duration = int(m_dur.group(1)) * 3600 + int(m_dur.group(2)) * 60 + float(m_dur.group(3))

    # Intro/outro silence detection
    starts = [float(x) for x in re.findall(r"silence_start:\s*(\d+(?:\.\d+)?)", stderr)]
    ends = [float(x) for x in re.findall(r"silence_end:\s*(\d+(?:\.\d+)?)", stderr)]
    trim_start = 0.0
    if starts and ends and starts[0] < 0.5:
        trim_start = round(ends[0], 2)
    trim_end = round(duration, 2) if duration else None
    if duration and starts:
        last_start = starts[-1]
        if (not ends or last_start > ends[-1]) and (duration - last_start) > 0.5:
            trim_end = round(last_start, 2)

    # 64-bin normalized waveform energy curve via low-rate mono PCM
    pcm = subprocess.run(
        [FFMPEG, "-hide_banner", "-loglevel", "error", "-i", str(audio_path),
         "-ac", "1", "-ar", "4000", "-f", "s16le", "-"],
        capture_output=True, timeout=60,
    ).stdout
    peaks = []
    if len(pcm) >= 128:
        samples = np.frombuffer(pcm, dtype=np.int16).astype(np.float32) / 32768.0
        bins = np.array_split(np.abs(samples), 64)
        rms = np.array([float(np.sqrt(np.mean(b * b))) if len(b) else 0.0 for b in bins], dtype=np.float32)
        mx = float(rms.max()) if len(rms) else 1.0
        if mx > 1e-6:
            rms = rms / mx
        peaks = [round(float(v), 3) for v in rms]

    return {
        "id": meta.get("id") or audio_path.stem,
        "rel_path": meta.get("rel_path") or audio_path.name,
        "duration": round(duration, 2) if duration else None,
        "lufs": lufs,
        "lra": lra,
        "true_peak_db": true_peak,
        "gain_to_minus14_db": round(-14.0 - lufs, 2) if lufs is not None else None,
        "trim_start_sec": trim_start,
        "trim_end_sec": trim_end,
        "peaks": peaks,
        "analyzed_at": datetime.now(timezone.utc).isoformat(),
    }


def process_music_lufs() -> bool:
    music_in = INBOX / "music"
    if not music_in.exists():
        return False
    out_dir = OUTBOX / "music_lufs"
    out_dir.mkdir(parents=True, exist_ok=True)
    jobs = sorted(music_in.glob("*.json"))
    if not jobs:
        return False
    job_file = jobs[0]
    try:
        meta = json.loads(job_file.read_text(encoding="utf-8"))
        audio_path = music_in / meta["audio_file"]
        track_id = meta["id"]
        write_status("working", "music_lufs", meta.get("rel_path", track_id))
        result = analyze_music_track(audio_path, meta)
        atomic_json(out_dir / f"{track_id}.json", result)
        log(f"music_lufs: {track_id} -> {result['lufs']} LUFS, trim {result['trim_start_sec']}..{result['trim_end_sec']}s")
        audio_path.unlink(missing_ok=True)
    except Exception as exc:
        log(f"music_lufs error on {job_file.name}: {exc}")
    finally:
        job_file.unlink(missing_ok=True)
    return True


# ── 2. CLAP Similar Tracks & Automatic Radio Clusters ───────────────────────

def process_music_clusters() -> bool:
    brain_in = INBOX / "brain"
    emb_path = brain_in / "emb.npy"
    ids_path = brain_in / "ids.json"
    if not (emb_path.exists() and ids_path.exists()):
        return False

    stamp = hashlib.sha256(ids_path.read_bytes()).hexdigest()[:16]
    marker = OUTBOX / ".clusters_stamp"
    if marker.exists() and marker.read_text().strip() == stamp:
        return False

    write_status("working", "music_clusters", "CLAP similarity & radio bags")
    emb = np.load(emb_path).astype(np.float32)
    ids = json.loads(ids_path.read_text(encoding="utf-8"))
    songs_meta = _load_json(brain_in / "songs.json") or {}

    if len(emb) != len(ids) or len(ids) < 8:
        marker.write_text(stamp)
        return False

    norms = np.linalg.norm(emb, axis=1, keepdims=True)
    norms = np.where(norms > 1e-6, norms, 1.0)
    unit = emb / norms

    # Top-10 cosine neighbors per track
    sim = unit @ unit.T
    np.fill_diagonal(sim, -2.0)
    neighbors = {}
    for i, tid in enumerate(ids):
        top_idx = np.argsort(sim[i])[-10:][::-1]
        neighbors[tid] = [
            {"id": ids[j], "score": round(float(sim[i, j]), 4)}
            for j in top_idx if sim[i, j] > 0.25
        ]

    # Deterministic K-means++ clustering into 8 vibe radio bags
    k = min(8, max(3, len(ids) // 45))
    rng = np.random.default_rng(42)
    centers = [unit[rng.integers(0, len(ids))]]
    for _ in range(1, k):
        dists = np.min([1.0 - unit @ c for c in centers], axis=0)
        probs = np.maximum(dists, 1e-6)
        probs /= probs.sum()
        centers.append(unit[rng.choice(len(ids), p=probs)])
    centers = np.stack(centers)
    for _ in range(25):
        assign = np.argmax(unit @ centers.T, axis=1)
        for ci in range(k):
            pts = unit[assign == ci]
            if len(pts):
                mean = pts.mean(axis=0)
                n = np.linalg.norm(mean)
                centers[ci] = mean / max(n, 1e-6)

    clusters = []
    for ci in range(k):
        member_idx = np.where(assign == ci)[0]
        if not len(member_idx):
            continue
        # Order members by closeness to cluster center
        scores = unit[member_idx] @ centers[ci]
        order = member_idx[np.argsort(scores)[::-1]]
        track_ids = [ids[j] for j in order]
        sample_titles = [
            (songs_meta.get(tid, {}).get("title") or tid)
            for tid in track_ids[:5]
        ]
        clusters.append({
            "cluster_id": f"vibe-{ci + 1}",
            "size": len(track_ids),
            "sample_titles": sample_titles,
            "tracks": track_ids,
        })

    atomic_json(OUTBOX / "music_clusters.json", {
        "updated_at": datetime.now(timezone.utc).isoformat(),
        "track_count": len(ids),
        "clusters": clusters,
        "neighbors": neighbors,
    })
    marker.write_text(stamp)
    log(f"music_clusters: {len(ids)} tracks -> {len(clusters)} vibe bags + top-10 neighbors")
    return True


# ── 3. D&D Bard Seamless Ambience Loops ─────────────────────────────────────
#
# The bard loops ambience with ffmpeg's -stream_loop, which jumps from the last
# sample back to the first: on a field recording (rain, fire, wind) that is a
# click or a step in the sound every time round. Here the whole recording is
# kept, its tail is crossfaded into its head, and the result wraps without a
# seam. The level is left alone, so the bard's measured loudness (and its gain)
# still fits the file. Jobs come from home (prep_sync.py) keyed by the track's
# path in bard.db; the bard plays <key>.ogg when its source still matches.

def process_bard_loops() -> bool:
    bard_in = INBOX / "bard"
    if not bard_in.exists():
        return False
    out_dir = OUTBOX / "bard_loops"
    out_dir.mkdir(parents=True, exist_ok=True)
    jobs = sorted(bard_in.glob("*.json"))
    if not jobs:
        return False
    job_file = jobs[0]
    src = None
    try:
        meta = json.loads(job_file.read_text(encoding="utf-8"))
        src = bard_in / meta["audio_file"]
        key = meta["key"]
        dst = out_dir / f"{key}.ogg"
        write_status("working", "bard_loops", meta.get("title", key))
        dur_out = subprocess.run(
            ["ffprobe", "-v", "error", "-show_entries", "format=duration",
             "-of", "default=noprint_wrappers=1:nokey=1", str(src)],
            capture_output=True, text=True, timeout=20,
        ).stdout.strip()
        dur = float(dur_out) if dur_out else 0.0
        if dur < 6.0:
            raise ValueError(f"too short to loop ({dur:.1f}s)")
        # Skip a recording's own fade-in/out, then overlap the tail onto the head.
        # Done on the samples (an ffmpeg asplit + acrossfade graph sometimes dropped
        # the blend, or encoded nothing): out = seg[x:], whose last x samples are
        # seg's tail fading out over seg's head fading in. Its last sample is then
        # seg[x - 1] and its first seg[x], so it wraps onto itself.
        if dur > 900:
            raise ValueError(f"too long for a seamless loop ({dur:.0f}s)")
        edge = min(1.0, dur * 0.02)
        rate, channels = 48000, 2
        pcm = subprocess.run(
            [FFMPEG, "-nostdin", "-v", "error", "-ss", f"{edge:.3f}", "-t", f"{dur - 2 * edge:.3f}",
             "-i", str(src), "-ac", str(channels), "-ar", str(rate), "-f", "f32le", "-"],
            capture_output=True, check=True, timeout=120,
        ).stdout
        seg_audio = np.frombuffer(pcm, dtype=np.float32).reshape(-1, channels)
        n = len(seg_audio)
        x = int(min(3.0, n / rate * 0.1) * rate)
        if x < rate // 2:
            raise ValueError("too short to loop")
        t = (np.arange(x, dtype=np.float32) + 0.5) / x
        fade_in = np.sin(t * np.pi / 2)[:, None]
        fade_out = np.cos(t * np.pi / 2)[:, None]
        out = seg_audio[x:].copy()
        out[-x:] = seg_audio[n - x:] * fade_out + seg_audio[:x] * fade_in
        seg, xfade = n / rate, round(x / rate, 2)
        tmp_ogg = dst.with_suffix(".tmp.ogg")
        subprocess.run(
            [FFMPEG, "-nostdin", "-v", "error", "-y", "-f", "f32le", "-ar", str(rate), "-ac", str(channels),
             "-i", "-", "-c:a", "libopus", "-b:a", "128k", str(tmp_ogg)],
            input=np.clip(out, -1.0, 1.0).astype(np.float32).tobytes(), check=True, timeout=300,
        )
        tmp_ogg.replace(dst)
        atomic_json(out_dir / f"{key}.json", {
            "key": key,
            "source_path": meta["source_path"],
            "source_size": meta["source_size"],
            "title": meta.get("title", key),
            "file": dst.name,
            "loop_seconds": round(seg - xfade, 2),
            "crossfade_seconds": xfade,
            "built_at": datetime.now(timezone.utc).isoformat(),
        })
        log(f"bard_loops: {meta.get('title', key)} -> {dst.name} ({seg - xfade:.1f}s, {xfade}s seam)")
    except Exception as exc:
        log(f"bard_loops error on {job_file.name}: {exc}")
    finally:
        if src is not None:
            src.unlink(missing_ok=True)
        job_file.unlink(missing_ok=True)
    return True


# ── 4. D&D Campaign Memory & Turkish Transcript Search Index (RAG) ──────────

#: Bump when _tokenize_tr changes: it is part of the index digest, so the index is rebuilt.
TOKENIZER_VERSION = 2

_FOLD = str.maketrans("ıçğöşüâîû", "icgosuaiu")


def _fold_tr(text: str) -> str:
    """Lower-case and drop Turkish/other accents, the same way for documents and queries.

    "İ" and "I" go first: Python's lower() turns "İ" into "i" plus a combining dot (so
    "İstanbul" used to index as "stanbul") and "I" into "i" (so "IŞIK" became "işik").
    Folding ı/i, ş/s, ğ/g ... also lets a query typed without Turkish letters still match.
    """
    text = unicodedata.normalize("NFKD", text.replace("İ", "i").replace("I", "i").lower())
    text = "".join(ch for ch in text if not unicodedata.combining(ch))
    return text.translate(_FOLD)


def _grams(words: list[str]) -> list[str]:
    grams = []
    for w in words:
        grams.append(w)
        if len(w) >= 5:
            # 4-char prefix + 4-char ngrams help Turkish suffix matching
            grams.append(w[:4])
            for i in range(len(w) - 3):
                grams.append(f"~{w[i:i+4]}")
    return grams


def _tokenize_tr(text: str) -> list[str]:
    return _grams(re.findall(r"[a-z0-9]{2,}", _fold_tr(text)))


def _tokenize_tr_v1(text: str) -> list[str]:
    """The first tokenizer, still used by a D&D companion that has not been restarted.

    Its tokens are indexed too (see process_dnd_rag) so old and new query code both
    find results; drop this once every reader uses _tokenize_tr.
    """
    low = text.lower().replace("İ", "i").replace("I", "ı")
    return _grams(re.findall(r"[a-zçğıöşü0-9]{2,}", low))


def process_dnd_rag() -> bool:
    rag_in = INBOX / "dnd_docs.json"
    docs = []
    if rag_in.exists():
        try:
            docs.extend(json.loads(rag_in.read_text(encoding="utf-8")))
        except Exception:
            pass

    # Also ingest any Turkish session transcripts directly from Oracle's recorder storage!
    if RECORDER_DATA.exists():
        for sess_dir in sorted(RECORDER_DATA.iterdir()):
            if not sess_dir.is_dir() or sess_dir.name.startswith("."):
                continue
            tfile = sess_dir / "transcript.txt"
            if not tfile.exists():
                continue
            text = tfile.read_text(encoding="utf-8", errors="ignore").strip()
            if not text:
                continue
            smeta = _load_json(sess_dir / "session.json") or {}
            st = smeta.get("state") or {}
            title = st.get("title") or sess_dir.name
            # Chunk long transcripts into ~900-char overlapping segments
            lines = text.splitlines()
            chunk, buf_len, chunk_idx = [], 0, 1
            for line in lines:
                chunk.append(line)
                buf_len += len(line)
                if buf_len >= 900:
                    docs.append({
                        "id": f"rec:{sess_dir.name}:{chunk_idx}",
                        "kind": "transcript",
                        "title": f"Oturum Kaydı: {title} (Bölüm {chunk_idx})",
                        "gm_only": False,
                        "text": "\n".join(chunk),
                    })
                    chunk = chunk[-2:]
                    buf_len = sum(len(x) for x in chunk)
                    chunk_idx += 1
            if chunk:
                docs.append({
                    "id": f"rec:{sess_dir.name}:{chunk_idx}",
                    "kind": "transcript",
                    "title": f"Oturum Kaydı: {title} (Bölüm {chunk_idx})",
                    "gm_only": False,
                    "text": "\n".join(chunk),
                })

    if not docs:
        return False

    digest = hashlib.sha256(
        json.dumps([TOKENIZER_VERSION, docs], sort_keys=True, ensure_ascii=False).encode()
    ).hexdigest()[:16]
    out_dir = OUTBOX / "dnd_rag"
    meta_file = out_dir / "meta.json"
    prev = _load_json(meta_file)
    if prev and prev.get("digest") == digest:
        return False

    write_status("working", "dnd_rag", f"Indexing {len(docs)} campaign/transcript chunks")
    out_dir.mkdir(parents=True, exist_ok=True)

    df = Counter()
    doc_tfs = []
    for d in docs:
        body = f"{d.get('title', '')}\n{d.get('text', '')}"
        toks = _tokenize_tr(body)
        tf = Counter(toks)
        # Old-style tokens as well, counted once each, for readers not yet restarted.
        for tok in set(_tokenize_tr_v1(body)) - set(tf):
            tf[tok] = 1
        doc_tfs.append((d, tf, len(toks)))
        for tok in tf:
            df[tok] += 1

    n_docs = len(docs)
    idf = {tok: round(math.log((n_docs + 1) / (cnt + 1)) + 1.0, 4) for tok, cnt in df.items() if cnt <= n_docs}
    postings: dict[str, list[list]] = {}
    compact_docs = []
    for idx, (d, tf, length) in enumerate(doc_tfs):
        compact_docs.append({
            "id": d.get("id"),
            "kind": d.get("kind", "lore"),
            "title": d.get("title", ""),
            "gm_only": bool(d.get("gm_only", False)),
            "excerpt": str(d.get("text", ""))[:600],
            "len": length,
        })
        for tok, count in tf.items():
            if tok in idf:
                postings.setdefault(tok, []).append([idx, count])

    atomic_json(out_dir / "index.json", {
        "updated_at": datetime.now(timezone.utc).isoformat(),
        "tokenizer": TOKENIZER_VERSION,
        "doc_count": n_docs,
        "docs": compact_docs,
        "idf": idf,
        "postings": postings,
    })
    atomic_json(meta_file, {
        "digest": digest,
        "doc_count": n_docs,
        "updated_at": datetime.now(timezone.utc).isoformat(),
    })
    log(f"dnd_rag: indexed {n_docs} docs ({len(idf)} terms)")
    return True


# ── 5. Daily Backup Restore Check ───────────────────────────────────────────
#
# Home's nightly backup is huddle-state-<date>.tar.gz (the whole wrangler state
# folder, about 1 GB). Unpack the newest one's SQLite files (D1, Durable Objects,
# KV/R2 metadata) into a scratch folder, open each one and run integrity_check,
# and count users/messages in the D1 copy: the check a real restore would need.

VERIFY_TMP = WORK / "tmp" / "backup-verify"
#: Members bigger than this are skipped (no SQLite file in the state is near it).
VERIFY_MAX_MEMBER = 2 * 1024 ** 3


def _sqlite_member(name: str) -> bool:
    base = name.rsplit("/", 1)[-1]
    return base.endswith((".sqlite", ".sqlite-wal", ".sqlite-shm")) and "/v3/" in f"/{name.lstrip('./')}"


def _check_sqlite(path: Path) -> dict:
    con = sqlite3.connect(str(path))
    try:
        rows = [r[0] for r in con.execute("PRAGMA integrity_check").fetchall()]
        ok = rows == ["ok"]
        result = {"ok": ok, "detail": "ok" if ok else "; ".join(rows[:5])}
        tables = {r[0] for r in con.execute("SELECT name FROM sqlite_master WHERE type='table'")}
        if {"users", "messages", "servers"} <= tables:
            result["d1"] = {t: con.execute(f"SELECT COUNT(*) FROM {t}").fetchone()[0]
                            for t in ("users", "servers", "messages")}
        return result
    finally:
        con.close()


def process_backup_verify() -> bool:
    out_file = OUTBOX / "backup_verify.json"
    prev = _load_json(out_file)
    if prev and (time.time() - prev.get("checked_ts", 0)) < 20 * 3600:
        return False
    if not BACKUP_DIR.exists():
        return False
    archives = sorted(BACKUP_DIR.glob("huddle-state-*.tar.gz"), key=lambda p: p.stat().st_mtime, reverse=True)
    if not archives:
        return False
    archive = archives[0]
    write_status("working", "backup_verify", archive.name)
    shutil.rmtree(VERIFY_TMP, ignore_errors=True)
    VERIFY_TMP.mkdir(parents=True, exist_ok=True)
    results, all_ok, error = [], True, None
    started = time.time()
    try:
        # Stream it ("r|gz"): one pass over the archive, nothing but the SQLite files hits the disk.
        with tarfile.open(archive, "r|gz") as tar:
            for member in tar:
                if STOP_PATH.exists():
                    error = "stopped before the end"
                    break
                if not member.isfile() or not _sqlite_member(member.name) or member.size > VERIFY_MAX_MEMBER:
                    continue
                rel = Path(member.name.lstrip("./"))
                if ".." in rel.parts:
                    continue
                dest = VERIFY_TMP / rel
                dest.parent.mkdir(parents=True, exist_ok=True)
                src = tar.extractfile(member)
                if src is None:
                    continue
                with open(dest, "wb") as fh:
                    shutil.copyfileobj(src, fh, 1024 * 1024)
        if error is None:
            dbs = sorted(VERIFY_TMP.rglob("*.sqlite"))
            if not dbs:
                error = "no SQLite files in the archive"
            for db_file in dbs:
                rel = str(db_file.relative_to(VERIFY_TMP))
                entry = {"file": rel, "size_mb": round(db_file.stat().st_size / (1024 * 1024), 2)}
                try:
                    entry.update(_check_sqlite(db_file))
                except Exception as exc:
                    entry.update({"ok": False, "detail": str(exc)})
                all_ok = all_ok and entry["ok"]
                results.append(entry)
    except Exception as exc:
        error = f"could not read {archive.name}: {exc}"
    finally:
        shutil.rmtree(VERIFY_TMP, ignore_errors=True)

    d1 = next((r["d1"] for r in results if "d1" in r), None)
    warnings = []
    prev_d1 = (prev or {}).get("d1")
    if d1 is None and error is None:
        warnings.append("no D1 database (users/messages) found")
    if d1 and prev_d1 and prev_d1.get("messages") and d1["messages"] < prev_d1["messages"] * 0.9:
        warnings.append(f"messages fell from {prev_d1['messages']} to {d1['messages']}")
    ok = bool(results) and all_ok and error is None and not warnings
    atomic_json(out_file, {
        "checked_at": datetime.now(timezone.utc).isoformat(),
        "checked_ts": int(time.time()),
        "archive": archive.name,
        "archive_mb": round(archive.stat().st_size / (1024 * 1024), 1),
        "seconds": round(time.time() - started, 1),
        "ok": ok,
        "error": error,
        "warnings": warnings,
        "d1": d1,
        "bad": [r for r in results if not r["ok"]],
        "checked": len(results),
    })
    log(f"backup_verify: {archive.name} ok={ok} ({len(results)} SQLite files, d1={d1}, error={error}, warnings={warnings})")
    return True


def main() -> int:
    for d in (INBOX, OUTBOX):
        d.mkdir(parents=True, exist_ok=True)
    log("Hoffle Oracle Prep Worker started.")
    write_status("idle")

    while not STOP_PATH.exists():
        did_work = False
        for fn in (
            process_music_clusters,
            process_dnd_rag,
            process_backup_verify,
            process_bard_loops,
            process_music_lufs,
        ):
            if STOP_PATH.exists():
                break
            if fn():
                did_work = True
                time.sleep(1)
        if not did_work:
            write_status("idle")
            for _ in range(20):
                if STOP_PATH.exists():
                    break
                time.sleep(1)

    write_status("stopped")
    log("STOP detected, exiting.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
