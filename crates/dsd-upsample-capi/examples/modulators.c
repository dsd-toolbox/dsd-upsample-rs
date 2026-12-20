/* Lists the modulator registry and converts a file with the modulator "second-order"
 * chosen by name.
 *
 *   modulators [in.dsf out.dsf]
 *
 * Build against the header and the library, for example:
 *   cc -std=c11 -I crates/dsd-upsample-capi/include modulators.c -ldsd_upsample -o modulators
 */
#include <stdio.h>
#include <string.h>

#include "dsd_upsample.h"

int main(int argc, char **argv) {
    int32_t n = dsdup_registry_count(1);
    for (int32_t i = 0; i < n; i++) {
        char entry[256]; /* "name<TAB>description" */
        if (dsdup_registry_entry(1, (uint32_t)i, entry, sizeof entry) != DSDUP_OK) {
            fprintf(stderr, "%s\n", dsdup_last_error());
            return 1;
        }
        puts(entry);
    }
    if (argc < 3) return 0;

    dsdup_settings s;
    if (dsdup_settings_init(&s, DSDUP_OUT_DSD128) != DSDUP_OK) return 1;
    /* by name: at most 31 characters; an unknown name is an error */
    strncpy(s.modulator_name, "second-order", sizeof s.modulator_name - 1);
    if (dsdup_convert_file(argv[1], argv[2], &s, NULL, NULL, NULL) != DSDUP_OK) {
        fprintf(stderr, "%s\n", dsdup_last_error());
        return 1;
    }
    return 0;
}
