#define _GNU_SOURCE
#include "network.h"

#include <errno.h>
#include <linux/audit.h>
#include <linux/filter.h>
#include <linux/seccomp.h>
#include <stddef.h>
#include <sys/socket.h>
#include <sys/syscall.h>
#include <unistd.h>

#if defined(__aarch64__)
#define ORBIT_AUDIT_ARCH AUDIT_ARCH_AARCH64
#elif defined(__x86_64__)
#define ORBIT_AUDIT_ARCH AUDIT_ARCH_X86_64
#else
#error Unsupported Android sandbox ABI
#endif

#define INSN_LOAD(member) BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, member))
#define INSN_RETURN(action) BPF_STMT(BPF_RET | BPF_K, (action))
#define INSN_MATCH(value, yes, no) BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, (value), (yes), (no))
#define DENIED (SECCOMP_RET_ERRNO | EPERM)
#define DENY_SYSCALL(syscall) INSN_MATCH((syscall), 0, 1), INSN_RETURN(DENIED)

int restrict_probe_network(void) {
    struct sock_filter instructions[] = {
        INSN_LOAD(arch),
        INSN_MATCH(ORBIT_AUDIT_ARCH, 1, 0),
        INSN_RETURN(SECCOMP_RET_KILL_PROCESS),
        INSN_LOAD(nr),
#if defined(__x86_64__)
        BPF_JUMP(BPF_JMP | BPF_JGE | BPF_K, 0x40000000, 0, 1),
        INSN_RETURN(SECCOMP_RET_KILL_PROCESS),
#endif
        DENY_SYSCALL(SYS_socket),
        DENY_SYSCALL(SYS_connect),
        DENY_SYSCALL(SYS_bind),
        DENY_SYSCALL(SYS_listen),
        DENY_SYSCALL(SYS_accept),
        DENY_SYSCALL(SYS_accept4),
        DENY_SYSCALL(SYS_io_uring_setup),
        INSN_MATCH(SYS_socketpair, 0, 3),
        INSN_LOAD(args[0]),
        INSN_MATCH(AF_UNIX, 1, 0),
        INSN_RETURN(DENIED),
        INSN_RETURN(SECCOMP_RET_ALLOW),
    };
    struct sock_fprog program = {
        .len = sizeof(instructions) / sizeof(instructions[0]),
        .filter = instructions,
    };
    return syscall(SYS_seccomp, SECCOMP_SET_MODE_FILTER, 0, &program);
}
