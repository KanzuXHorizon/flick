import numpy as np
import wave
import os

SR = 48000
DUR = 20.0
N = int(SR * DUR)
BPM = 120.0
BEAT = 60.0 / BPM  # 0.5s

rng = np.random.default_rng(42)

t = np.arange(N, dtype=np.float64) / SR
left = np.zeros(N, dtype=np.float64)
right = np.zeros(N, dtype=np.float64)


def add_stereo(start_s, sig_l, sig_r=None, gain=1.0):
    if sig_r is None:
        sig_r = sig_l
    i0 = int(round(start_s * SR))
    if i0 >= N or i0 + len(sig_l) <= 0:
        return
    a = max(0, i0)
    b = min(N, i0 + len(sig_l))
    sa = a - i0
    sb = sa + (b - a)
    left[a:b] += sig_l[sa:sb] * gain
    right[a:b] += sig_r[sa:sb] * gain


def midi_hz(m):
    return 440.0 * (2.0 ** ((m - 69.0) / 12.0))


def make_kick(dur=0.28):
    tt = np.arange(int(SR * dur)) / SR
    pitch = 48.0 + 115.0 * np.exp(-tt * 34.0)
    phase = 2.0 * np.pi * np.cumsum(pitch) / SR
    env = np.exp(-tt * 11.5)
    click = np.exp(-tt * 220.0) * rng.normal(0, 0.25, len(tt))
    sig = (np.sin(phase) * 0.95 + click * 0.3) * env
    return np.tanh(sig * 1.4) * 0.72


def make_clap(dur=0.14):
    tt = np.arange(int(SR * dur)) / SR
    n = rng.normal(0, 1.0, len(tt))
    # Simple bandpass-ish shaping via difference + lowpass smoothing
    bp = np.diff(n, prepend=0.0)
    # Multi-tap clap burst
    env = (
        np.exp(-tt * 28.0)
        + 0.6 * np.exp(-np.maximum(tt - 0.011, 0) * 32.0) * (tt >= 0.011)
        + 0.4 * np.exp(-np.maximum(tt - 0.021, 0) * 36.0) * (tt >= 0.021)
    )
    sig = bp * env * 0.14
    return sig


def make_hat(dur=0.045, open_hat=False):
    d = 0.14 if open_hat else dur
    tt = np.arange(int(SR * d)) / SR
    n = rng.normal(0, 1.0, len(tt))
    hp = np.diff(n, prepend=0.0)
    hp = np.diff(hp, prepend=0.0)
    env = np.exp(-tt * (18.0 if open_hat else 78.0))
    return hp * env * (0.045 if open_hat else 0.032)


def make_bass(freq, dur, cutoff_env=1.0):
    tt = np.arange(int(SR * dur)) / SR
    # Warm sub + subtle harmonic saw-like buzz
    sub = np.sin(2.0 * np.pi * freq * tt)
    h2 = 0.28 * np.sin(2.0 * np.pi * freq * 2.0 * tt) * np.exp(-tt * 6.0 * cutoff_env)
    h3 = 0.12 * np.sin(2.0 * np.pi * freq * 3.0 * tt) * np.exp(-tt * 10.0 * cutoff_env)
    env = np.minimum(tt / 0.008, 1.0) * np.exp(-tt * 3.8)
    return (sub + h2 + h3) * env * 0.34


def make_pluck(freq, dur=0.35, detune=0.003):
    tt = np.arange(int(SR * dur)) / SR
    env = np.minimum(tt / 0.005, 1.0) * np.exp(-tt * 9.5)
    sig_l = (
        np.sin(2.0 * np.pi * freq * (1.0 - detune) * tt)
        + 0.35 * np.sin(2.0 * np.pi * freq * 2.0 * tt) * np.exp(-tt * 14.0)
        + 0.14 * np.sin(2.0 * np.pi * freq * 3.0 * tt) * np.exp(-tt * 22.0)
    ) * env
    sig_r = (
        np.sin(2.0 * np.pi * freq * (1.0 + detune) * tt)
        + 0.35 * np.sin(2.0 * np.pi * freq * 2.0 * tt) * np.exp(-tt * 14.0)
        + 0.14 * np.sin(2.0 * np.pi * freq * 3.0 * tt) * np.exp(-tt * 22.0)
    ) * env
    return sig_l * 0.14, sig_r * 0.14


