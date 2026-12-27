#!/bin/bash
# SPDX-License-Identifier: MIT OR Apache-2.0
# fetch-music.sh DIR: three public-domain music excerpts (30 s, 44.1 kHz, 32-bit WAV) for the held-out check.
# Source: Wikimedia Commons, files marked "Public domain" (Paul Pitman's Schubert piano sonata recordings;
# a piano cover of the hymn "Risen"). The owner's library is never used. Needs curl and ffmpeg.
set -eu
dir=$1; mkdir -p "$dir"; cd "$dir"
get() { # NAME OFFSET URL
  [ -s "$1.wav" ] && return
  curl -sS -m 300 -A "dsd-upsample-modulator-search/1.0" -o "$1.flac" "$3"
  ffmpeg -nostdin -v error -y -ss "$2" -t 30 -i "$1.flac" -c:a pcm_s32le -ar 44100 "$1.wav"; rm -f "$1.flac"; sleep 3
}
get schubert-d664-1 60 "https://upload.wikimedia.org/wikipedia/commons/8/8d/Schubert_-_Piano_Sonata_No._13_in_A_major%2C_D664_-_I._Allegro_moderato_%28Paul_Pitman%29.flac"
get schubert-d784-2 60 "https://upload.wikimedia.org/wikipedia/commons/4/41/Schubert_-_Piano_Sonata_No._14_in_A_minor%2C_D784_-_II._Andante_%28Paul_Pitman%29.flac"
get templeos-risen 60 "https://upload.wikimedia.org/wikipedia/commons/c/cd/03_TempleOS_Hymn_Risen_%28Piano_Cover%29.flac"
ls -l -- *.wav
