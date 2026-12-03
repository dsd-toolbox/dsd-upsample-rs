// SPDX-License-Identifier: MIT OR Apache-2.0
// Positive control for the memory checks of the candidate gate: leaks 16 bytes per "conversion"
// (argument 1 is the count) and, with argument 2 = "once", exactly one block whatever the count.
#include <stdlib.h>
#include <string.h>
int main(int argc, char **argv) {
  int n = argc > 1 ? atoi(argv[1]) : 1;
  int once = argc > 2 && !strcmp(argv[2], "once");
  void *volatile keep;
  for (int i = 0; i < (once ? 1 : n); i++) { keep = malloc(16); keep = 0; }
  return 0;
}
