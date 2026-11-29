#!/usr/bin/env python3
"""Home-side sync for Hoffle Oracle Prep Worker.

Pushes small batches of work to Oracle ~/hoffle-prep/inbox/ and pulls
completed results back to musicbot-main and dndbot:
  - Music LUFS + silence + 64-bin waveform -> musicbot-main/music_lufs.json
  - Music CLAP radio clusters & neighbors  -> musicbot-main/music_clusters.json
  - D&D Bard seamless ambience loops       -> dndbot/bard/media/oracle_loops/
  - D&D Campaign Memory RAG index          -> dndbot/data/dnd_memory_index.json
"""

import hashlib
import json
import os
import re
import sqlite3
import subprocess
import tempfile
from pathlib import Path

MUSICBOT = Path("/mnt/harddisk/data/bot/musicbot-main")
MUSICS_DIR = MUSICBOT / "musics"
DJ_BRAIN = MUSICBOT / "dj_brain"
LUFS_DB = MUSICBOT / "music_lufs.json"
CLUSTERS_DB = MUSICBOT / "music_clusters.json"

DNDBOT = Path("/home/coxaexs/dndbot")
DND_DB = DNDBOT / "dndbot.db"
BARD_MEDIA = DNDBOT / "bard" / "media"
BARD_DB = DNDBOT / "bard" / "bard.db"
BARD_ORACLE_LOOPS = BARD_MEDIA / "oracle_loops"
RAG_INDEX = DNDBOT / "data" / "dnd_memory_index.json"

ORACLE_INBOX = "oracle:~/hoffle-prep/inbox"
ORACLE_OUTBOX = "oracle:~/hoffle-prep/outbox"
MAX_MUSIC_BATCH = 6
MAX_BARD_BATCH = 3


def safe_id(rel_path: str) -> str:
    m = re.search(r"\[([A-Za-z0-9_-]{6,20})\]", rel_path)
    if m:
        return m.group(1)
    return hashlib.sha1(rel_path.encode("utf-8")).hexdigest()[:12]


def bard_loop_key(rel_path: str) -> str:
    """Same as bard.library.seamless_loop_key: names a track's seamless loop file."""
    return hashlib.sha1(rel_path.encode("utf-8")).hexdigest()[:16]


def pull_results():
    with tempfile.TemporaryDirectory(prefix="hoffle-prep-pull-") as td:
        td_path = Path(td)
        subprocess.run(["rsync", "-az", f"{ORACLE_OUTBOX}/", f"{td_path}/"], check=False)

        # 1. Merge music LUFS results
        lufs_dir = td_path / "music_lufs"
        if lufs_dir.exists():
            try:
                existing = json.loads(LUFS_DB.read_text(encoding="utf-8")) if LUFS_DB.exists() else {}
            except Exception:
                existing = {}
            changed = False
            for jf in lufs_dir.glob("*.json"):
                try:
                    rec = json.loads(jf.read_text(encoding="utf-8"))
                    key = rec.get("id") or jf.stem
                    if key not in existing:
                        existing[key] = rec
                        changed = True
                except Exception:
                    continue
            if changed:
                tmp = LUFS_DB.with_suffix(".json.tmp")
                tmp.write_text(json.dumps(existing, ensure_ascii=False) + "\n", encoding="utf-8")
                tmp.replace(LUFS_DB)
                print(f"[prep-sync] music_lufs.json updated ({len(existing)} tracks)")

        # 2. Music CLAP clusters
        cl = td_path / "music_clusters.json"
        if cl.exists():
            tmp = CLUSTERS_DB.with_suffix(".json.tmp")
            tmp.write_bytes(cl.read_bytes())
            tmp.replace(CLUSTERS_DB)
            print("[prep-sync] music_clusters.json updated")

        # 3. Bard loops
        bl_dir = td_path / "bard_loops"
        if bl_dir.exists() and any(bl_dir.glob("*.ogg")):
            BARD_ORACLE_LOOPS.mkdir(parents=True, exist_ok=True)
            subprocess.run(["rsync", "-az", "--delete", f"{bl_dir}/", f"{BARD_ORACLE_LOOPS}/"], check=False)
            print(f"[prep-sync] bard oracle_loops synced ({len(list(BARD_ORACLE_LOOPS.glob('*.ogg')))} loops)")

        # 4. D&D RAG memory index
        rag_idx = td_path / "dnd_rag" / "index.json"
        if rag_idx.exists():
            RAG_INDEX.parent.mkdir(parents=True, exist_ok=True)
            tmp = RAG_INDEX.with_suffix(".json.tmp")
            tmp.write_bytes(rag_idx.read_bytes())
            tmp.replace(RAG_INDEX)
            print("[prep-sync] dnd_memory_index.json updated")


