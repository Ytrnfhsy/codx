"""Cuts CC0 recordings (Kenney, Freesound) into the sounds of a fight (assets/sounds/*.ogg).

usage: python3 -I tools/cut_combat_sounds.py <folder with the downloads> <synth> <out folder>

The downloads: Kenney's "Impact Sounds" and "Interface Sounds" (https://kenney.nl/assets/...)
and the Freesound files named below (https://freesound.org/s/<number>/), unpacked, their
names as they came. <synth>: the synthesized versions, written by
`TW_SOUND_DUMP=<synth> cargo test --release -p toon_client dump_sounds`: every recording is
made as loud as the sound it replaces, so the mix stays. Needs ffmpeg (with libvorbis), numpy.
"""
import sys, subprocess, os, glob, numpy as np
SRC, SYNTH, OUT = sys.argv[1:4]
SR = 44100
os.makedirs(OUT, exist_ok=True)

# name: [(file, from s, longest s, low cut Hz, treble dB above 700 Hz)]
CUTS = {
    'hit': [('tick_004', 0, .1, 100, 0), ('select_007', 0, .1, 100, 0)],
    'hit_head': [('impactMetal_light_000', 0, .37, 100, 0), ('impactMetal_light_003', 0, .4, 100, 0)],
    'kill': [('confirmation_001', 0, .3, 60, 0)],
    # (dull thuds: some treble, or small speakers would not play them at all)
    'flesh': [(f'impactPunch_medium_00{i}', 0, .3, 60, 14) for i in (0, 1, 3, 4)],
    'hurt': [('719053', 0, .4, 80, 0), ('547209', 0, .4, 80, 0), ('257709', .2, .6, 80, 0)],
    'gun_aa12': [('865986', 0, .6, 30, 0), ('163455', 0, .65, 30, 0), ('266977', 0, .6, 30, 0)],
    'gun_ksg': [('660299', 0, 1.6, 30, 0), ('257963', 0, 1.5, 30, 0), ('427595', 0, 1.5, 30, 0)],
    'pump': [('449614', 0, .5, 80, 0), ('613801', 0, .62, 80, 0)],
    'shell_in': [('432141', 0, .3, 80, 0), ('432141', .5, .35, 80, 0)],
    'far': [('541164', 0, 2.4, 40, 0), ('876006', 0, 2.4, 40, 0)],
}

def load(stem):
    hits = [f for f in glob.glob(os.path.join(SRC, '**', stem + '*'), recursive=True) if '(1)' not in f]
    if not hits:
        sys.exit(f'missing {stem} under {SRC}')
    return read(sorted(hits)[0])

def read(path):
    raw = subprocess.run(['ffmpeg', '-v', 'error', '-i', path, '-ac', '2', '-ar', str(SR),
                          '-f', 'f32le', '-'], capture_output=True).stdout
    return np.frombuffer(raw, dtype=np.float32).reshape(-1, 2).copy()

def shape(x, low, treble):
    """A low cut (12 dB an octave) and a treble shelf, without shifting anything in time."""
    f = np.fft.rfftfreq(len(x) * 2, 1 / SR)
    g = (f / low) ** 2 / (1 + (f / low) ** 2)
    g *= 1 + (10 ** (treble / 20) - 1) * (f / 700) ** 2 / (1 + (f / 700) ** 2)
    return np.fft.irfft(np.fft.rfft(x, len(x) * 2, axis=0) * g[:, None], axis=0)[:len(x)]

def loudness(x):
    """The loudest 50 ms, as heard (what is under 150 Hz counts for little)."""
    y = (shape(x, 150, 0) ** 2).mean(1)
    n = min(int(.05 * SR), len(y))
    return np.sqrt(np.convolve(y, np.ones(n) / n, 'valid').max())

def save(name, x, q=5):
    p = subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 'f32le', '-ar', str(SR), '-ac', '2',
                        '-i', '-', '-c:a', 'libvorbis', '-q:a', str(q), os.path.join(OUT, name + '.ogg')],
                       input=x.astype(np.float32).tobytes())
    assert p.returncode == 0, name

for name, cuts in CUTS.items():
    want = loudness(read(os.path.join(SYNTH, name + '.wav')))
    for k, (stem, start, longest, low, treble) in enumerate(cuts, 1):
        x = shape(load(stem)[int(start * SR):], low, treble)
        m = np.abs(x).max(1)
        on = int(np.argmax(m > m.max() * .06))
        x = x[max(0, on - int(.003 * SR)):][:int(longest * SR)]
        x[:44] *= np.linspace(0, 1, 44)[:, None]
        b = min(int(.3 * len(x)), int(.4 * SR))
        x[-b:] *= ((np.cos(np.linspace(0, np.pi, b)) + 1) / 2)[:, None]
        # (at least 0.12 s: silence after it)
        x = np.pad(x, ((0, max(0, int(.12 * SR) - len(x))), (0, 0)))
        gain = want / loudness(x)
        # louder than full scale: the peaks are rounded off, up to 6 dB of them
        x *= min(gain, 1.8 / np.abs(x).max())
        if np.abs(x).max() > .9:
            x = np.tanh(x / .9) * .9
        save(name if k == 1 else f'{name}_{k}', x)
        print(f'{name}_{k} {stem} {len(x)/SR:.2f} s  loudness {loudness(x):.3f} of {want:.3f}  peak {np.abs(x).max():.2f}')
