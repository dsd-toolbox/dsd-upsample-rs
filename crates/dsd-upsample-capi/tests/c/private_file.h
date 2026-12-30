/* SPDX-License-Identifier: MIT OR Apache-2.0 */
/* Creates the files of the C test programs for their user only. Include it before any other
 * header: with -std=c11, fdopen is declared only when _POSIX_C_SOURCE is set first. */
#ifndef PRIVATE_FILE_H
#define PRIVATE_FILE_H

#if !defined(_WIN32) && !defined(_POSIX_C_SOURCE)
#define _POSIX_C_SOURCE 200809L
#endif

#include <fcntl.h>
#include <stdio.h>
#include <sys/stat.h>
#ifdef _WIN32
#include <io.h>
#else
#include <unistd.h>
#endif

/* A new, empty file at `path`, open for writing in binary mode; NULL on failure. fopen would
 * ask for mode 0666 and leave the rest to the umask. A file left by an earlier run is removed
 * first, because an existing file would keep its old mode. Windows has no such mode: there the
 * file takes the access rights of its folder. */
static FILE *create_private(const char *path) {
    remove(path);
#ifdef _WIN32
    int fd = _open(path, _O_WRONLY | _O_CREAT | _O_EXCL | _O_BINARY, _S_IREAD | _S_IWRITE);
    if (fd < 0) return NULL;
    FILE *f = _fdopen(fd, "wb");
    if (!f) _close(fd);
#else
    int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, S_IRUSR | S_IWUSR);
    if (fd < 0) return NULL;
    FILE *f = fdopen(fd, "wb");
    if (!f) close(fd);
#endif
    return f;
}

#endif