def push_work():
    # Check how many music jobs are already queued on Oracle
    q_out = subprocess.run(
        ["ssh", "-o", "BatchMode=yes", "oracle",
         "mkdir -p ~/hoffle-prep/inbox/{music,brain,bard} && ls ~/hoffle-prep/inbox/music/*.json 2>/dev/null | wc -l"],
        capture_output=True, text=True, check=False,
    ).stdout.strip()
    queued_music = int(q_out) if q_out.isdigit() else 0

    # 1. Push dj_brain embeddings for CLAP clustering (small ~2 MB)
    if (DJ_BRAIN / "emb.npy").exists() and (DJ_BRAIN / "ids.json").exists():
        files = [str(DJ_BRAIN / "emb.npy"), str(DJ_BRAIN / "ids.json")]
        if (DJ_BRAIN / "songs.json").exists():
            files.append(str(DJ_BRAIN / "songs.json"))
        subprocess.run(["rsync", "-az", *files, f"{ORACLE_INBOX}/brain/"], check=False)

    # 2. Push D&D campaign_notes + world_locations snapshot for RAG indexing
    if DND_DB.exists():
        docs = []
        con = sqlite3.connect(f"file:{DND_DB}?mode=ro", uri=True)
        for row in con.execute("SELECT id, kind, title, content, gm_only FROM campaign_notes"):
            docs.append({
                "id": f"note:{row[0]}",
                "kind": row[1] or "lore",
                "title": row[2] or "",
                "text": row[3] or "",
                "gm_only": bool(row[4]),
            })
        for row in con.execute("SELECT id, kind, name, description, hidden FROM world_locations"):
            docs.append({
                "id": f"loc:{row[0]}",
                "kind": f"location:{row[1] or 'place'}",
                "title": row[2] or "",
                "text": row[3] or "",
                "gm_only": bool(row[4]),
            })
        con.close()
        with tempfile.NamedTemporaryFile("w", suffix=".json", delete=False, encoding="utf-8") as tf:
            json.dump(docs, tf, ensure_ascii=False)
            tmp_path = tf.name
        try:
            subprocess.run(["rsync", "-az", tmp_path, f"{ORACLE_INBOX}/dnd_docs.json"], check=False)
        finally:
            os.unlink(tmp_path)

    # 3. Push next small batch of unanalyzed music tracks for LUFS + silence + waveform
    if MUSICS_DIR.exists() and queued_music < 3:
        try:
            done = set(json.loads(LUFS_DB.read_text(encoding="utf-8")).keys()) if LUFS_DB.exists() else set()
        except Exception:
            done = set()
        sent = 0
        with tempfile.TemporaryDirectory(prefix="hoffle-music-push-") as td:
            td_path = Path(td)
            for audio in sorted(MUSICS_DIR.rglob("*")):
                if sent >= MAX_MUSIC_BATCH:
                    break
                if not audio.is_file() or audio.suffix.lower() not in (".mp3", ".opus", ".ogg", ".m4a", ".flac", ".webm"):
                    continue
                rel = str(audio.relative_to(MUSICS_DIR))
                tid = safe_id(rel)
                if tid in done:
                    continue
                fname = f"{tid}{audio.suffix.lower()}"
                meta_path = td_path / f"{tid}.json"
                meta_path.write_text(json.dumps({"id": tid, "rel_path": rel, "audio_file": fname}, ensure_ascii=False))
                subprocess.run(["rsync", "-az", str(audio), f"{ORACLE_INBOX}/music/{fname}"], check=False)
                subprocess.run(["rsync", "-az", str(meta_path), f"{ORACLE_INBOX}/music/{tid}.json"], check=False)
                sent += 1
        if sent:
            print(f"[prep-sync] queued {sent} music tracks for LUFS/waveform")

    # 4. Bard ambience recordings that loop and have no seamless copy yet (see
    #    prep_worker.process_bard_loops). Keyed by the track's path in bard.db.
    if BARD_DB.exists():
        con = sqlite3.connect(f"file:{BARD_DB}?mode=ro", uri=True)
        try:
            rows = con.execute(
                "SELECT title, path FROM tracks WHERE kind = 'ambience' AND loop = 1 AND source = 'file'"
            ).fetchall()
        finally:
            con.close()
        sent_bard = 0
        with tempfile.TemporaryDirectory(prefix="hoffle-bard-push-") as td:
            td_path = Path(td)
            for title, rel in rows:
                if sent_bard >= MAX_BARD_BATCH:
                    break
                audio = BARD_MEDIA / rel
                if not audio.is_file():
                    continue
                key = bard_loop_key(rel)
                size = audio.stat().st_size
                done = BARD_ORACLE_LOOPS / f"{key}.json"
                try:
                    if json.loads(done.read_text(encoding="utf-8")).get("source_size") == size:
                        continue
                except (OSError, ValueError):
                    pass
                fname = f"{key}{audio.suffix.lower()}"
                meta_path = td_path / f"{key}.json"
                meta_path.write_text(json.dumps({
                    "key": key,
                    "title": title or audio.stem,
                    "source_path": rel,
                    "source_size": size,
                    "audio_file": fname,
                }, ensure_ascii=False))
                subprocess.run(["rsync", "-az", str(audio), f"{ORACLE_INBOX}/bard/{fname}"], check=False)
                subprocess.run(["rsync", "-az", str(meta_path), f"{ORACLE_INBOX}/bard/{key}.json"], check=False)
                sent_bard += 1
        if sent_bard:
            print(f"[prep-sync] queued {sent_bard} bard ambience recordings for seamless loops")


def main():
    pull_results()
    push_work()


if __name__ == "__main__":
    main()
