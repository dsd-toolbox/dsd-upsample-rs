# Research: how the converter can get better

Status: research, no change of the product. Limits written on 30 December 2026, before the first figure.

## Experiment 1: look-ahead inside the bounded loop

A candidate at DSD64 is compared with the plain loop of `crfb-dsd64-h144` (order 7, H_inf 1.44), modulator
alone, same analysis. It is worth a next step only if it meets all five:

1. SINAD of a 1 kHz tone at 0 dB SACD: at least 3 dB more.
2. Noise from 20 to 50 kHz, 20 to 100 kHz and 100 kHz to 1 MHz: each at most 1 dB more.
3. The 16 signals of `tools/modulator/hold.py` at the input limit (0.51), 5 s, five seeds for the random ones: no
   clipped state and no reset.
4. Strongest line in the audio band for silence and DC at −40, −60 and −80 dB SACD: at most −140 dBFS.
5. Time per output bit in the prototype: at most 5 times the plain loop.
