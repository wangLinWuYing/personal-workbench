// Find a matching directory in a system Terminal session, even without AX.
// Inspect only the selected Terminal's own login shells, never arguments,
// command history, shell output or a machine-wide list of processes.
#include <errno.h>
#include <libproc.h>
#include <sys/stat.h>
#include <unistd.h>

typedef struct {
    unsigned examined;
    unsigned matched;
    bool incomplete;
} TerminalSessions;

static bool shellName(const char *name) {
    const char *names[] = {"zsh", "bash", "sh", "ksh", "csh", "tcsh", "fish"};
    for (unsigned i = 0; i < sizeof(names) / sizeof(*names); i++) {
        if (strcmp(name, names[i]) == 0)
            return true;
    }
    return false;
}

static void checkChildren(pid_t parent, const struct stat *wanted, TerminalSessions *sessions,
                          bool inLogin) {
    pid_t children[128] = {0};
    errno = 0;
    int count = proc_listchildpids(parent, children, sizeof(children));
    int limit = sizeof(children) / sizeof(children[0]);
    if (count < 0 || count >= limit || (count == 0 && (inLogin || errno != 0))) {
        sessions->incomplete = true;
        return;
    }
    for (int i = 0; i < count; i++) {
        pid_t child = children[i];
        struct proc_bsdshortinfo info = {0};
        if (child <= 0 ||
            proc_pidinfo(child, PROC_PIDT_SHORTBSDINFO, 0, &info, sizeof(info)) != sizeof(info) ||
            info.pbsi_ppid != (uint32_t)parent) {
            sessions->incomplete = true;
            continue;
        }
        info.pbsi_comm[sizeof(info.pbsi_comm) - 1] = '\0';
        if (!inLogin && strcmp(info.pbsi_comm, "login") == 0) {
            checkChildren(child, wanted, sessions, true);
            continue;
        }
        struct proc_bsdinfo shell = {0};
        if (!shellName(info.pbsi_comm) || info.pbsi_uid != getuid() ||
            proc_pidinfo(child, PROC_PIDTBSDINFO, 0, &shell, sizeof(shell)) != sizeof(shell) ||
            shell.pbi_ppid != (uint32_t)parent || shell.e_tdev == (uint32_t)-1) {
            sessions->incomplete = true;
            continue;
        }
        struct proc_vnodepathinfo v = {0};
        if (proc_pidinfo(child, PROC_PIDVNODEPATHINFO, 0, &v, sizeof(v)) != sizeof(v)) {
            sessions->incomplete = true;
            continue;
        }
        sessions->examined++;
        const struct vinfo_stat *dir = &v.pvi_cdir.vip_vi.vi_stat;
        if (dir->vst_dev == (uint32_t)wanted->st_dev && dir->vst_ino == wanted->st_ino)
            sessions->matched++;
    }
}

static TerminalSessions sessionsAt(NSRunningApplication *app, NSURL *url) {
    TerminalSessions s = {0};
    struct stat dir;
    if (app.terminated || app.processIdentifier <= 0 || !url.isFileURL ||
        stat(url.fileSystemRepresentation, &dir) != 0 || !S_ISDIR(dir.st_mode)) {
        s.incomplete = true;
        return s;
    }
    checkChildren(app.processIdentifier, &dir, &s, false);
    return s;
}
