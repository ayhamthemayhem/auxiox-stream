# Spike: tempo and key detection (SCAN-009)

**Question.** Is the tempo and key detection in `crates/auxiox-audio` good enough to show
next to tagged values, and where should its confidence thresholds sit?

**Answer.** Yes, with the two changes below (octave folding, a heavier tempogram) and
thresholds of 0.2 for tempo and 0.6 for key. On real music the tempo agrees with Essentia
on three tracks in four, and on four in five once low-confidence readings are hidden. The
key agrees with Essentia about as often as Essentia's own key profiles agree with each
other. The analysis pass as a whole is slower than the spec's target, but most of that
gap was already there before tempo and key (see Speed).

## Method

- 84 tracks sampled at random from a real library of mixed genres, all decoded by the
  scanner's own decoder (`analysis::decode`). Essentia read 78 of them; the six it could not
  open are left out of every comparison.
- Reference: Essentia 2.1-beta6-dev. Tempo from `RhythmExtractor2013` (multifeature).
  Key from `KeyExtractor` with five profiles (`temperley`, `krumhansl`, `edma`, `bgate`,
  `shaath`). Essentia is another detector, not ground truth.
- Tempo agreement: "same" is within ±2%. "Related" is a ratio of 2, ½, 3, ⅓, 3:2, 2:3,
  4:3 or 3:4 within 3%: the same music counted at another metrical level. Anything else
  is "unrelated".
- Key agreement: the MIREX weighted score (1 same key, 0.5 a fifth, 0.3 relative, 0.2
  parallel), and an exact-match rate.
- Tools, kept in the repository so this can be rerun:
  - `cargo run --release -p auxiox-scanner --example tempo_key -- FILE...` prints tempo,
    key and chroma as JSON lines. With `AUXIOX_DUMP_ONSETS=DIR` it also saves each
    file's onset envelope.
  - `tempo_key --onsets DIR/*.onset` estimates tempo from saved envelopes in seconds,
    so the tempo stage can be tuned without decoding again. `TEMPO_PARAMS` overrides
    the defaults (`tempo::Params`).
  - `examples/analysis_speed.rs` times decoding, tempo and key, and the whole pass.

## Tempo

The first version weighted the beat salience with a log-normal prior around 120 BPM and
searched 50–220 BPM. It matched Essentia on 56% of tracks. Of the rest, a third were read
at 50–60 or 180–220 BPM, where Essentia had the same music at about 90–120.
Autocorrelation peaks at every multiple of the beat period, so it alone cannot tell
55 from 110.

| Variant (78 tracks) | Same | Related | Unrelated | Outside 70–180 |
|---|---|---|---|---|
| First version (prior σ 1 octave, tempogram weight 0.25) | 56% | 26 | 8 | 15 |
| Narrower prior (σ 0.6 octave) | 65% | 19 | 8 | 3 |
| Narrower search range (60–200) | 58% | 23 | 10 | 11 |
| Fold into 70–180, tempogram weight 0.25 | 69% | 17 | 7 | 0 |
| **Fold into 70–180, tempogram weight 0.4 (shipped)** | **74%** | **14** | **6** | **0** |

What changed:

- **Folding.** The search still covers 50–220 BPM. The final reading is then doubled or
  halved into 70–180. Narrowing the search range or the prior did worse: when the true
  beat falls outside the window, the next-best peak is often unrelated (one track went
  from 52.5 to 207 instead of 105).
- **Fold after beat tracking, not before.** Beats are tracked and the BPM fitted at the
  strongest pulse; only the number is folded. Folding first made the beat tracker look
  for beats at twice the pulse rate, where half of them are empty. That dropped the
  confidence of well-locked tracks from about 0.9 to under 0.1.
- **Tempogram weight 0.4.** With folding taking care of the extremes, more weight on the
  Fourier tempogram helps: 0.5–1.0 reach 76%. But above 0.4, a synthetic hip-hop beat at
  87.5 BPM (kick on 1 and the "and" of 2, hats on eighths) reads 175. 0.4 keeps every
  synthetic case exact, and the difference on real music is one track.
- Choosing among ×2 and ×3 (or ×½ and ×⅔) by salience, instead of plain doubling and
  halving, did 2–3 points worse.

