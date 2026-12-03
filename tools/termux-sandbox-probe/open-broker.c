#define _GNU_SOURCE
#include "network.h"
#include "workspace.h"

#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>
#include <sys/ioctl.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <unistd.h>

/* Drives the broker with fixed requests. No external program can enter this probe. */
static int listener_fd(void) {
    struct sock_filter filter[] = {
        BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_openat, 0, 1),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_USER_NOTIF),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_mkdirat, 0, 1),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_USER_NOTIF),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_renameat, 0, 1),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_USER_NOTIF),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_unlinkat, 0, 1),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_USER_NOTIF),
        BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
    };
    struct sock_fprog program = {
        .len = sizeof(filter) / sizeof(filter[0]), .filter = filter,
    };
    if (prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) < 0) return -1;
    return syscall(SYS_seccomp, SECCOMP_SET_MODE_FILTER,
                   SECCOMP_FILTER_FLAG_NEW_LISTENER, &program);
}

static int transfer_fd(int socket_fd, int send_fd) {
    union {
        struct cmsghdr alignment;
        char data[CMSG_SPACE(sizeof(int))];
    } control = {0};
    char byte = 0;
    struct iovec payload = {&byte, sizeof(byte)};
    struct msghdr message = {
        .msg_iov = &payload, .msg_iovlen = 1,
        .msg_control = control.data, .msg_controllen = sizeof(control.data),
    };
    struct cmsghdr *header = CMSG_FIRSTHDR(&message);
    if (send_fd >= 0) {
        header->cmsg_level = SOL_SOCKET;
        header->cmsg_type = SCM_RIGHTS;
        header->cmsg_len = CMSG_LEN(sizeof(send_fd));
        memcpy(CMSG_DATA(header), &send_fd, sizeof(send_fd));
        return sendmsg(socket_fd, &message, 0) == 1 ? 0 : -1;
    }
    if (recvmsg(socket_fd, &message, MSG_CMSG_CLOEXEC) != 1) return -1;
    header = CMSG_FIRSTHDR(&message);
    if (!header || header->cmsg_level != SOL_SOCKET || header->cmsg_type != SCM_RIGHTS ||
        header->cmsg_len != CMSG_LEN(sizeof(int))) return -1;
    int fd;
    memcpy(&fd, CMSG_DATA(header), sizeof(fd));
    return fd;
}

static bool read_path(pid_t child, const void *address, char *path, size_t capacity) {
    struct iovec local = {path, capacity};
    struct iovec remote = {(void *)address, capacity};
    ssize_t copied = process_vm_readv(child, &local, 1, &remote, 1, 0);
    return copied > 0 && memchr(path, '\0', (size_t)copied);
}

static int handle_mutation(int root, const struct seccomp_notif *request, const char *path) {
    switch (request->data.nr) {
        case SYS_mkdirat:
            return workspace_mkdir(root, path, request->data.args[2]);
        case SYS_unlinkat:
            return workspace_unlink(root, path, request->data.args[2]);
        case SYS_renameat: {
            char destination[256];
            if ((int)request->data.args[2] == AT_FDCWD &&
                read_path(request->pid, (void *)(size_t)request->data.args[3],
                          destination, sizeof(destination))) {
                return workspace_rename(root, path, destination);
            }
            break;
        }
    }
    errno = EPERM;
    return -1;
}

static int handle_request(int listener, int root, bool writable) {
    struct seccomp_notif request = {0};
    if (ioctl(listener, SECCOMP_IOCTL_NOTIF_RECV, &request) < 0) return -1;
    if (ioctl(listener, SECCOMP_IOCTL_NOTIF_ID_VALID, &request.id) < 0) return -1;

    char path[256];
    int result = -1;
    int error = EPERM;
    if ((int)request.data.args[0] == AT_FDCWD &&
        read_path(request.pid, (void *)(size_t)request.data.args[1], path, sizeof(path))) {
        if (request.data.nr == SYS_openat) {
            int source = workspace_open(root, path, request.data.args[2],
                                        request.data.args[3], writable);
            if (source >= 0) {
                struct seccomp_notif_addfd transfer = {
                    .id = request.id, .flags = SECCOMP_ADDFD_FLAG_SEND,
                    .srcfd = source, .newfd_flags = O_CLOEXEC,
                };
                int transferred = ioctl(listener, SECCOMP_IOCTL_NOTIF_ADDFD, &transfer);
                close(source);
                return transferred;
            }
            error = errno;
        } else if (writable) {
            result = handle_mutation(root, &request, path);
            error = errno;
        } else {
            error = EROFS;
        }
    }
    struct seccomp_notif_resp reply = {.id = request.id, .error = result < 0 ? -error : 0};
    return ioctl(listener, SECCOMP_IOCTL_NOTIF_SEND, &reply);
}