def make_pad_chord(freqs, dur):
    tt = np.arange(int(SR * dur)) / SR
    att = np.minimum(tt / 0.25, 1.0)
    rel = np.minimum((dur - tt) / 0.4, 1.0)
    env = att * rel
    sl = np.zeros_like(tt)
    sr = np.zeros_like(tt)
    for idx, f in enumerate(freqs):
        pan = (idx / max(1, len(freqs) - 1)) * 0.5 - 0.25
        g_l = 0.7 - pan
        g_r = 0.7 + pan
        w1 = np.sin(2.0 * np.pi * f * 0.997 * tt)
        w2 = np.sin(2.0 * np.pi * f * 1.003 * tt)
        w3 = 0.22 * np.sin(2.0 * np.pi * f * 2.0 * tt)
        sl += (w1 + 0.5 * w2 + w3) * g_l
        sr += (w2 + 0.5 * w1 + w3) * g_r
    norm = len(freqs) * 1.5
    return (sl / norm) * env * 0.18, (sr / norm) * env * 0.18


def make_impact(freq=55.0, dur=1.2):
    tt = np.arange(int(SR * dur)) / SR
    p = freq + 90.0 * np.exp(-tt * 14.0)
    ph = 2.0 * np.pi * np.cumsum(p) / SR
    sub = np.sin(ph) * np.exp(-tt * 3.2)
    n = np.diff(rng.normal(0, 1.0, len(tt)), prepend=0.0)
    air = n * np.exp(-tt * 6.5) * 0.08
    return (sub * 0.42 + air)


def make_whoosh(dur=0.45):
    tt = np.arange(int(SR * dur)) / SR
    u = tt / dur
    env = np.sin(np.pi * u) ** 2.2
    n = rng.normal(0, 1.0, len(tt))
    # Simple moving-average smoothing whose width shrinks as it rises
    k1 = np.convolve(n, np.ones(12) / 12, mode="same")
    k2 = np.diff(n, prepend=0.0) * 0.35
    sig_l = (k1 * (1 - u) + k2 * u) * env * 0.11
    sig_r = np.roll(sig_l, 40)
    return sig_l, sig_r


def make_chime(midi_note, dur=0.9):
    tt = np.arange(int(SR * dur)) / SR
    f = midi_hz(midi_note)
    env = np.minimum(tt / 0.004, 1.0) * np.exp(-tt * 4.5)
    sig = (
        np.sin(2 * np.pi * f * tt)
        + 0.25 * np.sin(2 * np.pi * f * 2.0 * tt) * np.exp(-tt * 8.0)
        + 0.10 * np.sin(2 * np.pi * f * 4.0 * tt) * np.exp(-tt * 14.0)
    ) * env * 0.11
    return sig


# Chord progression (D minor: Dm7 -> Bbmaj7 -> Fmaj7 -> C6 -> Dm9)
# Bars are 2.0s each (10 bars total)
chords = [
    (0.0, 2.0, [50, 57, 60, 65]),   # Dm7 (Hook part 1)
    (2.0, 1.0, [46, 53, 57, 62]),   # Bbmaj7 (Hook build)
    (3.0, 3.0, [50, 57, 62, 64]),   # Dm(add9) (Reveal)
    (6.0, 2.0, [46, 53, 57, 62]),   # Bbmaj7 (Bench)
    (8.0, 2.5, [41, 48, 52, 57]),   # Fmaj7 (Bench 2)
    (10.5, 2.0, [48, 55, 59, 64]),  # Cmaj7 (HUD)
    (12.5, 2.0, [46, 53, 57, 62]),  # Bbmaj7 (HUD 2)
    (14.5, 3.0, [45, 52, 55, 60]),  # Am7 (Engineering)
    (17.5, 2.5, [50, 57, 62, 69]),  # D5/add9 resolve (Outro)
]

for st, d, notes in chords:
    pl, pr = make_pad_chord([midi_hz(n) for n in notes], d)
    add_stereo(st, pl, pr, gain=0.9)

# Bass line root notes synced to chords
bass_pattern = [
    (0.0, 38, 1.0), (1.0, 38, 0.5), (1.5, 38, 0.5),
    (2.0, 34, 0.5), (2.5, 36, 0.5),
    (3.0, 38, 0.5), (3.5, 38, 0.5), (4.0, 38, 0.5), (4.5, 38, 0.5), (5.0, 38, 0.5), (5.5, 36, 0.5),
    (6.0, 34, 0.5), (6.5, 34, 0.5), (7.0, 34, 0.5), (7.5, 34, 0.5),
    (8.0, 41, 0.5), (8.5, 41, 0.5), (9.0, 41, 0.5), (9.5, 41, 0.5), (10.0, 40, 0.5),
    (10.5, 36, 0.5), (11.0, 36, 0.5), (11.5, 36, 0.5), (12.0, 36, 0.5),
    (12.5, 34, 0.5), (13.0, 34, 0.5), (13.5, 34, 0.5), (14.0, 34, 0.5),
    (14.5, 33, 0.5), (15.0, 33, 0.5), (15.5, 33, 0.5), (16.0, 33, 0.5), (16.5, 34, 0.5), (17.0, 36, 0.5),
    (17.5, 38, 2.2),
]

