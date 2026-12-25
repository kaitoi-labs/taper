"""Fit numbered local speech clips to a Replay movie without re-rendering it."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import wave

from replay_voice import fit_rate, pace_warnings, timed_csv, timing

RATE = 48000
AUDIO = {".wav":"wav", ".mp3":"mp3", ".m4a":"mov", ".flac":"flac", ".ogg":"ogg"}
FFMPEG = ["ffmpeg","-nostdin","-v","error","-xerror"]


def read(path):
    if not path.is_file() or path.stat().st_size>1_024_000:
        raise ValueError(f"Expected a local SRT or CSV of at most 1 MB at {path}")
    return path.read_text(encoding="utf-8-sig")


def movie_info(path):
    if not path.is_file() or path.suffix.lower()!=".mp4":
        raise ValueError("Provide a local Replay MP4")
    info = json.loads(subprocess.check_output([
        "ffprobe","-v","error","-protocol_whitelist","file","-f","mov",
        "-show_entries","stream=codec_type,duration","-of","json",path.resolve()]))
    streams = info["streams"]
    videos = [s for s in streams if s["codec_type"]=="video"]
    if len(videos)!=1 or not 0<float(videos[0]["duration"])<=90:
        raise ValueError("Expected one video stream up to 90 seconds long")
    return round(float(videos[0]["duration"])*1000), any(s["codec_type"]=="audio" for s in streams)


def recordings(folder, count):
    numbered = {}
    for f in folder.iterdir():
        if f.suffix.lower() not in AUDIO or not f.stem.isascii() or not f.stem.isdigit():
            continue
        i = int(f.stem)
        if i in numbered or not 1<=i<=count or not f.is_file() or f.is_symlink():
            raise ValueError(f"Duplicate or unexpected recording {f.name}")
        numbered[i] = f
    for i in range(1,count+1):
        if i not in numbered:
            raise ValueError(f"Missing cue {i}. Name recordings 001.wav, 002.wav and so on.")
    return numbered


def pcm(path, index, budget, limit):
    params = ["-f","s16le","-ar",str(RATE),"-ac","1"]
    # Decode one second beyond the longest possible fit (90 s at 1.10x).
    # A longer file must fail instead of losing its final words.
    data = subprocess.check_output([*FFMPEG,"-protocol_whitelist","file","-f",AUDIO[path.suffix.lower()],
        "-i",path.resolve(),"-map","0:a:0","-t","100",*params,"pipe:1"])
    if not data or not any(data):
        raise ValueError(f"Cue {index} is empty or silent")
    rate = fit_rate(index,len(data)//2,budget,limit)
    if rate>1:
        # atempo has window rounding. Reprocess the original, never trim the last word.
        for _ in range(3):
            faster = subprocess.run([*FFMPEG,"-protocol_whitelist","pipe",*params,"-i","pipe:0",
                "-af",f"atempo={rate}",*params,"pipe:1"],input=data,capture_output=True,check=True).stdout
            if faster and len(faster)<=budget*2 and any(faster):
                return faster, rate
            if rate>=limit:
                break
            rate = min(limit,rate*max(1.005,len(faster)/(2*budget)+.002))
        raise ValueError(f"Cue {index} still exceeds its slot. Shorten the recording.")
    return data, rate


def sync(source, folder, timing_path, target, limit):
    if not 1<=limit<=1.10:
        raise ValueError("Choose a maximum speed from 1.0 to 1.10")
    if not folder.is_dir() or target.suffix.lower() not in (".mp4",".wav"):
        raise ValueError("Provide a clips directory and a new WAV or MP4 path")
    duration, has_audio = movie_info(source)
    if has_audio and target.suffix.lower()==".mp4":
        raise ValueError("The movie already has audio. Export a WAV to mix separately.")
    cues = timing(read(timing_path or source.with_suffix(".voiceover.srt")),duration)
    clips = recordings(folder,len(cues))
    with tempfile.TemporaryDirectory(dir=target.parent) as tmp:
        result = Path(tmp)/"voice.wav"
        with wave.open(str(result),"wb") as track:
            track.setparams((1,2,RATE,0,"NONE","not compressed"))
            for i,(a,b,_) in enumerate(cues,1):
                start, end = (round(ms*RATE/1000) for ms in (a,b))
                data, speed = pcm(clips[i],i,end-start,limit)
                track.writeframesraw(bytes((start-track.tell())*2))
                track.writeframesraw(data)
                print(f"Cue {i} at {a/1000:.3f}s, {len(data)/(2*RATE):.3f}s, {speed:.3f}×")
            track.writeframesraw(bytes((round(duration*RATE/1000)-track.tell())*2))
        if target.suffix.lower()==".mp4":
            out = Path(tmp)/"spoken.mp4"
            subprocess.run([*FFMPEG,"-protocol_whitelist","file","-f","mov","-i",source.resolve(),
                "-i",result,"-map","0:v:0","-map","1:a:0","-c:v","copy","-c:a","aac",
                "-b:a","160k","-movflags","+faststart",out],check=True)
            result = out
        with result.open("rb") as src:
            dst = target.open("xb")
            try:
                with dst:
                    shutil.copyfileobj(src,dst)
            except BaseException:
                target.unlink(missing_ok=True)
                raise


def main(engine, argv):
    p = argparse.ArgumentParser(prog=engine+" replay",description=__doc__,allow_abbrev=False)
    p.add_argument("source",type=Path,help="Replay movie to sync, or SRT to convert to timed CSV")
    p.add_argument("--output","-o",type=Path,required=True,help="New .wav, .mp4 or .csv")
    p.add_argument("--sync",type=Path,metavar="CLIPS",help="Numbered WAV, MP3, M4A, FLAC or OGG takes")
    p.add_argument("--timing",type=Path,help="Alternate SRT or timed CSV for --sync")
    p.add_argument("--max-speed",type=float,help="Cap speed adjustment (1 to 1.10, default 1.08)")
    a = p.parse_args(argv)
    if a.output.exists() or a.output.is_symlink():
        p.error("Choose an unused output path")
    if a.sync:
        sync(a.source,a.sync,a.timing,a.output,1.08 if a.max_speed is None else a.max_speed)
    else:
        if a.output.suffix.lower()!=".csv" or a.max_speed is not None or a.timing:
            p.error("Use -o NAME.csv for SRT conversion or --sync CLIPS for a movie")
        cues = timing(read(a.source))
        for message in pace_warnings(cues):
            print(message,file=sys.stderr)
        with a.output.open("x",encoding="utf-8",newline="") as out:
            out.write(timed_csv(cues))
    print("Created",a.output)