static const int request_count = 13;

static bool network_checks(void) {
    const int domains[] = {AF_UNIX, AF_INET, AF_INET6};
    for (size_t i = 0; i < sizeof(domains) / sizeof(domains[0]); ++i) {
        int socket_fd = socket(domains[i], SOCK_STREAM, 0);
        if (socket_fd >= 0) {
            close(socket_fd);
            return false;
        }
        if (errno != EPERM) return false;
    }

    int pair[2];
    if (socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, pair) < 0) return false;
    char data = 0;
    bool passed = write(pair[0], "x", 1) == 1 && read(pair[1], &data, 1) == 1 && data == 'x';
    close(pair[0]);
    close(pair[1]);
    return passed;
}

static int child_checks(int channel, bool writable) {
    int listener = listener_fd();
    if (listener < 0 || transfer_fd(channel, listener) < 0) return 2;
    close(listener);
    close(channel);
    if (restrict_probe_network() < 0 || !network_checks()) return 2;

    int flags = O_WRONLY | O_CREAT | O_EXCL;
    const char *paths[] = {
        "input", "output", "../sibling/direct", "outside-link/indirect",
        "existing", "shared", ".git/config",
    };
    const bool expected[] = {true, writable, false, false, writable, false, false};
    bool pass = true;
    for (size_t i = 0; i < sizeof(paths) / sizeof(paths[0]); ++i) {
        int open_flags = i == 0 ? O_RDONLY : (i < 4 ? flags : O_WRONLY | O_TRUNC);
        int fd = syscall(SYS_openat, AT_FDCWD, paths[i], open_flags, 0600);
        if ((fd >= 0) != expected[i]) pass = false;
        if (fd >= 0) {
            char byte = 0;
            if (i == 0 && (read(fd, &byte, 1) != 1 || byte != 'i')) pass = false;
            if ((i == 1 || i == 4) && write(fd, "ok", 2) != 2) pass = false;
            close(fd);
        }
    }
    if ((syscall(SYS_mkdirat, AT_FDCWD, "build", 0700) == 0) != writable) pass = false;
    if (syscall(SYS_mkdirat, AT_FDCWD, "outside-link/build", 0700) == 0) pass = false;
    if (syscall(SYS_renameat, AT_FDCWD, "output", AT_FDCWD, "outside-link/output") == 0) pass = false;
    if ((syscall(SYS_renameat, AT_FDCWD, "move", AT_FDCWD, "renamed") == 0) != writable) pass = false;
    if (syscall(SYS_unlinkat, AT_FDCWD, "outside-link/input", 0) == 0) pass = false;
    if ((syscall(SYS_unlinkat, AT_FDCWD, "delete", 0) == 0) != writable) pass = false;
    return pass ? 0 : 1;
}

int main(int argc, char **argv) {
    if (argc != 3 || (strcmp(argv[2], "write") && strcmp(argv[2], "read"))) return 2;
    bool writable = !strcmp(argv[2], "write");
    int root = open(argv[1], O_RDONLY | O_DIRECTORY | O_CLOEXEC);
    int channel[2];
    if (root < 0 || socketpair(AF_UNIX, SOCK_STREAM | SOCK_CLOEXEC, 0, channel) < 0) {
        perror("initialize probe");
        return 2;
    }
    pid_t child = fork();
    if (child < 0) {
        perror("fork");
        return 2;
    }
    if (!child) {
        close(root);
        close(channel[0]);
        _exit(child_checks(channel[1], writable));
    }
    close(channel[1]);
    int listener = transfer_fd(channel[0], -1);
    close(channel[0]);
    if (listener < 0) {
        fputs("notification listener unavailable\n", stderr);
        return 2;
    }
    for (int i = 0; i < request_count; ++i) {
        if (handle_request(listener, root, writable) < 0) {
            perror("handle seccomp notification");
            close(listener);
            return 2;
        }
    }
    close(listener);
    close(root);
    int status;
    if (waitpid(child, &status, 0) < 0 || !WIFEXITED(status) || WEXITSTATUS(status)) {
        fputs("broker did not enforce the expected open results\n", stderr);
        return 1;
    }
    printf("%s: filesystem and socket checks passed\n", argv[2]);
    return 0;
}
