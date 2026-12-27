import argparse
import os
import subprocess
import sys
import urllib.parse
from pathlib import Path

import imageio_ffmpeg
from playwright.sync_api import sync_playwright

WORK_DIR = Path(__file__).resolve().parent
OUT_DIR = WORK_DIR.parent
SCENE_HTML = WORK_DIR / "scene.html"
AUDIO_WAV = WORK_DIR / "flick-soundtrack.wav"
FPS = 30
DUR = 20.0
TOTAL_FRAMES = int(round(DUR * FPS))  # 600


def get_browser_exe():
    candidates = [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ]
    for c in candidates:
        if os.path.exists(c):
            return c
    return None


def file_url(mode: str, safe: bool = False) -> str:
    base = SCENE_HTML.resolve().as_uri()
    q = f"mode={mode}" + ("&safe=1" if safe else "")
    return f"{base}?{q}"


def capture_stills(p, browser_exe):
    stills_dir = WORK_DIR / "stills"
    stills_dir.mkdir(parents=True, exist_ok=True)
    launch_kw = {"headless": True}
    if browser_exe:
        launch_kw["executable_path"] = browser_exe
    browser = p.chromium.launch(**launch_kw)

    sample_times = [
        ("s1_hook", 2.1),
        ("s2_reveal", 4.6),
        ("s3_bench", 8.6),
        ("s4_hud", 12.4),
        ("s5_eng", 16.2),
        ("s6_outro", 18.8),
        ("t_cut_3", 3.0),
    ]

    for mode, (w, h) in [("landscape", (1920, 1080)), ("vertical", (1080, 1920))]:
        ctx = browser.new_context(viewport={"width": w, "height": h}, device_scale_factor=1)
        page = ctx.new_page()
        page.goto(file_url(mode, safe=False), wait_until="load")
        page.wait_for_timeout(150)
        for name, ts in sample_times:
            page.evaluate(f"window.setTime({ts})")
            page.screenshot(path=str(stills_dir / f"{mode}_{name}.png"), type="png")
        ctx.close()

    # Vertical safe-zone overlay check on busy scenes
    ctx = browser.new_context(viewport={"width": 1080, "height": 1920}, device_scale_factor=1)
    page = ctx.new_page()
    page.goto(file_url("vertical", safe=True), wait_until="load")
    page.wait_for_timeout(150)
    for name, ts in [("s3_bench", 8.6), ("s4_hud", 12.4), ("s5_eng", 16.2)]:
        page.evaluate(f"window.setTime({ts})")
        page.screenshot(path=str(stills_dir / f"vertical_SAFE_{name}.png"), type="png")
    ctx.close()

    browser.close()
    print(f"Captured stills in {stills_dir}")


def render_mode(p, browser_exe, mode: str, poster_time: float):
    w, h = (1920, 1080) if mode == "landscape" else (1080, 1920)
    ffmpeg = imageio_ffmpeg.get_ffmpeg_exe()
    out_mp4 = OUT_DIR / f"brag-{mode}.mp4"
    poster_jpg = OUT_DIR / f"brag-{mode}.jpg"
    tmp_poster_png = WORK_DIR / f"poster-{mode}.png"

    launch_kw = {"headless": True}
    if browser_exe:
        launch_kw["executable_path"] = browser_exe
    browser = p.chromium.launch(**launch_kw)
    ctx = browser.new_context(viewport={"width": w, "height": h}, device_scale_factor=1)
    page = ctx.new_page()
    page.goto(file_url(mode, safe=False), wait_until="load")
    page.wait_for_timeout(200)

    # First grab the chosen best settled frame for poster & frame-0 replacement
    page.evaluate(f"window.setTime({poster_time})")
    poster_bytes = page.screenshot(type="png")
    tmp_poster_png.write_bytes(poster_bytes)

    # Save JPEG poster
    subprocess.run(
        [
            ffmpeg, "-y", "-i", str(tmp_poster_png),
            "-q:v", "2", str(poster_jpg),
        ],
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )

    # Pipe PNG frames straight to ffmpeg (single pixel format, exact 600 frames)
    cmd = [
        ffmpeg, "-y",
        "-f", "image2pipe",
        "-vcodec", "png",
        "-r", str(FPS),
        "-i", "-",
        "-i", str(AUDIO_WAV),
        "-c:v", "libx264",
        "-preset", "medium",
        "-crf", "18",
        "-pix_fmt", "yuv420p",
        "-r", str(FPS),
        "-c:a", "aac",
        "-b:a", "192k",
        "-ar", "48000",
        "-shortest",
        "-movflags", "+faststart",
        str(out_mp4),
    ]
    proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stderr=subprocess.PIPE)

    # Frame 0 is baked as the chosen poster image (replaces frame 0, exact frame count preserved!)
    proc.stdin.write(poster_bytes)
    for frame_idx in range(1, TOTAL_FRAMES):
        ts = frame_idx / FPS
        page.evaluate(f"window.setTime({ts:.6f})")
        png = page.screenshot(type="png")
        proc.stdin.write(png)
        if frame_idx % 100 == 0:
            print(f"[{mode}] {frame_idx}/{TOTAL_FRAMES} frames...")

    proc.stdin.close()
    stderr = proc.stderr.read().decode("utf-8", errors="replace")
    ret = proc.wait()
    browser.close()
    if ret != 0:
        print(stderr, file=sys.stderr)
        raise RuntimeError(f"ffmpeg failed for {mode} with exit {ret}")
    print(f"Rendered {out_mp4} ({out_mp4.stat().st_size / 1e6:.2f} MB) + poster {poster_jpg}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--stills-only", action="store_true")
    parser.add_argument("--mode", choices=["both", "landscape", "vertical"], default="both")
    parser.add_argument("--poster-time", type=float, default=4.6)
    args = parser.parse_args()

    browser_exe = get_browser_exe()
    with sync_playwright() as p:
        if args.stills_only:
            capture_stills(p, browser_exe)
            return
        if args.mode in ("both", "landscape"):
            render_mode(p, browser_exe, "landscape", args.poster_time)
        if args.mode in ("both", "vertical"):
            render_mode(p, browser_exe, "vertical", args.poster_time)


if __name__ == "__main__":
    main()
