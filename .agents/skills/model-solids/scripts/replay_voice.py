"""Timing shared by Replay and speech clients. All offsets are integer milliseconds."""
import csv
import io
import re

HEADER = ["speaker", "line", "start_time", "end_time"]
SUFFIXES = (".voiceover.txt", ".voiceover.srt", ".voiceover.csv")


def timed_csv(cues):
    data = io.StringIO(newline="")
    rows = csv.writer(data, lineterminator="\n")
    rows.writerow(HEADER)
    for start, end, words in cues:
        rows.writerow(["Narrator", words, f"{start/1000:.3f}", f"{end/1000:.3f}"])
    return data.getvalue()


def sidecars(cues, fps):
    def timestamp(ms):
        seconds, millis = divmod(ms, 1000)
        return f"{seconds//3600:02}:{seconds//60%60:02}:{seconds%60:02},{millis:03}"
    script, blocks, rows = "", [], []
    for number, (start, end, words) in enumerate(cues, 1):
        if script:
            script += "\n\n" if script.endswith((".", "?", "!", "…")) else " "
        script += words
        a, b = round(start*1000/fps), round(end*1000/fps)
        rows.append((a, b, words))
        blocks.append(f"{number}\n{timestamp(a)} --> {timestamp(b)}\n{words}")
    return dict(zip(SUFFIXES, (script+"\n", "\n\n".join(blocks)+"\n", timed_csv(rows))))


def timing(data, duration_ms=None):
    """Parse one non-overlapping voice track. Validate every cue before requesting speech."""
    if not isinstance(data, str) or len(data)>256_000:
        raise ValueError("Provide a small SRT or timed CSV script")
    data = data.lstrip("\ufeff").strip()
    cues = []
    if data.startswith("speaker,") or data.startswith('"speaker",'):
        try:
            rows = csv.reader(io.StringIO(data), strict=True)
            if next(rows) != HEADER:
                raise ValueError("Use CSV columns "+",".join(HEADER))
            for i, row in enumerate(rows, 1):
                if len(row)!=4 or not all(re.fullmatch(r"\d{1,5}(?:\.\d{1,3})?", t) for t in row[2:]):
                    raise ValueError(f"Cue {i} needs start and end in seconds")
                cues.append((round(float(row[2])*1000), round(float(row[3])*1000), row[1].strip()))
        except csv.Error as error:
            raise ValueError("Invalid timed CSV") from error
    elif data:
        def stamp(value):
            m = re.fullmatch(r"(\d\d):([0-5]\d):([0-5]\d)[,.](\d{3})", value.strip())
            if not m:
                raise ValueError("Use SRT times HH:MM:SS,mmm")
            h, minute, sec, ms = map(int, m.groups())
            return ((h*60+minute)*60+sec)*1000+ms
        for i, block in enumerate(re.split(r"\n\s*\n", data), 1):
            lines = block.splitlines()
            if len(lines)<3 or not lines[0].isdigit() or lines[1].count("-->")!=1:
                raise ValueError(f"Invalid SRT block {i}")
            a,b = lines[1].split("-->")
            cues.append((stamp(a), stamp(b), " ".join(lines[2:]).strip()))
    if not 1<=len(cues)<=400:
        raise ValueError("Provide 1 to 400 spoken cues")
    previous = 0
    for i,(a,b,words) in enumerate(cues,1):
        if not previous<=a<b or (duration_ms is not None and b>duration_ms):
            raise ValueError(f"Cue {i} overlaps, is out of order or falls outside the movie")
        if not words or "\x00" in words:
            raise ValueError(f"Missing speech for cue {i}")
        previous = b
    return cues


def pace_warnings(cues):
    """Advisory for space-delimited draft narration. Measured takes decide the fit."""
    for i,(a,b,words) in enumerate(cues,1):
        wpm = round(len(words.split())*60000/(b-a))
        if wpm>180:
            yield f"Cue {i} needs about {wpm} words/min in {(b-a)/1000:.2f}s. Try a shorter line."


def fit_rate(i, samples, budget, max_speed):
    rate = samples/budget
    if rate>max_speed:
        raise ValueError(f"Cue {i} needs {rate:.2f}× speed (limit {max_speed:.2f}×). Shorten or re-record this line.")
    return max(1.0, rate)
