# Modulator gate: first run, default and order 8 (27 Dec 2026)

`tools/gate/modulator-gate.sh` (see [modulator design](../modulator-design.md#gate-for-a-candidate-modulator-option)),
on lennon, release build of 0.4.2 (`874182d` plus the gate), audioproof 0.4.0. Cells are input rates:
"pass 8/8" is all eight of 44.1 to 384 kHz. **PROVISIONAL**: the DSD ruler check of audioproof
(decoder spread, raw-bitstream ultrasonic power) had not passed when this was run, so no figure here
may be used to tune a modulator yet; the table shows that the gate works and where it bites.


### default

| Check | DSD64 | DSD128 | DSD256 |
|---|---|---|---|
| hot | pass 8/8 | pass 8/8 | pass 8/8 |
| idle | FAIL 8/8 | pass 8/8 | pass 8/8 |
| impulse | pass 8/8 | pass 8/8 | pass 8/8 |
| cycle | pass 8/8 | pass 8/8 | pass 8/8 |
| ultra | pass 8/8 | pass 8/8 | pass 8/8 |
| cpu | pass 8/8 | pass 8/8 | pass 8/8 |
| det | pass 8/8 | pass 8/8 | pass 8/8 |
| **all** | FAIL | PASS | PASS |

### order8

| Check | DSD64 | DSD128 | DSD256 |
|---|---|---|---|
| hot | FAIL 4/8 | REFUSED | pass 8/8 |
| idle | FAIL 8/8 | REFUSED | pass 8/8 |
| impulse | pass 8/8 | REFUSED | pass 8/8 |
| cycle | pass 8/8 | REFUSED | pass 8/8 |
| ultra | FAIL 8/8 | REFUSED | FAIL 8/8 |
| cpu | FAIL 7/8 | REFUSED | FAIL 4/8 |
| det | pass 8/8 | REFUSED | pass 8/8 |
| **all** | FAIL | REFUSED | FAIL |

What the cells say:

- **Default at DSD64, idle: FAIL in all eight cells.** With −100 dB SACD plus DC at the input there is a
  spurious tone at −118.2 to −118.3 dBFS between 20 Hz and 20 kHz; the gate's limit (audioproof's
  published −140 dBFS) is 22 dB lower. No idle tone on zero input. The default passes at DSD128 and DSD256.
  This is a finding about today's default, not about the gate; whether the limit is right at DSD64 is open.
- **Order 8 at DSD128** is refused by the tool (exit status 2), as the table of the acceptance gate says.
- **Order 8 at DSD64, hot:** random signs at 2.0 (+6 dB over full scale) clip states and reset at 176.4, 192,
  352.8 and 384 kHz input (1152/17, 408/6, 334/5 and 64/1 clipped states/resets in 60 s); the
  other seven hot signals are clean. This matches the earlier gate's "hot" column for order 8.
- **Order 8 at DSD256:** clean on the hot, idle, impulse, cycle and determinism checks; fails ultrasonic
  (more than 1 dB above the default) and CPU (more than 1.25 times the default in four cells, 17.2 against
  9.9 s of CPU at 44.1 kHz).
- Absolute ultrasonic limit: none public, see the design note; the gate is relative to the default.
