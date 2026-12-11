// SPDX-License-Identifier: MIT OR Apache-2.0
// Positive control for the ThreadSanitizer check of the candidate gate: two threads increment one
// plain counter without a lock, a data race that ThreadSanitizer must report.
#include <pthread.h>
static int counter;
static void *work(void *arg) {
  (void)arg;
  for (int i = 0; i < 100000; i++) counter++;
  return 0;
}
int main(void) {
  pthread_t a, b;
  pthread_create(&a, 0, work, 0);
  pthread_create(&b, 0, work, 0);
  pthread_join(a, 0);
  pthread_join(b, 0);
  return 0;
}
