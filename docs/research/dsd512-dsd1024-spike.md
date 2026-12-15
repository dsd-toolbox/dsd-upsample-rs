[dsd-upsample-rs](../../README.md) › [Documentation](../README.md) › Research › DSD512 and DSD1024 spike

# Research spike: building DSD512 and DSD1024 output

Status: **research note, no code** (issue #100, companion to #71; design note
[DSD512 and DSD1024 design](../dsd512-1024-design.md) is "the design note" below, its issue is #72).
Written 2026-12-10.

## Contents

- [How to read this note](#how-to-read-this-note)
- [Summary](#summary)
- [1. Implementations to learn from](#1-implementations-to-learn-from)
- [2. Papers that matter](#2-papers-that-matter)
- [3. What this means for our design](#3-what-this-means-for-our-design)
- [4. Pass limits](#4-pass-limits)
- [5. Sources](#5-sources)

## How to read this note

Every claim carries one of three marks:

- **[src]** read in the tool's own source code in this spike.
- **[doc]** read in documentation, a standard's abstract, a mailing-list post or a developer's
  own statement in a forum thread.
- **[hearsay]** heard of, or from a secondary source or my background knowledge, **not verified here**.

What was *not* done: no paper was read in full. Most AES papers are behind a paywall; for them
only the publisher's abstract and bibliographic record were read (via a web search, see
[sources](#5-sources)). Where a "what it gives us" sentence goes beyond the abstract, it is
background knowledge and is marked [hearsay]. Nothing was measured; no figure here is a new
measurement. A reference that could not be found was left out (two Angus papers on 1-bit
dither were found by search, but their links answered 404, so they are not listed).

## Summary

1. **Few open implementations write DSD512 or higher.** The only open modulator found that writes
   DSD (SoX-DSD) is LGPL, and the only documented high-rate modulator family (HQPlayer) is
   closed and known only from the developer's forum statements. We have nothing to copy and
   little to compare with; the validation by dsd-measure is the reference.
2. **The theory is on our side.** Order 6 gains 3·(2L+1) = 39 dB of in-band noise per doubling of
   the rate (textbook rule); our own measured step DSD128 to DSD256 is 38.7 dB. So the
   modulator alone should reach about 235 dB at DSD512 and about 274 dB at DSD1024
   (extrapolation, not measured).
3. **That makes the in-band pass limits too weak to mean much.** The 32-bit WAV source already
   limits SINAD to 191.8 dB, which DSD256 reaches. "Not lower than DSD256" is therefore
   met by any working modulator and says nothing about the new rates unless the source and
   decoder go beyond 32 bits ([section 4](#4-pass-limits)).
4. **The risks are not in-band but in time scales and out-of-band noise:** the "64 clipped
   samples" reset rule shrinks from 5.7 µs to 1.4 µs; the linear NTF prediction used for the
   out-of-band limit is known to be approximate for 1-bit; idle tones and limit cycles at the new rates have
   not been looked at.
5. **Ten follow-ups are proposed** ([section 3.5](#35-proposed-follow-ups)); none is filed yet.

## 1. Implementations to learn from

### 1.1 Table

| Tool | Highest DSD rate it reaches | How | Licence | Reusable as an idea | What it gets wrong or leaves open | Mark |
|---|---|---|---|---|---|---|
| **HQPlayer** (Signalyst, J. Laako) | DSD1024 stated by the developer; modulators named for DSD512+ and DSD1024 | Own modulators (names in the developer's posts: ASDM5, ASDM7, EC variants, "512+fs" variants, AHM7EC8B); order only implied (5th and 7th) | Proprietary, no source | Per-rate NTF families; a "512+fs" family that gives up bandwidth for headroom (see below); the observation that the result depends on the DAC chip | Unknown: no source, no measurements published by the author in what was read. User reports of audible differences between modulators are anecdotal | [doc] developer statements in one Roon thread; modulator internals unknown |
| **SoX-DSD** (M. Rullgård's fork of SoX) | Not read from the source; the design allows any output rate SoX can resample to | `sdm` effect: filter-per-rate tables, optional trellis search (in the source header: references Reefman and Janssen 2002, Harpe 2003, the Delta-Sigma Toolbox) | LGPL 2.1 or later in `sdm.c` (header read); the fork as a whole GPL | The reference list above; the idea of a path search over the last N decisions | In our own black-box runs `sdm-8` at DSD256 and `clans-8` at DSD64 and DSD256 lost stability on a 60 s 0 dB SACD tone ([DSD measurements](../measurements-dsd.md)); the author's mailing-list post blames noise in the DSD128 input and advises a low-pass | [src] file header only, [doc] mailing list, our own black-box measurement |
| **FFmpeg** | None: DSD is decode only | Decoders `dsd_lsbf`, `dsd_msbf` (and planar) to float planar; DSF and DSDIFF demuxers | LGPL 2.1+/GPL | Nothing for modulation; the demuxer shows how container fields are read | No DSD encoder or DSF muxer found; absence only shown by listing and one search, not by exhaustive search | [src] doxygen of `dsddec.c`, `dsfdec.c`; absence [hearsay] |
| **Delta-Sigma Toolbox / python-deltasigma** | Any (a design tool, not an encoder) | NTF synthesis, CRFB/CIFB realisation, state scaling, simulation | BSD-2-Clause (python-deltasigma); Toolbox on MATLAB File Exchange | Already used by `tools/gen_tables.py` ([PROVENANCE](../../PROVENANCE.md)) | Designs assume the linear quantiser model; nothing about DSD file output | [doc] repository and PROVENANCE |
| **dsd-measure**, Archimago's "perfect DAC" method | Measurement, any rate the decoder accepts | Software decode through a high-order filter then PCM analysis | MIT OR Apache-2.0 (dsd-measure); method only (Archimago) | The measurement set of #71 | Rate limits at 512 and 1024 not yet known; companion item dsd-measure-work#49 | [doc] |
| Closed players and editors that convert to DSD (Audirvana, Roon, JRiver, Pyramix, Korg AudioGate, Weiss Saracon, foobar2000 plugins, dsd2dxd, DAC firmware that re-modulates) | Not established | Not established | Mostly proprietary or decode only | None used | Roon and Audirvana appear in this repository only as *players* in the forum threads of the design note; the others were **not examined** | [hearsay] |

### 1.2 Notes on the two modulators that matter

**HQPlayer.** The only documentation found of the rate-specific design is one developer reply in a
Roon thread ([5.11 EC modulators and AHM](https://community.roonlabs.com/t/further-information-on-5-11-ec-modulators-and-ahm/292696)).
It says [doc, developer]: the "512+fs" variants use a different noise-shaping curve that gives
more headroom in the 100 kHz band at the cost of music bandwidth (as relayed, from 200 kHz at DSD512
to 100 kHz); ASDM7EC-fast "works fine also at DSD512"; for DSD1024 the developer recommends
AHM7EC8B; modulators "can sound different on different DAC chips". The user-facing
bandwidth in that statement is the *band where noise is kept low*, which is what our "wide" tables
did at DSD64 to 256 and the default tables no longer do ([modulator design](../modulator-design.md#the-earlier-tables)).
The manual that a search returned (version 3.14, Sonore mirror) could not be read as text
and is not cited. **What we do not know:** order, NTF, or stability limit of any HQPlayer modulator.

**SoX-DSD.** Its header lists the same three references we use (Reefman and Janssen, Harpe,
Schreier). `PROVENANCE.md` says SoX source was not consulted for the library's design; this
spike opened only the licence and reference header of `sdm.c` (the first 60 lines) to
get licence and references, and read no code. Its behaviour at DSD512 and above is unknown;
a black-box run at 22.5792 MHz is a cheap follow-up ([3.5](#35-proposed-follow-ups)).

### 1.3 What the survey does not support

- No source found writes DSD1024 at a verified quality with published numbers other than HQPlayer's
  own claims. Anything we say about "industry practice" at DSD1024 is therefore [hearsay].
- DSD512/1024 DAC support is user-reported ([design note](../dsd512-1024-design.md#players-and-dacs)).

## 2. Papers that matter

Ranked by how much each changes what we do. "Seen" says what was read in this spike:
**abstract**, **record only** (title, authors, year, venue confirmed with Crossref or the
publisher, nothing else), **book/known** (cited from the textbooks listed in `PROVENANCE.md`,
not opened). Links are in the [sources list](#5-sources). AES sites answered 403 to
automated fetches, so those records were confirmed by search results only.

| # | Paper | Authors, year | Seen | What it gives us |
|--:|---|---|---|---|
| 1 | *An empirical study of high-order single-bit delta-sigma modulators*, IEEE TCAS-II 40(8) | R. Schreier, 1993 | record only | Basis of our NTF design: optimised zeros and the rule that an out-of-band gain H_inf below about 1.5 keeps a 1-bit loop stable in practice (the Lee criterion is a rule of thumb, not a proof). Our default H_inf 1.36 is inside it; see 3.1. |
| 2 | *Understanding Delta-Sigma Data Converters*, Wiley/IEEE | R. Schreier, G. Temes, 2005; 2nd ed. with S. Pavan, 2017 | book/known | CRFB/CIFB structures, state scaling, high-order stability, the in-band noise law (3(2L+1) dB per octave of oversampling). The chapter on high-order modulators is the authority for 2.2 below. |
| 3 | *Super-audio CD: an introduction*, IEEE Signal Processing Magazine 20(4) | E. Janssen, D. Reefman, 2003 | record only | Format overview by the Philips side; its closing section is on high-quality DSD generation. Check what the format assumes about the filters before we rely on it for DSD512. |
| 4 | *Signal processing for Direct Stream Digital: a tutorial for digital sigma delta modulation and 1-bit digital audio processing* (Philips white paper, also referenced by SoX-DSD) | D. Reefman, E. Janssen, 2002 | not opened; link in SoX header is dead | The standard tutorial on DSD modulators and 1-bit processing. Worth finding a copy; not found online. |
| 5 | *Why 1-bit sigma-delta conversion is unsuitable for high-quality applications*, AES 110th Convention, preprint 5395 | S. Lipshitz, J. Vanderkooy, 2001 | abstract | Argues that a properly dithered single-stage 1-bit modulator is in constant overload and cannot be perfect. This is the strongest argument against our whole approach; our answer is the measurement (3.1). |
| 6 | *Why Direct Stream Digital is the best choice as a digital audio format*, AES 110th, preprint 5396 | P. Nuijten (as listed), D. Reefman, 2001 | abstract | The reply from the Philips side: 1-bit streams can be dithered so no artefacts appear from 0 to 100 kHz. Says dither is workable; we do not rely on 1-bit dither at all (3.1). |
| 7 | *Description of limit cycles in sigma-delta modulators*, IEEE TCAS-I 52(6) | D. Reefman, J. Reiss, E. Janssen, 2005 | record only | Limit cycles and idle tones in the loop. Our order 5 settles to a fixed pattern on silence ([DSD measurements](../measurements-dsd.md)); this is the paper to read before judging whether the new rates need the same check. |
| 8 | *Trellis noise-shaping converters and 1-bit digital audio*, AES 112th, preprint 5615 | H. Kato, 2002 | abstract | Trellis (Viterbi) search over the 1-bit decisions improves stability, SNR and tonal behaviour. Reference for the look-ahead idea (3.3). |
| 9 | *Efficient trellis-type sigma delta modulator*, AES 114th, preprint 5845 | P. Harpe, D. Reefman, E. Janssen, 2003 | abstract (via search) | A trellis at about a quarter of the earlier CPU cost. Matters because cost is our limiting factor at DSD1024. |
| 10 | *Look-ahead based sigma-delta modulation* (book), Springer | E. Janssen, A. van Roermund, 2011 | record only | Collects look-ahead, trellis and "efficient trellis" methods with their costs. |
| 11 | *Enhanced sigma delta structures for Super Audio CD applications*, AES 112th, preprint 5616 | D. Reefman, E. Janssen, 2002 | record only (search) | Philips' own improvements of loop structures for DSD. Not read; candidate for a closer look. |
| 12 | *The structure of quantization noise from sigma-delta modulation*, IEEE Trans. Commun. 29(9) | J. Candy, G. Benjamin, 1981 | record only | The classic on why the quantiser error is not white at low order, hence why the linear noise model fails for simple loops. |
| 13 | *An analysis of nonlinear behavior in delta-sigma modulators*, IEEE Trans. Circuits Syst. 34(6) | B. Ardalan, J. Paulos, 1987 | record only | The effective quantiser gain of a 1-bit quantiser depends on the input; so the NTF-times-white-noise prediction is approximate (4.3). |
| 14 | *Effective dithering of sigma-delta modulators*, ISCAS 1992 | S. Norsworthy, 1992 | record only | Dither in the loop to break limit cycles; the 1-bit version is what Lipshitz and Vanderkooy discuss. |
| 15 | *Stability tests for single-bit sigma-delta modulators with second-order FIR noise transfer*, ISCAS 1992 | R. Schreier, Y. Yang, 1992 | record only | Source of the empirical stability tests behind the 1.5 rule; compare with our 60 s acceptance gate. |
| 16 | *On the stability of interpolative sigma delta modulators*, ISCAS 1991 | S. Hein, A. Zakhor, 1991 | record only | A stability analysis for loops with a 1-bit quantiser. Background. |
| 17 | *Improved stability and performance from sigma-delta modulators using 1-bit vector quantization*, ISCAS 1993 | J. Risbo, 1993 | record only | An early look-ahead idea; read for the stability argument. |
| 18 | *On half-band, third-band, and Nth-band FIR filters and their design*, IEEE TASSP 30(5) | F. Mintzer, 1982 | record only | Half-band theory behind our interpolation stages; confirms equal pass and stop-band ripple, so a stage's ripple is set once. |
| 19 | *Optimum FIR digital filter implementations for decimation, interpolation, and narrow-band filtering*, IEEE TASSP 23(5) | R. Crochiere, L. Rabiner, 1975 | record only | Multistage interpolation design: the path to 352.8 kHz and then ×2 stages. |
| 20 | *Interpolation and decimation of digital signals: a tutorial review*, Proc. IEEE 69(3) | R. Crochiere, L. Rabiner, 1981 | record only | Polyphase forms; what a ×2 stage costs per output sample. |

Further references already in [PROVENANCE](../../PROVENANCE.md): Lee 1987 (MIT thesis, cited by the
textbook; not opened here), Candy 1985, Kenney and Carley 1993 (CLANS). Standards: AES17
(measurement of digital audio equipment; the current edition is AES17-2020, which replaced AES17-2015)
for idle-channel noise and dynamic range definitions; only the publisher's preview page was found.

### 2.1 Where a paper contradicts what the design note assumes

None contradicts it outright. Two come close:

- **Lipshitz and Vanderkooy (#5)** say a 1-bit loop that is properly dithered is permanently
  overloaded and cannot reach the quality of a multi-bit system. Our design is **not dithered at
  1 bit** (the optional TPDF dither is ±1 LSB at 24 bits, on the PCM before the modulator,
  [design](../design.md)), so it is not the case they argue about. It
  sits on the side of the argument that says an un-dithered high-order loop with a reduced
  input range is acceptable for audio, and that is something our measurements, not the papers, have to
  show.
- **Schreier (#1)** gives H_inf of about 1.5 as the empirical stability line. Our 1.36 is more
  conservative, so it agrees; the note's claim that "the stable input range carries over" is correctly
  listed as **cannot be assumed**.

### 2.2 Order and the in-band law (the extrapolation behind this note)

Textbook rule (Schreier and Temes, #2): with order L and the noise-transfer zeros optimised over
the band, in-band quantisation noise falls by 3(2L+1) dB for each doubling of the oversampling
ratio. For L = 6 that is 39 dB. Our measurement DSD128 to DSD256 at order 6 was 38.7 dB
(157.1 to 195.8 dB SINAD at −3 dB SACD, [modulator design](../modulator-design.md#result)). Extrapolating the same
step gives about 235 dB at DSD512 and 274 dB at DSD1024. This is an extrapolation, not a
measurement. Two limits apply: the quantiser model is approximate for 1 bit (#13), and the loop's
f64 arithmetic carries a rounding floor, estimated in [3.6](#36-rounding-floor-of-the-modulator-state-f9) at 330 dB or more.

## 3. What this means for our design

### 3.1 Assumptions confirmed

- **Order 6, NTF zeros over 0 to 20 kHz, H_inf 1.36.** Inside the empirical stability rule
  (#1); gains 39 dB per rate step by theory (#2), as measured at the last step.
- **Audio-band-only zeros.** At 22.58 and 45.16 MHz the oversampling is so large that in-band
  noise needs no help; the choice is not contradicted by anything read.
- **One modulator rule for all rates and no 1-bit dither.** Consistent with the Philips side
  (#6) and not the case Lipshitz and Vanderkooy argue (#5). Our evidence has to be the
  measurement.
- **Same half-band coefficients at the new stages.** Half-band ripple is fixed by length (#18)
  and the pass band, 80 kHz, is a smaller and smaller fraction of the stage's rate. The
  maths is textbook; the exact numbers are in the design note and were not rechecked here.
- **Decimate to 352.8 kHz and re-interpolate; no DSD-to-DSD path.** Nothing read argues for a direct path.

### 3.2 Assumptions at risk

1. **The reset after 64 clipped samples is sample-count based.** 64 samples are 5.7 µs at DSD256, 2.8 µs at DSD512 and 1.4 µs at DSD1024. At a higher rate a
   shorter burst triggers a reset, and the loop's absolute time constants also shrink. Whether the stable range holds is
   measured per rate in the note, but *this particular rule* was not listed as rate dependent.
   Evidence needed: the stability study with the reset count set in time, not samples.
2. **The out-of-band prediction "within 3 dB of `design.py`"** uses a linear NTF model, and the
   effective quantiser gain of a 1-bit quantiser depends on the input level (#13). The 3 dB
   limit has not been shown to hold even at DSD64 to 256, where the data exist. Check there first.
3. **Idle tones.** Order 5 locks into a fixed pattern on silence at the existing rates (measured).
   Limit cycles are the subject of #7; at DSD512 and DSD1024 the same family of patterns
   may appear at other frequencies, and the idle-tone limit in the note references the DSD256 floor
   (−213 dBFS idle noise at DSD256, measured), which the decoder may not resolve (4.4).
4. **Reference decoder precision.** The note says the 24-bit grid of the reference decoder, not the modulator, may set
   the figure at 200 dB. Then it also sets the figure at 235 and 274 dB.
5. **Speed.** Cost is extrapolated as O(rate); the real cost depends on whether the serial
   6th-order recursion keeps its cache and register behaviour at twice the block size. Not measured.
6. **Out-of-band noise at the DAC.** Our NTF's out-of-band gain is fixed (H_inf 1.36), so the total
   noise power is roughly fixed and falls in density as the rate rises; but what a DAC's analogue
   filter does with the shaped noise above 100 kHz is not in any paper read here. HQPlayer's developer
   treats this band as a design variable (1.2).

### 3.3 Ideas worth trying

1. **Spend the surplus in-band margin.** With 235 dB and above, there is far more in-band suppression than any source
   or decoder can carry. A lower H_inf (more stable, lower hot-input overload counts, perhaps a higher input limit) or zeros
   spread to 50 to 100 kHz (like the earlier "wide" tables) could buy lower ultrasonic noise or more headroom for the
   cost of a few tens of dB that cannot be measured anyway. The developer's "512+fs" family is the same trade ([doc]).
2. **Per-rate input limit.** Same reasoning: look at limits between 0.51 and 0.6 at the new rates with a lower H_inf.
3. **Trellis / look-ahead (#8, #9, #10).** Cost is exponential in depth, so probably not for DSD1024;
   it may be worth a trial at DSD512 only to see if tonal behaviour or hot-input stability improves, not in-band noise.
4. **Black-box SoX-DSD at DSD512** to learn how far an existing open modulator gets, using our own meter.
5. **Float64 test sources and a wider-precision decoder** so the in-band lines mean something (4.1).
6. **SIMD across channels, not across time.** The recursion is serial per channel, so bit-identical
   vector code has to put one channel (or one stream) per lane with the summation order fixed. This is from
   general knowledge [hearsay], not from any paper read here.

### 3.4 Where the plan stands

Steps 1 to 4 of #71 are merged or in review, step 5 (performance) and step 6 (validation) are ahead.
Nothing in this note changes the order; ideas 3.3.5 and the checks of 3.2.1 and 3.2.2 belong *before* step 6.

### 3.5 Proposed follow-ups

Size: S under a day, M a few days, L more. Model label: the model that should take it
(`model: sonnet` is the default; none needs a larger one). **None is filed yet**: the Developer's
forge tool has no "create issue" command, so they are listed here for filing.

| # | Follow-up (one line) | Size | Model |
|--:|---|:-:|---|
| F1 | Make the 64-sample clipped-state reset a time rule (or measure it per rate) and rerun the stability study at DSD512 and DSD1024. | M | sonnet |
| F2 | Check the out-of-band prediction of `design.py` against measurement at DSD64, 128 and 256 before using it as a pass limit at 512 and 1024. **Done in 3.9: the prediction is 4 to 21 dB too high, mostly 15 to 20; use the DSD256 offset.** | S | sonnet |
| F3 | Add 64-bit float synthetic sources and a decoder precision check to the measurement set, so the in-band lines are not source-limited (companion in dsd-measure-work#49). | M | sonnet |
| F4 | Idle-tone survey (silence, DC offsets, ±1 LSB) at the new rates for orders 5 to 8, using #7 for the expected tone positions. | M | sonnet |
| F5 | Sweep H_inf and the input limit at DSD512 and DSD1024 to trade the in-band surplus for stability and lower out-of-band noise. **Done in 3.8: default kept, H_inf 1.25 is the candidate.** | M | sonnet |
| F6 | Design and measure an optional wider-zeros table (zeros to 50 or 100 kHz) for the new rates. **Design done in 3.7; the loop measurement is still to run (`tools/modulator/wide_zeros.sh`).** | M | sonnet |
| F7 | Black-box run of SoX-DSD `sdm` at 22.5792 MHz and 45.1584 MHz through the same meter (no source read). | S | sonnet |
| F8 | Try a short trellis or look-ahead at DSD512 only, on hot input and idle tones; stop if cost is more than 4× the plain loop. **Done in 3.10: stop. Depth 1 costs 4.1x the plain loop and does not keep the loop stable; depth 2 is over the rule by count.** Depth d costs 2^(d+2)-2 state updates per sample: 3x (d=1) and 7x (d=2) the library loop by count. | L | sonnet |
| F9 | Estimate the f64 rounding floor of the modulator state at the new rates, and decide if a compensated sum is needed. **Done in 3.6: 330 dB or more, no compensated sum.** | S | sonnet |
| F10 | Find and read the Reefman and Janssen tutorial (#4) and the AES17 definitions of idle-channel noise and dynamic range; amend the validation plan. | S | sonnet |

On filing: the follow-ups are to be linked from #71 once filed.

### 3.6 Rounding floor of the modulator state (F9)

An estimate on paper, not a measurement. The loop (`crates/dsd-upsample/src/modulator.rs`) keeps
its states in f64 (unit roundoff 2^-53, about 1.1e-16) and clips them at 1.5. Each state update
does a handful of multiply-adds, each rounded; the states are scaled to about ±1.

- **Size of the injection.** One rounding on a value near 0.5 has an rms of ulp/√12, about 3e-17.
  With four to five roundings per update, 3e-17 per state is a fair figure; 3e-16 (ten times more) covers
  states near the clip and the correlation of the roundings.
- **Where it shows.** An error added at a state is not shaped like the quantiser error. The worst
  place is the first integrator, where it reaches the output like input noise (unshaped); later
  states are shaped at least as much. Take the worst case: white, input-referred, over the whole
  band up to fs/2. The part that falls in 0 to 20 kHz is √(2·20 kHz / fs) of it: 0.059 at DSD256, 0.042
  at DSD512, 0.030 at DSD1024.
- **Result,** against a signal of 0.7 rms (full-scale sine; −3 dB gives 3 dB less):

| Rate | fs | Floor at 3e-17 | Floor at 3e-16 | Predicted loop noise (2.2) |
|---|---:|---:|---:|---:|
| DSD256 | 11.2896 MHz | about 352 dB | about 332 dB | 196 dB (measured) |
| DSD512 | 22.5792 MHz | about 355 dB | about 335 dB | about 235 dB |
| DSD1024 | 45.1584 MHz | about 358 dB | about 338 dB | about 274 dB |

The floor is at least 60 dB under the predicted figure at both new rates, even with the tenfold
margin. Added in power, it moves the DSD1024 in-band figure by far less than 0.001 dB.

**Decision (default, can be undone): no compensated sum.** Reasons: the floor is not the limit; a
compensated (Kahan or double-double) update covers only the sums, not the rounding of the products `a·v`, `b·u`, `c·x`;
it lengthens the loop-carried chain that the branch-free step was arranged to keep short; and it changes
every output bit, so the golden hashes (AGENTS.md, Determinism) would change for no gain. The same floor applies
to the f64 test signal and the f64 resampler stages, which are not better than the loop. The 4.1 plan stands:
report the figure against the prediction as information.

**What would reopen it:** a measurement (F3, with a 64-bit float source and a double-double
reference loop run as a runner job over the same input) that puts the in-band figure within 10 dB of
the floor above. That run was not done here; the host is not for it.

### 3.7 Wider zeros at DSD512 and DSD1024 (F6)

Linear model (`tools/modulator/design.py`, H_inf 1.36, white quantiser noise) and the simulated loop
(`tools/modulator/wide_zeros.sh /tmp/wz 6`, order 6, run on a runner with numpy 2.4.6 and scipy 1.16.2, 11 Dec 2026).
Predicted noise, dBFS (in-band 20 Hz to 20 kHz; ultrasonic 22 to 96 kHz; 100 to 192 kHz):

| Rate | Order | Zeros to | In-band | 22-96 kHz | 100-192 kHz | L1 norm |
|---|---:|---:|---:|---:|---:|---:|
| DSD512 | 6 | 20 kHz (default) | -230.9 | -119.8 | -80.2 | 4.47 |
| DSD512 | 6 | 50 kHz | -185.7 | -123.4 | -81.0 | 4.46 |
| DSD512 | 6 | 100 kHz | -148.3 | -142.2 | -84.3 | 4.42 |
| DSD1024 | 6 | 20 kHz (default) | -270.0 | -158.9 | -119.3 | 4.47 |
| DSD1024 | 6 | 50 kHz | -224.8 | -162.5 | -120.1 | 4.47 |
| DSD1024 | 6 | 100 kHz | -187.4 | -181.3 | -123.4 | 4.46 |

Orders 5 and 7 follow the same pattern in the linear model (script output, same day).

Simulated loop, order 6 (S-3 / S0: SINAD of a tone at -3 dB / 0 dB SACD, dB; noise in dBFS):

| Rate | Zeros to | S-3 | S0 | In-band noise | 22-96 kHz | 100-192 kHz | Hold test 0.51 / 0.55 |
|---|---:|---:|---:|---:|---:|---:|---|
| DSD512 | 20 kHz (default) | 234.0 | 236.7 | -236.4 | -134.9 | -95.8 | 0 blow-ups / 0 |
| DSD512 | 50 kHz | 185.4 | 188.5 | -196.5 | -138.5 | -96.7 | 0 / 0 |
| DSD512 | 100 kHz | 148.2 | 151.2 | -155.1 | -156.6 | -100.1 | 0 / 0 |
| DSD1024 | 20 kHz (default) | 264.2 | 267.0 | -269.4 | -173.9 | -135.3 | 0 / 0 |
| DSD1024 | 50 kHz | 222.2 | 225.5 | -230.1 | -177.6 | -136.1 | 0 / 0 |
| DSD1024 | 100 kHz | 185.0 | 188.2 | -194.3 | -194.1 | -139.4 | 0 / 0 |

Reading:

- The loop agrees with the linear model on the size of the ultrasonic gain (21.7 against 22.4 dB at DSD512, 100 kHz
  band) and on the in-band noise (within 7 dB); its absolute 22 to 96 kHz noise is about 15 dB lower than the model's
  (the model assumes white quantiser noise).
- Zeros to 50 kHz cost 45 to 49 dB of SINAD and gain 3.6 dB at 22 to 96 kHz and under 1 dB above 100 kHz.
  Little gain for the cost.
- Zeros to 100 kHz gain 21.7 dB (DSD512) and 20.2 dB (DSD1024) at 22 to 96 kHz and 3.4 to 4.3 dB above 100 kHz,
  and cost 86 dB (DSD512) and 79 dB (DSD1024) of SINAD. In band they land at 148 to 151 dB (DSD512) and 185 to 188 dB
  (DSD1024), **below the 192 dB that a 32-bit integer source carries** (4.1), so the table, not the source,
  would set the in-band figure.
- Stability is the same: no blow-up on the hold test (5 s per signal) at input limits 0.51 and 0.55 for any band, and the
  L1 norm is the same to within 1 %.
- **Decision: no wider-zeros table is added.** The default (zeros to 20 kHz) stays at DSD512 and DSD1024. Why: the
  ultrasonic noise at the default is already at -135 dBFS (DSD512) and -174 dBFS (DSD1024) at 22 to 96 kHz, far
  below what any DAC analogue stage sets, so the 22 dB gain buys nothing audible, and the price is the in-band
  figure that the new rates exist for. Undo: the tool and the script stay in the tree; a table for a band is one
  `design.py` call and a new row in `tools/gen_tables.py`, nothing in the library changes meanwhile.
  What would change the decision: a DAC that is shown to be limited by noise at 22 to 96 kHz.

### 3.8 H_inf and input limit at DSD512 and DSD1024 (F5)

Simulated loop, order 6, zeros to 20 kHz (`python tools/modulator/sweep_hinf.py OUT.jsonl --rates 512,1024 --orders 6`,
run on a runner, 11 Dec 2026). "Stable to" is the amplitude (fraction of full scale) at which the slowest of four ramps first
blows up. Hot input is a 1 kHz sine and a 64-step random walk at 0.9 of full scale, 3 s each; the counts are
resets plus blow-ups, sine / random walk, per input limit. Noise in dBFS (modulator alone); SINAD in dB.

| Rate | H_inf | Stable to | SINAD -3 dB | SINAD 0 dB | In-band | 22-96 kHz | 100-192 kHz | Hot 0.51 | Hot 0.55 | Hot 0.6 |
|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|
| 512 | 1.45 | 0.542 | 242.7 | 244.8 | -248.7 | -142.7 | -103.3 | 0 / 2 | 0 / 306 | 939 / 14398 |
| 512 | 1.40 | 0.578 | 238.3 | 240.9 | -241.9 | -138.6 | -99.4 | 0 / 0 | 0 / 0 | 0 / 928 |
| 512 | 1.36 | 0.601 | 234.0 | 236.7 | -236.4 | -134.9 | -95.8 | 0 / 0 | 0 / 0 | 0 / 17 |
| 512 | 1.30 | 0.655 | 226.3 | 228.2 | -227.2 | -128.4 | -89.5 | 0 / 0 | 0 / 0 | 0 / 0 |
| 512 | 1.25 | 0.702 | 218.1 | 219.1 | -218.5 | -121.5 | -82.7 | 0 / 0 | 0 / 0 | 0 / 0 |
| 512 | 1.20 | 0.726 | 207.5 | 207.9 | -208.3 | -112.8 | -73.4 | 0 / 0 | 0 / 0 | 0 / 0 |
| 1024 | 1.45 | 0.535 | 265.2 | 267.9 | -274.5 | -182.0 | -142.8 | 0 / 3 | 3 / 655 | 1726 / 29871 |
| 1024 | 1.40 | 0.566 | 265.0 | 267.7 | -273.0 | -177.8 | -138.9 | 0 / 0 | 0 / 0 | 0 / 1840 |
| 1024 | 1.36 | 0.601 | 264.2 | 267.0 | -269.4 | -173.9 | -135.3 | 0 / 0 | 0 / 0 | 0 / 52 |
| 1024 | 1.30 | 0.656 | 261.5 | 263.5 | -261.7 | -166.0 | -128.9 | 0 / 0 | 0 / 0 | 0 / 0 |
| 1024 | 1.25 | 0.701 | 254.7 | 255.3 | -252.8 | -157.5 | -122.2 | 0 / 0 | 0 / 0 | 0 / 0 |
| 1024 | 1.20 | 0.725 | 244.1 | 244.3 | -242.4 | -147.6 | -113.3 | 0 / 0 | 0 / 0 | 0 / 0 |

What it shows:

- **Stability.** The default H_inf 1.36 is clean at the 0.51 and 0.55 limits at both rates; at 0.6 it has a few resets
  on the random walk (17 at DSD512, 52 at DSD1024), which is the edge. From 1.30 down there are none at any limit
  tested, and the stable amplitude is 0.655 or more. At 1.40 and above the loop already resets at 0.55 to 0.6, and
  at 1.45 even at 0.51 (2 to 3 resets): the empirical line of about 1.5 (Schreier, 1) leaves no margin here.
- **Price in band.** From 1.36 to 1.30 the in-band figure drops 9 dB at DSD512 and 8 dB at DSD1024; to 1.20 it
  drops 28 dB and 27 dB. All values stay far above what a source
  or a decoder can carry (192 dB for 32-bit integers, 4.1): at H_inf 1.25 the in-band figure is -218 dBFS (DSD512) and
  -253 dBFS (DSD1024).
- **Gain out of band.** Lowering H_inf from 1.36 to 1.25 lowers the noise at 100 to 192 kHz by 13 dB at DSD512 and
  13 dB at DSD1024, and at 22 to 96 kHz by 13 and 16 dB. Absolute levels at the default are already -135 dBFS
  (DSD512) and -174 dBFS (DSD1024) at 22 to 96 kHz, as in 3.7.
- **Input limit.** With H_inf 1.25 the loop is clean at limit 0.6 (and the stable amplitude is 0.70), so a higher limit would
  be possible there; at 1.36 the limit 0.55 keeps a safe margin. The limit costs nothing measured in the table (these
  levels are far below the limits).

**Decision: no change to the default tables.** H_inf 1.36 and the limit stay at DSD512 and DSD1024. Why: the default is
clean at the limits in use, the in-band figure is not the limit of any real chain, and a change to H_inf is a change to
the golden output (AGENTS.md: changes only on purpose, with the measured effect). Candidate if a reason appears: H_inf
1.25 at both rates, with 13 dB less out-of-band noise, 0.10 more stable amplitude, no hot-input resets up to 0.6, and
still 218 dB (DSD512) and 253 dB (DSD1024) in band; it is one `design.py` call and a row in `tools/gen_tables.py`.
Undo: nothing in the library changes now. What would change the decision: a DAC shown to be limited by noise above
22 kHz, or a hot-input overload seen on real material at the default.

Not covered: orders other than 6 (the sweep takes `--orders`), and wall time of the sweep.

### 3.9 Out-of-band prediction against measurement at DSD64 to DSD256 (F2)

`python3 tools/modulator/oob_check.py` compares the linear prediction of `design.py` (white quantiser noise through the NTF) with the decoded output of the modulator alone (`sim.measure_noise`, -60 dB tone, reference decoder), in the bands 22 to 96 kHz and 100 to 192 kHz, at the audio designs of orders 5 to 8. Result of one run (levels in dBFS, error = measured - predicted):

| DSD | order | 22-96 kHz pred | meas | err | 100-192 kHz pred | meas | err |
|---|---|---|---|---|---|---|---|
| 64 | 5 | -16.6 | -32.8 | -16.3 | -6.4 | -26.0 | -19.6 |
| 64 | 6 | -12.8 | -28.9 | -16.0 | -6.4 | -24.9 | -18.5 |
| 64 | 7 | -11.5 | -28.9 | -17.4 | -6.5 | -25.6 | -19.1 |
| 64 | 8 | -10.9 | -24.5 | -13.6 | -6.6 | -23.7 | -17.1 |
| 128 | 5 | -46.8 | -63.2 | -16.3 | -16.1 | -33.9 | -17.8 |
| 128 | 6 | -41.6 | -58.0 | -16.4 | -12.2 | -31.6 | -19.3 |
| 128 | 7 | -36.6 | -52.0 | -15.4 | -10.8 | -29.1 | -18.4 |
| 128 | 8 | -22.3 | -26.3 | -4.1 | -10.0 | -30.9 | -20.9 |
| 256 | 5 | -79.9 | -95.9 | -15.9 | -46.4 | -62.3 | -15.8 |
| 256 | 6 | -80.7 | -97.0 | -16.3 | -41.1 | -57.0 | -15.9 |
| 256 | 7 | -81.7 | -97.8 | -16.1 | -36.1 | -51.1 | -15.0 |
| 256 | 8 | -79.7 | -95.0 | -15.3 | -28.4 | -39.1 | -10.6 |

- **The absolute prediction does not hold to 3 dB anywhere.** All 24 cases are outside the limit; the worst error is 17.4 dB (22 to 96 kHz) and 20.9 dB (100 to 192 kHz). The measured noise is always *below* the prediction, so a limit "within 3 dB of the prediction" would be failed by a better loop.
- **The offset is nearly constant.** For orders 5 to 7 the error in 22 to 96 kHz is -15.3 to -17.4 dB at every rate (spread 2 dB); in 100 to 192 kHz it is -15.0 to -19.6 dB. The outliers are order 8 at DSD128 (-4.1 dB, 22 to 96 kHz) and at DSD256 (-10.6 dB, 100 to 192 kHz); they are not explained here.
- The cause of the offset is not established by this run. One candidate is the effective quantiser gain of a 1-bit quantiser (#13), which makes the real noise power differ from the unit-power white-noise assumption; a second is the reference level of the prediction. Neither was tested.

Consequence for 4.3: use the second branch of the proposal. The limit is the DSD256 error of the same order applied to the new rates (same offset within 3 dB), not the absolute prediction. Run once, one seed, one settle time; the DSD512 and DSD1024 offsets are not measured here (the tool takes only the audio designs of DSD64 to DSD256).

### 3.10 Look-ahead at DSD512 (F8)

A measurement of the exhaustive look-ahead in `tools/modulator/lookahead.py` (`dsm.c`, depth 1),
with the modulator alone at DSD512, order 6, the balanced design. The candidate bit is chosen
by the least energy of the scaled states after the look-ahead (the study's own criterion; no
other criterion was tried). Run as `python tools/modulator/lookahead.py OUT.jsonl --quick`
on a CI machine; three runs of the same commit gave identical figures, and the cost
agreed within 3%. Depth 2 was not run: by count it costs 7x the plain loop, over the stop rule.

| Figure | Plain loop (depth 0) | Look-ahead depth 1 |
|---|---|---|
| Cost, ns per sample | 30.3 to 31.4 | 126.3 to 129.1 (x4.11 to x4.16) |
| In-band noise 20 Hz to 20 kHz | -236.4 dBFS | -30.8 dBFS |
| Tone at -20, -3, 0 dBFS | SINAD 218, 234, 237 dB | overload (no figure) |
| Hot input holds, overload counts at 0.51 / 0.55 / 0.6 | 0 / 0 / 217 | 260072 / 259921 / 342035 |
| Idle `dc+0.1`, spur | -75 dBFS at 20 Hz | -38 dBFS at 17 kHz |
| Idle `dc+1e-3`, spur | -115 dBFS at 20 Hz | -32 dBFS at 17 kHz |
| Idle `dc+lsb16`, spur | -145 dBFS at 20 Hz | -54 dBFS at 18.6 kHz |

**Verdict: stop.** Depth 1 is over the 4x cost rule (4.1x to 4.2x measured against the plain
loop in the same harness, where the count said 3x), and the loop is not stable with it: it
overloads on every input of the hold survey and on the tones, and the idle spurs move to
17 to 20 kHz at much higher levels. The state-energy criterion over one extra sample looks
too short to steer a sixth-order loop; a longer look-ahead is ruled out by cost, and a
different criterion would be a new study. Nothing changes in the library.

## 4. Pass limits

The limits of the design note ([validation plan](../dsd512-1024-design.md#validation-plan)) checked against the
literature and against what the stream can physically reach. Defaults are chosen here; each is
one that can be undone.

### 4.1 In-band SINAD, THD+N, noise floor ("not lower than DSD256")

- **Consistent in theory:** the law of 2.2 predicts higher figures at every step.
- **Weak in practice:** the measured SINAD of DSD256 order 6 is 191.0 dB at 0 dB SACD, **within 0.8 dB of the 191.8 dB
  that the 32-bit integer WAV source allows** ([DSD measurements](../measurements-dsd.md)). Any modulator at the new rates that is
  as good as the old one meets the limit; a modulator 40 dB worse than predicted
  would also meet it as long as it stays above 192 dB. The limit then cannot find a modulator problem.
- **Proposal (default):** keep the limit as pass/fail, **and** add a lower-bounded one that the
  tool can only fail on a real defect: use 64-bit float or synthetic DSD sources, require at least
  the DSD256 figure, and report the figure against the predicted 235 and 274 dB as
  information, not as a limit, until the measurement floor of the decoder (3.2.4) is known (F3, F9).

### 4.2 Idle tones

"No tone above the DSD256 noise floor plus 6 dB." Literature (#7, #14) says tones are expected for
low-order loops and some orders on silence; the existing data show order 5 doing it. At the new rates
the floors drop, so the limit becomes *stricter* and may be below the decoder's own floor.
**Proposal:** limit = higher of (DSD256 floor + 6 dB, decoder floor + 6 dB); report both and the decoder floor. Keep all DC offsets in the idle set (they are the usual trigger of limit cycles, #7).

**Measured (idle-tone survey F4, 11 Dec 2026).** `tools/modulator/idle.py` ran its full set: DSD256, DSD512 and DSD1024, orders 5 to 8, 19 inputs each (silence, DC at +-1 LSB of 24 and 16 bit, +-1e-4, +-1e-3, +-1e-2, +-0.1, +-0.25, a full-rate alternating +-1 LSB pattern, a 1 kHz square wave at +-1 LSB), 228 runs in all. Each run settles 0.3 s, then decodes to 352.8 kHz and analyses 2^18 points in 20 Hz to 20 kHz.

- **No overload, no limit cycle.** In all 228 runs: 0 blow-ups, 0 clipped states, 0 resets, and no period of 65536 bits or shorter in the last second of any DC input.
- **Silence and the alternating +-1 LSB input show no tone.** The strongest 21-bin peak stays below the rest of the band noise in all 12 configurations (the tool flags a tone at +6 dB above it). It comes closest, within about 6 dB of the noise, for order 6 at all three rates, for order 5 and 7 at one rate each (alternating input: DSD256 order 5, DSD1024 order 7) and on DSD1024 order 6 (alternating, -1.3 dB); none crosses the limit.
- **The "tone" flag of the tool is true for every non-zero DC and every square-wave input, by construction**: the input itself is the peak (at the 20 Hz edge of the band for DC). It must not be read as a finding; only silence and the alternating inputs test for idle tones. The DC rows show instead that the decoded DC level is reproduced (for example `dc+lsb24` stands 19 to 81 dB above the in-band noise, rising with rate and order).
- **The in-band noise floor on silence** (20 Hz to 20 kHz, decoder included) falls with rate and order from -196 dBFS (DSD256, order 5) to -274 dBFS (DSD1024, orders 6 and 7); the lowest values are below any decoder floor of a real DAC, so the "decoder floor + 6 dB" branch of the proposal above decides the limit at DSD512 and DSD1024.

Spur minus in-band noise (the part outside the peak's 21 bins), silence and the worst of the two alternating inputs:

| DSD | order | silence | worst alternating | in-band noise on silence |
|---|---|---|---|---|
| 256 | 5 | -17.1 dB | -3.8 dB | -196 dBFS |
| 256 | 6 | -2.9 dB | -5.2 dB | -214 dBFS |
| 256 | 7 | -17.4 dB | -14.2 dB | -238 dBFS |
| 256 | 8 | -15.5 dB | -14.5 dB | -250 dBFS |
| 512 | 5 | -15.1 dB | -15.8 dB | -229 dBFS |
| 512 | 6 | -3.5 dB | -5.7 dB | -254 dBFS |
| 512 | 7 | -22.7 dB | -18.2 dB | -269 dBFS |
| 512 | 8 | -19.6 dB | -19.1 dB | -255 dBFS |
| 1024 | 5 | -8.3 dB | -12.6 dB | -263 dBFS |
| 1024 | 6 | -23.5 dB | -1.3 dB | -274 dBFS |
| 1024 | 7 | -23.9 dB | -4.0 dB | -274 dBFS |
| 1024 | 8 | -21.2 dB | -19.3 dB | -270 dBFS |

Limits of this result: one seed, one settle time, one decoder; the margin is from a single 2^18-point spectrum per run and not averaged. Reproduce with `python3 tools/modulator/idle.py OUT.jsonl --jobs 4` (numpy and scipy).

### 4.3 Out-of-band noise "within 3 dB of the NTF prediction"

The linear model is approximate for 1 bit (#13). **Result of F2 (3.9): it does not hold; the measurement is 4 to 21 dB below the prediction at DSD64 to 256 (mostly 15 to 20 dB).** The first proposal was: compare prediction to measurement at DSD64 to 256. If it holds to 3 dB there,
keep it. If not, define the limit as the DSD256 error pattern applied to the new rates
(same offset within 3 dB), not as the absolute prediction. Extend the bands: the note lists 22 to 96 and 100 to 192 kHz, but at DSD1024 the shaped noise
rises into the MHz range; add one band 192 kHz to 1 MHz, and a total noise power, so a loop that
puts its noise elsewhere cannot hide there. (Total power is the only quantity a DAC with a fixed analogue filter really sees.)

### 4.4 Overload and recovery

"0 clipped states and 0 resets on the legal set; recovery in at most the DSD256 time in ms." The reset rule is count based (3.2.1), so
the *same* signal can pass at DSD256 and trip a reset at DSD1024 only because the count is a shorter time. Proposal: report reset counts in time-equivalent and sample units. Keep the limit.

### 4.5 Determinism and real material

No literature applies. Unchanged. One addition: at DSD1024 a long album file is more than 40 GB
(677 MB per stereo minute) so the corpus run needs a disk budget stated in the report.

### 4.6 What a 1-bit stream can physically reach

- **In the stream:** nothing stops a 1-bit stream at these rates from carrying more than 24 bits of in-band
  resolution; the law gives about 235 dB (DSD512) and 274 dB (DSD1024) in theory. Both are above any
  PCM format in use (32-bit integer: about 192 dB). The double-precision loop's rounding floor is not the
  limit on proving them: the estimate is 330 dB or more (3.6).
- **At the DAC:** the stream is converted by analogue circuits whose own noise, clock jitter and
  filter set the real figure, orders of magnitude above these numbers. The measurement is of the *file*, not of what comes out of a DAC; the README
  must say so ("measured through a reference decoder").

## 5. Sources

Links were checked on 2026-12-10 with `curl -L`: result "ok" means an HTTP 2xx/3xx answer at the
end of the redirects. DOIs redirect to the publisher; **AES e-library pages answer 403 to
automated fetches** (they are public pages in a browser; their records were confirmed through
search results and not opened). Springer, GitHub, Roon, FFmpeg and Crossref pages answered 200.

**Implementations**

- [Roon thread, "Further information on 5.11 [EC Modulators and AHM]"](https://community.roonlabs.com/t/further-information-on-5-11-ec-modulators-and-ahm/292696): ok, developer statements quoted in 1.2.
- [SoX fork with DSD support (M. Rullgård)](https://github.com/mansr/sox): ok. Its [`src/sdm.c`](https://raw.githubusercontent.com/mansr/sox/master/src/sdm.c): ok (header only read).
- [Mailing-list patch series for the SoX DSD work](https://public-inbox.org/sox-devel/1442412990-20764-5-git-send-email-mans@mansr.com/): answered 300 (redirect list, ok).
- [FFmpeg doxygen, `dsddec.c`](https://ffmpeg.org/doxygen/8.0/dsddec_8c_source.html) and [`dsfdec.c`](https://ffmpeg.org/doxygen/4.2/dsfdec_8c_source.html): ok.
- [python-deltasigma](https://github.com/ggventurini/python-deltasigma): ok (BSD-2-Clause).
- [dsd-measure](https://github.com/dsd-toolbox/dsd-measure): ok. [Archimago, 2021-10 article](https://archimago.blogspot.com/2021/10/measurements-look-at-dsd-and-using-sox.html): ok.

**Papers and books** (DOIs checked against Crossref for title, authors and year)

- #1 [Schreier 1993, 10.1109/82.242348](https://doi.org/10.1109/82.242348)
- #2 [Schreier and Temes 2005, 10.1109/9780470546772](https://doi.org/10.1109/9780470546772); 2nd edition [Schreier, Pavan, Temes 2017, 10.1002/9781119258308](https://doi.org/10.1002/9781119258308) (Crossref only; the DOI answered 403 to curl)
- #3 [Janssen and Reefman 2003, 10.1109/MSP.2003.1226728](https://doi.org/10.1109/MSP.2003.1226728)
- #5 [Lipshitz and Vanderkooy 2001, AES e-lib 9903](https://www.aes.org/e-lib/browse.cfm?elib=9903) (403 to curl)
- #6 [Nuijten and Reefman 2001, AES e-lib 9902](https://aes2.org/publications/elibrary-page/?id=9902) (403 to curl)
- #7 [Reefman, Reiss, Janssen 2005, 10.1109/TCSI.2005.849134](https://doi.org/10.1109/TCSI.2005.849134)
- #8 [Kato 2002, AES e-lib 11386](https://aes2.org/publications/elibrary-page/?id=11386) (403 to curl)
- #9 [Harpe, Reefman, Janssen 2003, AES e-lib 12575](https://aes.org/publications/elibrary-page/?id=12575) (403 to curl)
- #10 [Janssen and van Roermund 2011, 10.1007/978-94-007-1387-1](https://link.springer.com/book/10.1007/978-94-007-1387-1)
- #11 [Reefman and Janssen 2002, AES e-lib 11395](https://aes.org/publications/elibrary-page/?id=11395) (403 to curl)
- #12 [Candy and Benjamin 1981, 10.1109/TCOM.1981.1095151](https://doi.org/10.1109/TCOM.1981.1095151)
- #13 [Ardalan and Paulos 1987, 10.1109/TCS.1987.1086187](https://doi.org/10.1109/TCS.1987.1086187)
- #14 [Norsworthy 1992, 10.1109/ISCAS.1992.230265](https://doi.org/10.1109/ISCAS.1992.230265)
- #15 [Schreier and Yang 1992, 10.1109/ISCAS.1992.230262](https://doi.org/10.1109/ISCAS.1992.230262)
- #16 [Hein and Zakhor 1991, 10.1109/ISCAS.1991.176693](https://doi.org/10.1109/ISCAS.1991.176693)
- #17 [Risbo 1993, 10.1109/ISCAS.1993.393985](https://doi.org/10.1109/ISCAS.1993.393985)
- #18 [Mintzer 1982, 10.1109/TASSP.1982.1163950](https://doi.org/10.1109/TASSP.1982.1163950)
- #19 [Crochiere and Rabiner 1975, 10.1109/TASSP.1975.1162719](https://doi.org/10.1109/TASSP.1975.1162719)
- #20 [Crochiere and Rabiner 1981, 10.1109/PROC.1981.11969](https://doi.org/10.1109/PROC.1981.11969)
- [AES17 preview page](https://aes.org/publications/standards/preview.cfm?ID=21) (403 to curl)

**Left out because no working link was found:** the Reefman and Janssen 2002 tutorial (#4, the
link in the SoX header is dead), Harpe's 2003 report (same), Lee 1987 (MIT thesis), two papers by
J. Angus on dither in the SACD format (links 404).

**F10 attempt (10 Dec 2026):** the tutorial (#4) could not be read. The link in the SoX header
(`emmlabs.com/pdf/papers/DerkSigmaDelta.pdf`) does not resolve, the web archive has no copy of it
(404), and Harpe's report at `pieterharpe.nl` did not answer. The AES17 text is sold by the AES and the
preview page returns 403 to curl, so its definitions of idle-channel noise and dynamic range were not read either.
The validation plan is therefore **unchanged**; the limits in section 4 keep resting on the papers
that were read. What is still open: a copy of #4 and of AES17-2020, from a library or a
purchase. Until then the "AES17-style" wording of the DR figure in the
[DSD measurements](../measurements-dsd.md) stays, as it already says the method is not AES17.
