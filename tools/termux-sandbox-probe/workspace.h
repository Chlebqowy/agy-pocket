#ifndef ORBIT_WORKSPACE_H
#define ORBIT_WORKSPACE_H

#include <stdbool.h>
#include <sys/types.h>

/* All names are relative to a workspace directory descriptor owned by the broker. */
int workspace_open(int root, const char *path, int flags, mode_t mode, bool writable);
int workspace_mkdir(int root, const char *path, mode_t mode);
int workspace_unlink(int root, const char *path, int flags);
int workspace_rename(int root, const char *from, const char *to);

#endif