**Precision.** When the two agree, the median difference is 0.20 BPM.

**Threshold.** Confidence is how periodic the onsets are, times how much of the track
keeps a steady beat.

| Confidence ≥ | Readings kept | Same as Essentia | Unrelated kept |
|---|---|---|---|
| 0 | 100% | 74% | 6 |
| 0.1 | 95% | 77% | 5 |
| 0.15 | 91% | 79% | 3 |
| **0.2** | **83%** | **82%** | **2** |
| 0.3 | 77% | 80% | 2 |
| 0.4 | 68% | 81% | 2 |

0.2 hides one reading in six and two thirds of the unrelated ones. Higher thresholds hide
more tracks without improving agreement. Octave disagreements do not track confidence:
both readings are usually confident. That is a matter of counting, not of error.

**Silence.** Digital silence with a burst of dither at the start (how the fixture library
writes "silent" tracks) produced a steady-looking 107.65 BPM at confidence 0.20–0.25,
because the onset envelope is normalised. Tracks whose RMS level is below −60 dBFS over
the whole track now get neither tempo nor key.

## Key

| Our key against Essentia's profile | MIREX score | Exact |
|---|---|---|
| temperley | 0.62 | 51% |
| krumhansl | 0.61 | 53% |
| edma | 0.60 | 49% |
| bgate | 0.62 | 54% |
| shaath | 0.60 | 51% |

Essentia's profiles score 0.63–0.89 against each other on the same tracks (temperley
against edma 0.63, krumhansl against shaath 0.89). Against the majority of Essentia's five
answers, ours is:

| Same | A fifth | Relative | Parallel | Unrelated |
|---|---|---|---|---|
| 53% | 12% | 6% | 4% | 26% |

Other key profiles applied to our chroma did not do better across the board. For example,
Temperley 1999 reached 0.66 against Essentia's temperley profile but was lower against the
other four. The shipped profiles stay Temperley–Kostka–Payne (2007).

**Threshold.** Confidence is the Pearson correlation of the track's chroma with the best
key profile.

| Confidence ≥ | Keys kept | Same | Unrelated kept | Dropped |
|---|---|---|---|---|
| 0 | 100% | 53% | 26% | none |
| 0.5 | 96% | 55% | 23% | 3 unrelated |
| **0.6** | **87%** | **60%** | **18%** | **8 unrelated, 1 fifth, 1 relative** |
| 0.7 | 72% | 62% | 18% | 10 unrelated, 6 same, 6 near |

0.6 removes most unrelated keys without hiding any key Essentia agrees with. Above that,
agreeing keys start to go.

## Speed

Measured on an Apple M4 with 4 threads, over 40 random 16-bit/44.1 kHz stereo FLACs
(2.6 hours of audio). Files were read once first, so the timings are CPU, not disk.

| Work | 4 threads | 1 thread |
|---|---|---|
| Decode only | 33.8 tracks/s | 10.0 tracks/s |
| Decode, tempo and key | 14.7 tracks/s | 4.6 tracks/s |
| Whole analysis pass (loudness, true peak, Chromaprint, tempo, key) | 6.7 tracks/s | 2.0 tracks/s |

Per track on one core: about 100 ms decoding, 115 ms tempo and key, and 285 ms loudness,
true peak and Chromaprint. Spec §5 asks for 20 tracks/s for loudness and fingerprint on
four cores. Without tempo and key, the pass would run at an estimated 9–10 tracks/s (the
tempo and key time subtracted, not measured), so the gap predates this work. Tempo and key add about 30%. Speeding up the pass is open work for M6,
which includes performance tuning. By operation count (not profiled), the onset detector's
1024-point FFT, 86 times per second of audio, is the largest part of the tempo and key
cost.

## Open

- The comparison is against another detector. A hand-annotated set would settle the
  octave choices that both detectors make confidently and differently. Of the five left,
  four are ours at 140–180 BPM against Essentia's 70–90.
- Key agreement varies by genre: highest on jazz and rock (8 of 11 each), lowest on
  electronic (3 of 12) and R&B (4 of 12). The sample is too small to say why.
