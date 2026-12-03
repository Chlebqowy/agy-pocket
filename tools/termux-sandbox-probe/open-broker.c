#define _GNU_SOURCE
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

/* Capability prototype for four controlled open requests. It is not a
 * general command launcher: this experiment only mediates openat. */
static int listener_fd(void) {
    struct sock_filter filter[] = {
        BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)),
        BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_openat, 0, 1),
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

static int open_without_symlinks(int root, char *path, int flags) {
    int directory = dup(root);
    if (directory < 0) return -1;
    char *component = path;
    for (;;) {
        char *slash = strchr(component, '/');
        if (slash) *slash = '\0';
        if (!*component || !strcmp(component, ".") || !strcmp(component, "..")) {
            close(directory);
            errno = EPERM;
            return -1;
        }
        int next = slash
            ? openat(directory, component, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
            : openat(directory, component, flags | O_NOFOLLOW | O_CLOEXEC, 0600);
        int error = errno;
        close(directory);
        if (!slash || next < 0) {
            errno = error;
            return next;
        }
        directory = next;
        component = slash + 1;
    }
}

static int handle_request(int listener, int root, bool writable) {
    struct seccomp_notif request = {0};
    if (ioctl(listener, SECCOMP_IOCTL_NOTIF_RECV, &request) < 0) return -1;
    if (ioctl(listener, SECCOMP_IOCTL_NOTIF_ID_VALID, &request.id) < 0) return -1;

    char path[256];
    struct iovec local = {path, sizeof(path)};
    struct iovec remote = {(void *)(size_t)request.data.args[1], sizeof(path)};
    ssize_t copied = process_vm_readv(request.pid, &local, 1, &remote, 1, 0);
    int flags = request.data.args[2];
    int source = -1;
    int error = EPERM;
    const int create = O_WRONLY | O_CREAT | O_EXCL;
    if (copied > 0 && memchr(path, '\0', (size_t)copied) &&
        (flags == O_RDONLY || (writable && flags == create))) {
        source = open_without_symlinks(root, path, flags);
        if (source < 0) error = errno;
    }
    if (source >= 0) {
        struct seccomp_notif_addfd transfer = {
            .id = request.id, .flags = SECCOMP_ADDFD_FLAG_SEND,
            .srcfd = source, .newfd_flags = O_CLOEXEC,
        };
        int result = ioctl(listener, SECCOMP_IOCTL_NOTIF_ADDFD, &transfer);
        close(source);
        return result;
    }
    struct seccomp_notif_resp reply = {.id = request.id, .error = -error};
    return ioctl(listener, SECCOMP_IOCTL_NOTIF_SEND, &reply);
}

static int child_checks(int channel, bool writable) {
    int listener = listener_fd();
    if (listener < 0 || transfer_fd(channel, listener) < 0) return 2;
    close(listener);
    close(channel);

    int flags = O_WRONLY | O_CREAT | O_EXCL;
    const char *paths[] = {"input", "output", "../sibling/direct", "outside-link/indirect"};
    const bool expected[] = {true, writable, false, false};
    bool pass = true;
    for (size_t i = 0; i < sizeof(paths) / sizeof(paths[0]); ++i) {
        int fd = syscall(SYS_openat, AT_FDCWD, paths[i], i == 0 ? O_RDONLY : flags, 0600);
        if ((fd >= 0) != expected[i]) pass = false;
        if (fd >= 0) {
            char byte = 0;
            if (i == 0 && (read(fd, &byte, 1) != 1 || byte != 'i')) pass = false;
            if (i == 1 && write(fd, "ok", 2) != 2) pass = false;
            close(fd);
        }
    }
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
    for (int i = 0; i < 4; ++i) {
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
    printf("%s: broker returned only the expected descriptors\n", argv[2]);
    return 0;
}