for st, note, d in bass_pattern:
    add_stereo(st, make_bass(midi_hz(note), d * 0.92), gain=0.9)

# Kick, clap, hi-hat on 120 BPM grid
kick_wav = make_kick()
clap_wav = make_clap()
hat_c = make_hat(open_hat=False)
hat_o = make_hat(open_hat=True)

for b in range(40):
    bt = b * BEAT
    if bt >= 18.0:
        continue
    # Tight intro groove for hook, full drop from beat 6 (3.0s) to 35 (17.5s)
    if b in (0, 2, 4):
        add_stereo(bt, kick_wav, gain=0.82)
    elif b >= 6 and b < 35:
        add_stereo(bt, kick_wav, gain=0.92)
        if b % 2 == 1:
            add_stereo(bt, clap_wav, gain=0.72)
        # Offbeat hats
        add_stereo(bt + 0.25, hat_o if b % 4 == 3 else hat_c, gain=0.85)
        add_stereo(bt + 0.125, hat_c, gain=0.32)
        add_stereo(bt + 0.375, hat_c, gain=0.38)
    elif b == 35:
        add_stereo(bt, kick_wav, gain=0.88)

# Subtle melodic arp (D minor pentatonic) starting on Reveal
arp_notes = [62, 65, 69, 72, 69, 65, 62, 64]
step = 0.25  # 8th notes
t_arp = 3.0
idx = 0
while t_arp < 17.5:
    gain = 0.52 if t_arp < 6.0 else (0.72 if t_arp < 14.5 else 0.58)
    n = arp_notes[idx % len(arp_notes)]
    if 6.0 <= t_arp < 8.0 and idx % 4 == 0:
        n = 62  # Bb color
    elif 8.0 <= t_arp < 10.5 and idx % 4 == 0:
        n = 65  # F color
    pl, pr = make_pluck(midi_hz(n), dur=0.28)
    add_stereo(t_arp, pl, pr, gain=gain)
    t_arp += step
    idx += 1

# Exact scene-cut SFX (all in D minor, blended gently under music)
cut_impacts = [0.0, 3.0, 6.0, 10.5, 14.5, 17.5]
for st in cut_impacts:
    add_stereo(st, make_impact(52.0, 1.0), gain=0.68)

for st in [2.6, 5.6, 10.1, 14.1, 17.1]:
    wl, wr = make_whoosh(0.42)
    add_stereo(st, wl, wr, gain=0.82)

# Clean in-key chimes for key moments
add_stereo(1.0, make_chime(74, 0.7), gain=0.75)   # 29.09 MiB reveal
add_stereo(3.0, make_chime(69, 1.0), gain=0.85)   # FLICK logo reveal
add_stereo(17.5, make_chime(74, 1.6), gain=0.95)  # Outro D5
add_stereo(17.5, make_chime(81, 1.6), gain=0.55)  # Outro A5 sparkle

# Master gentle sidechain dip on beat starts & clean fade-out
sc_env = np.ones(N, dtype=np.float64)
for b in range(6, 35):
    i0 = int(b * BEAT * SR)
    dip_len = int(0.14 * SR)
    if i0 + dip_len < N:
        u = np.arange(dip_len) / dip_len
        sc_env[i0:i0 + dip_len] *= (0.78 + 0.22 * (u ** 0.7))

left *= sc_env
right *= sc_env

# Gentle fade in (25ms) & smooth fade out (last 1.0s)
fi = int(0.025 * SR)
left[:fi] *= np.linspace(0.0, 1.0, fi)
right[:fi] *= np.linspace(0.0, 1.0, fi)

fo = int(1.1 * SR)
fade_curve = np.linspace(1.0, 0.0, fo) ** 1.6
left[-fo:] *= fade_curve
right[-fo:] *= fade_curve

# Soft limiter to -1 dBFS ceiling
peak = max(np.max(np.abs(left)), np.max(np.abs(right)), 1e-9)
target = 0.89
left = np.tanh((left / peak) * 1.15) * target / np.tanh(1.15)
right = np.tanh((right / peak) * 1.15) * target / np.tanh(1.15)

# Interleave 16-bit PCM stereo WAV
inter = np.empty(N * 2, dtype=np.int16)
inter[0::2] = np.clip(left * 32767.0, -32768, 32767).astype(np.int16)
inter[1::2] = np.clip(right * 32767.0, -32768, 32767).astype(np.int16)

out_path = os.path.join(os.path.dirname(__file__), "flick-soundtrack.wav")
with wave.open(out_path, "wb") as wf:
    wf.setnchannels(2)
    wf.setsampwidth(2)
    wf.setframerate(SR)
    wf.writeframes(inter.tobytes())

print(f"Wrote {out_path} ({DUR:.1f}s, {SR}Hz, stereo)")
