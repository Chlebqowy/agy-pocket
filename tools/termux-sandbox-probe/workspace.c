#define _GNU_SOURCE
#include "workspace.h"

#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

struct entry {
    int parent;
    char name[NAME_MAX + 1];
};

static int fail(int error) {
    errno = error;
    return -1;
}

static int close_with_result(int descriptor, int result) {
    int error = errno;
    close(descriptor);
    errno = error;
    return result;
}

static bool restricted_component(const char *name) {
    return !strcmp(name, ".git") || !strcmp(name, ".codex") || !strcmp(name, ".agents");
}

static int resolve_entry(int root, const char *path, bool mutation, struct entry *entry) {
    if (!path || !*path || *path == '/') return fail(EPERM);
    int directory = fcntl(root, F_DUPFD_CLOEXEC, 0);
    if (directory < 0) return -1;

    while (true) {
        size_t length = strcspn(path, "/");
        if (length > NAME_MAX) {
            return close_with_result(directory, fail(ENAMETOOLONG));
        }
        memcpy(entry->name, path, length);
        entry->name[length] = '\0';
        if (!length || !strcmp(entry->name, ".") || !strcmp(entry->name, "..") ||
            (mutation && restricted_component(entry->name))) {
            return close_with_result(directory, fail(EPERM));
        }
        if (!path[length]) {
            entry->parent = directory;
            return 0;
        }
        int next = openat(directory, entry->name, O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
        close_with_result(directory, next);
        if (next < 0) return -1;
        directory = next;
        path += length + 1;
    }
}

static int open_regular(struct entry entry, int flags, mode_t mode) {
    if (flags & O_CREAT) {
        int created = openat(entry.parent, entry.name, flags | O_EXCL | O_NOFOLLOW | O_CLOEXEC,
                             mode & 0777);
        if (created >= 0 || errno != EEXIST || (flags & O_EXCL)) return created;
    }

    int pinned = openat(entry.parent, entry.name, O_PATH | O_NOFOLLOW | O_CLOEXEC);
    if (pinned < 0) return -1;
    struct stat status;
    if (fstat(pinned, &status) < 0) return close_with_result(pinned, -1);
    if (!S_ISREG(status.st_mode) || status.st_nlink != 1) {
        return close_with_result(pinned, fail(EPERM));
    }

    char descriptor_path[sizeof("/proc/self/fd/") + 12];
    snprintf(descriptor_path, sizeof(descriptor_path), "/proc/self/fd/%d", pinned);
    int opened = open(descriptor_path, (flags & ~(O_CREAT | O_EXCL | O_NOFOLLOW)) | O_CLOEXEC);
    return close_with_result(pinned, opened);
}

int workspace_open(int root, const char *path, int flags, mode_t mode, bool writable) {
    const int allowed = O_ACCMODE | O_APPEND | O_CREAT | O_EXCL | O_TRUNC |
                        O_CLOEXEC | O_NOCTTY | O_NOFOLLOW | O_NONBLOCK | O_DIRECTORY;
    if ((flags & ~allowed) || (flags & O_ACCMODE) == O_ACCMODE) return fail(EINVAL);
    bool mutation = (flags & (O_ACCMODE | O_CREAT | O_TRUNC)) != 0;
    if (mutation && !writable) return fail(EROFS);
    struct entry entry;
    if (resolve_entry(root, path, mutation, &entry) < 0) return -1;
    int opened = mutation
        ? open_regular(entry, flags, mode)
        : openat(entry.parent, entry.name, flags | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
    return close_with_result(entry.parent, opened);
}

int workspace_mkdir(int root, const char *path, mode_t mode) {
    struct entry entry;
    if (resolve_entry(root, path, true, &entry) < 0) return -1;
    return close_with_result(entry.parent, mkdirat(entry.parent, entry.name, mode & 0777));
}

int workspace_unlink(int root, const char *path, int flags) {
    if (flags != 0 && flags != AT_REMOVEDIR) return fail(EINVAL);
    struct entry entry;
    if (resolve_entry(root, path, true, &entry) < 0) return -1;
    return close_with_result(entry.parent, unlinkat(entry.parent, entry.name, flags));
}

int workspace_rename(int root, const char *from, const char *to) {
    struct entry source;
    struct entry destination;
    if (resolve_entry(root, from, true, &source) < 0) return -1;
    if (resolve_entry(root, to, true, &destination) < 0) {
        return close_with_result(source.parent, -1);
    }
    int result = renameat(source.parent, source.name, destination.parent, destination.name);
    close_with_result(destination.parent, result);
    return close_with_result(source.parent, result);
}
