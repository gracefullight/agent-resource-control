/* Offline CPU-burning fixture for process_attribution (lane A).
 *
 *   cargo build                    the managed root, run by the installed
 *                                  hook's returned command; directory from
 *                                  ARC_ATTRIBUTION_DIR. Forks a managed
 *                                  descendant; both burn until <dir>/release,
 *                                  then the root waits for the descendant.
 *   detach <exe> <mode> <dir> [x]  start <exe> <mode> <dir> [x] in a new
 *                                  session whose parent exits at once, so
 *                                  the process is reparented outside every
 *                                  ancestry of the test; standard streams
 *                                  are /dev/null.
 *   agent <dir> <burner-exe>       run under an agent's executable name:
 *                                  starts <burner-exe> burn agent-burner
 *                                  <dir> and waits for it.
 *   burn <role> <dir>              publish <role>.pid, burn until release.
 *   respawn <dir> <burner-exe>     publish respawner.pid; start
 *                                  <burner-exe> sleep-observe respawn-1 <dir>
 *                                  (almost no CPU), whose PID is the target.
 *                                  WORKERS forkers advance the kernel's
 *                                  sequential PID allocator once around its
 *                                  range to just below the target, then
 *                                  publish cycled. respawn-1 exits on its
 *                                  next scan line; the forkers continue and
 *                                  the child that receives the target PID
 *                                  execs <burner-exe> burn respawn-2 <dir>.
 *                                  Publishes reuse = 1 when it did, else 0:
 *                                  one PID, two process lifetimes, normally
 *                                  in consecutive scans. When another
 *                                  process took the target, it starts again
 *                                  with a new respawn-1 (ATTEMPTS in all);
 *                                  respawn-1.pid names the current one.
 *   sleep-observe <role> <dir>     publish <role>.pid; record its scan lines
 *                                  without burning; publish <role>.counted
 *                                  at its first counted line; exit at the
 *                                  first line after <dir>/cycled (holding
 *                                  the next scan and publishing its own CPU
 *                                  as <role>.cpu) or at release. The
 *                                  respawner publishes cycled only after
 *                                  respawn-1.counted; respawn-2 releases
 *                                  the hold once its CPU exceeds that.
 *
 * Files are published by rename, so a reader sees nothing or the whole value.
 *
 * Ownership: every mode first joins the test's fixture set. It holds a
 * shared flock on ARC_ATTRIBUTION_MEMBERS for its whole life (the
 * descriptor is inherited by every fork and exec, so a descendant holds it
 * from birth), and it exits as soon as the test no longer holds its
 * exclusive flock on ARC_ATTRIBUTION_LIFELINE: at once when the test has
 * already let go, and from every loop otherwise. The test owns the set
 * before it starts any process, ends it on success or failure by releasing
 * the lifeline, and knows the set is empty when it can lock the members
 * file exclusively.
 */
#include <fcntl.h>
#include <poll.h>
#include <sys/mman.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <errno.h>
#include <sys/file.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <sys/wait.h>
#include <unistd.h>

static char dir[900];
static const char *lifeline;
static char paused_path[1024];

/* Whether the test still holds the lifeline; any failure to tell is "no". */
static int alive(void) {
    int fd = open(lifeline, O_RDONLY | O_CLOEXEC);
    if (fd < 0) {
        return 0;
    }
    int held = flock(fd, LOCK_SH | LOCK_NB) != 0 && errno == EWOULDBLOCK;
    close(fd);
    return held;
}

static void join(void) {
    lifeline = getenv("ARC_ATTRIBUTION_LIFELINE");
    const char *members = getenv("ARC_ATTRIBUTION_MEMBERS");
    if (!lifeline || !members) {
        _exit(65);
    }
    snprintf(paused_path, sizeof paused_path, "%s.paused", lifeline);
    /* Not close-on-exec: every descendant holds it from birth. */
    int fd = open(members, O_RDONLY);
    if (fd < 0 || flock(fd, LOCK_SH) != 0) {
        _exit(66);
    }
    if (!alive()) {
        _exit(0);
    }
}

static void path(char *out, size_t size, const char *name) {
    snprintf(out, size, "%s/%s", dir, name);
}

static int exists(const char *name) {
    char p[1024];
    struct stat st;
    path(p, sizeof p, name);
    return stat(p, &st) == 0;
}

static void publish(const char *name, long value) {
    char tmp[1024], final[1024], hidden[128];
    snprintf(hidden, sizeof hidden, ".%s.tmp", name);
    path(tmp, sizeof tmp, hidden);
    path(final, sizeof final, name);
    FILE *file = fopen(tmp, "w");
    if (!file || fprintf(file, "%ld\n", value) < 0 || fclose(file) != 0 || rename(tmp, final) != 0) {
        _exit(70);
    }
}

/* This process's own CPU time in ns (user + system). */
static long own_cpu_ns(void) {
    struct rusage usage;
    if (getrusage(RUSAGE_SELF, &usage) != 0) {
        _exit(79);
    }
    return ((long)usage.ru_utime.tv_sec + (long)usage.ru_stime.tv_sec) * 1000000000L +
           ((long)usage.ru_utime.tv_usec + (long)usage.ru_stime.tv_usec) * 1000L;
}

/* The daemon's opt-in scan hold (ARC_ATTRIBUTION_HOLD, the test's after-
 * baseline barrier): while the file exists no new pass starts. */
static void hold_scans(int held) {
    const char *hold = getenv("ARC_ATTRIBUTION_HOLD");
    if (!hold) {
        return;
    }
    if (held) {
        int fd = open(hold, O_WRONLY | O_CREAT | O_CLOEXEC, 0600);
        if (fd < 0) {
            _exit(80);
        }
        close(fd);
    } else if (unlink(hold) != 0 && errno != ENOENT) {
        _exit(80);
    }
}

static long published_value(const char *name) {
    char p[1024];
    path(p, sizeof p, name);
    FILE *file = fopen(p, "r");
    long value = -1;
    if (!file || fscanf(file, "%ld", &value) != 1) {
        _exit(81);
    }
    fclose(file);
    return value;
}

static void set_dir(const char *value) {
    if (!value || strlen(value) >= sizeof dir) {
        _exit(64);
    }
    snprintf(dir, sizeof dir, "%s", value);
}

static int observe_self(const char *role, FILE **out) {
    const char *socket_path = getenv("ARC_ATTRIBUTION_SELF_OBSERVE");
    if (!socket_path || strlen(socket_path) >= sizeof(((struct sockaddr_un *)0)->sun_path)) {
        _exit(75);
    }
    int fd = socket(AF_UNIX, SOCK_STREAM, 0);
    struct sockaddr_un address = {0};
    address.sun_family = AF_UNIX;
    snprintf(address.sun_path, sizeof address.sun_path, "%s", socket_path);
    if (fd < 0 || connect(fd, (struct sockaddr *)&address, sizeof address) < 0) {
        _exit(76);
    }
    char name[128], output[1024];
    snprintf(name, sizeof name, "%s.observation", role);
    path(output, sizeof output, name);
    *out = fopen(output, "w");
    if (!*out) _exit(77);
    return fd;
}

/* Burn until <dir>/release, or until `counted_limit` (when non-zero)
 * observation lines that start with 'c' ("counted ...") were received. */
static unsigned long burn_until(const char *role, int counted_limit, const char *release) {
    FILE *observations = NULL;
    int fd = observe_self(role, &observations);
    volatile unsigned long x = 1;
    int counted = 0, line_start = 1;
    /* The replacement of respawn-1 (see sleep_observe) releases the scan
     * hold once, connected, it has used more CPU than respawn-1 had at its
     * exit, so its first reading exceeds the old lifetime's last one. */
    long held_until = strcmp(role, "respawn-2") == 0 ? published_value("respawn-1.cpu") : -1;
    while (!exists(release) && (counted_limit == 0 || counted < counted_limit)) {
        if (!alive()) {
            _exit(0);
        }
        /* <lifeline>.paused (see `Lifeline::pause`): stop burning, keep
         * recording scan lines. */
        struct stat paused;
        if (stat(paused_path, &paused) == 0) {
            usleep(1000);
        } else {
            for (int i = 0; i < 2000000; i++) {
                x = x * 6364136223846793005UL + 1442695040888963407UL;
            }
        }
        if (held_until >= 0 && own_cpu_ns() > held_until + 1000000L) {
            hold_scans(0);
            held_until = -1;
        }
        char buf[4096];
        ssize_t n = recv(fd, buf, sizeof buf, MSG_DONTWAIT);
        if (n > 0 && (fwrite(buf, 1, (size_t)n, observations) != (size_t)n || fflush(observations))) {
            _exit(78);
        }
        for (ssize_t i = 0; i < n; i++) {
            counted += line_start && buf[i] == 'c';
            line_start = buf[i] == '\n';
        }
    }
    if (held_until >= 0) {
        hold_scans(0);
    }
    fclose(observations);
    close(fd);
    return x;
}

/* Record lines without using CPU until a line arrives after <dir>/cycled. */
static int sleep_observe(const char *role) {
    char name[128];
    snprintf(name, sizeof name, "%s.pid", role);
    publish(name, (long)getpid());
    FILE *observations = NULL;
    int fd = observe_self(role, &observations);
    int counted = 0, line_start = 1;
    while (!exists("release")) {
        if (!alive()) {
            _exit(0);
        }
        struct pollfd wait = {fd, POLLIN, 0};
        if (poll(&wait, 1, 100) <= 0) {
            continue;
        }
        char buf[4096];
        ssize_t n = recv(fd, buf, sizeof buf, 0);
        if (n <= 0) {
            break;
        }
        if (fwrite(buf, 1, (size_t)n, observations) != (size_t)n || fflush(observations)) {
            _exit(78);
        }
        for (ssize_t i = 0; i < n; i++) {
            if (line_start && buf[i] == 'c' && counted++ == 0) {
                /* Flushed above: the counted line is on disk before this. */
                char marker[128];
                snprintf(marker, sizeof marker, "%s.counted", role);
                publish(marker, 1);
            }
            line_start = buf[i] == '\n';
        }
        if (buf[n - 1] == '\n' && exists("cycled")) {
            /* Cause of a nondeterministic CPU comparison: under load the
             * replacement could be scanned before it had used more CPU
             * than this life's last reading. Hold the next pass before
             * exiting; the replacement releases it (burn_until). */
            hold_scans(1);
            char cpu[128];
            snprintf(cpu, sizeof cpu, "%s.cpu", role);
            publish(cpu, own_cpu_ns());
            break;
        }
    }
    fclose(observations);
    close(fd);
    return 0;
}

#define WORKERS 16
/* PIDs left below the target after the cycle wraps. */
#define MARGIN 1500
/* PIDs left below the target while respawn-1 waits for its next scan line.
 * They cover other processes' allocations during that wait (about 125 PIDs
 * per second on the 2026-11-25 host) and are the only allocations left once
 * respawn-1 has exited, so the replacement normally starts before the next
 * scan. */
#define NEAR 300

struct shared {
    volatile int stop, hit;
};

/* Allocate PIDs in WORKERS processes until `done`: phase 0 stops MARGIN
 * below `target` after the allocator wrapped; phase 2 continues to NEAR
 * below it while `target` is still held; phase 1 gives `target` to a child
 * that execs `args`, or stops once a PID above it shows it was taken. */
/* vfork: the PID cycle needs ~100,000 allocations within one test, and its
 * children only call getpid and exec or _exit. */
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
static void allocate(struct shared *shared, pid_t target, int phase, char *const args[],
                     pid_t workers[WORKERS]) {
    pid_t low = target > MARGIN ? target - MARGIN : 1;
    pid_t near = target > NEAR ? target - NEAR : 1;
    shared->stop = 0;
    for (int w = 0; w < WORKERS; w++) {
        pid_t worker = fork();
        if (worker < 0) {
            _exit(70);
        }
        if (worker > 0) {
            workers[w] = worker;
            continue;
        }
        pid_t previous = 0;
        int wrapped = 0;
        unsigned long forks = 0;
        /* Phases 0 and 2 only advance the allocator: let the kernel reap
         * their exited children instead of a waitpid round trip per PID. */
        if (phase != 1) {
            signal(SIGCHLD, SIG_IGN);
        }
        while (!shared->stop) {
            if ((++forks & 255) == 0 && (!alive() || exists("release"))) {
                shared->stop = 1;
                _exit(0);
            }
            pid_t p = vfork();
            if (p == 0) {
                if (phase == 1 && getpid() == target) {
                    execv(args[0], args);
                    _exit(74);
                }
                _exit(0);
            }
            if (p < 0) {
                continue;
            }
            if (phase == 1 && p == target) {
                shared->hit = 1;
                shared->stop = 1;
                int status = 0;
                _exit(waitpid(p, &status, 0) == p && WIFEXITED(status) ? WEXITSTATUS(status) : 71);
            }
            if (phase == 1) {
                waitpid(p, NULL, 0);
            }
            wrapped |= p < previous;
            previous = p;
            /* Phase 2 stops only in [near, target): a PID above the held
             * target means the allocator passed it while phase 0's result
             * waited, so the workers go around once more. */
            if ((phase == 0 && wrapped && p >= low) || (phase == 2 && p >= near && p < target) ||
                (phase == 1 && p > target)) {
                shared->stop = 1;
            }
        }
        _exit(0);
    }
}
#pragma clang diagnostic pop

/* Attempts at the same-PID replacement. Another process on the host may
 * take the freed target PID, or advance the allocator past it, before the
 * workers reach it; the attempt then starts again with a new respawn-1. */
#define ATTEMPTS 3

static void unpublish(const char *name) {
    char p[1024];
    path(p, sizeof p, name);
    unlink(p);
}

static int respawn(const char *burner) {
    publish("respawner.pid", (long)getpid());
    struct shared *shared =
        mmap(NULL, sizeof *shared, PROT_READ | PROT_WRITE, MAP_SHARED | MAP_ANON, -1, 0);
    if (shared == MAP_FAILED) {
        return 70;
    }
    for (int attempt = 1;; attempt++) {
        shared->hit = 0;
        pid_t first = fork();
        if (first < 0) {
            return 70;
        }
        if (first == 0) {
            char *args[] = {(char *)burner, "sleep-observe", "respawn-1", dir, NULL};
            execv(burner, args);
            _exit(74);
        }
        pid_t workers[WORKERS];
        int status = 0;
        /* Cause of a nondeterministic untracked managed start: the cycle's 16
         * forking workers saturated the host while the test's managed command
         * prepared, so the CLI's fail-open preparation budget could expire and
         * the root ran untracked (TRACKING_UNCERTAIN). With <dir>/hold-cycle
         * present the cycle waits until the test removes it, which it does
         * once it observed the managed job RUNNING in the daemon's database:
         * an observed state, not host speed. */
        while (attempt == 1 && exists("hold-cycle") && !exists("release")) {
            if (!alive()) {
                _exit(0);
            }
            usleep(1000);
        }
        for (int phase = 0; phase <= 2 && !exists("release"); phase += 2) {
            /* Cause of a nondeterministic uncounted respawn-1: it exits at
             * its first scan line after `cycled`. With PID churn from other
             * processes the cycle could finish before the daemon's held
             * first pass, so respawn-1 saw only its first sighting. The
             * final approach starts only once respawn-1 itself recorded a
             * counted line: an observed state, not a race against host
             * speed. */
            while (phase == 2 && !exists("respawn-1.counted") && !exists("release")) {
                if (!alive()) {
                    _exit(0);
                }
                usleep(1000);
            }
            allocate(shared, first, phase, NULL, workers);
            for (int w = 0; w < WORKERS; w++) {
                waitpid(workers[w], NULL, 0);
            }
        }
        if (exists("release")) {
            int reaped = waitpid(first, &status, 0) == first && WIFEXITED(status) &&
                         WEXITSTATUS(status) == 0;
            publish("reuse", 0);
            return reaped ? 0 : 71;
        }
        publish("cycled", 1);
        if (waitpid(first, &status, 0) != first || !WIFEXITED(status) ||
            WEXITSTATUS(status) != 0) {
            return 71;
        }
        char *second[] = {(char *)burner, "burn", "respawn-2", dir, NULL};
        allocate(shared, first, 1, second, workers);
        /* Publish before the workers are waited for: the second life burns
         * until release. */
        /* Observed, never timed (this replaced a fixed 100 ms pause): the
         * worker that took the target sets `hit` before `stop`, but another
         * worker may set `stop` first when it saw a PID above the target, so
         * `stop` alone does not mean `hit` is final. Every worker either
         * exits without a hit or sets `hit` and then waits for respawn-2, so
         * `hit` is final once it is set or once every worker has exited. */
        int reaped[WORKERS] = {0};
        int statuses[WORKERS] = {0};
        int remaining = WORKERS;
        while (!shared->hit && remaining > 0) {
            if (!alive()) {
                _exit(0);
            }
            for (int w = 0; w < WORKERS; w++) {
                pid_t r = reaped[w] ? 0 : waitpid(workers[w], &statuses[w], WNOHANG);
                if (r == workers[w] || r < 0) {
                    reaped[w] = r < 0 ? -1 : 1;
                    remaining--;
                }
            }
            if (!shared->hit && remaining > 0) {
                usleep(1000);
            }
        }
        int hit = shared->hit;
        if (!hit) {
            hold_scans(0);
        }
        if (hit || attempt == ATTEMPTS) {
            publish("reuse", hit);
        }
        int failed = 0;
        for (int w = 0; w < WORKERS; w++) {
            if (!reaped[w]) {
                reaped[w] = waitpid(workers[w], &statuses[w], 0) == workers[w] ? 1 : -1;
            }
            failed |= reaped[w] < 0 || !WIFEXITED(statuses[w]) || WEXITSTATUS(statuses[w]) != 0;
        }
        if (failed || hit || attempt == ATTEMPTS) {
            return failed ? 71 : 0;
        }
        /* The new respawn-1 must not see the old attempt's files, and the
         * scans held for the missed replacement resume. */
        unpublish("cycled");
        unpublish("respawn-1.counted");
        unpublish("respawn-1.cpu");
        hold_scans(0);
    }
}

static int burn(const char *role, int counted_limit) {
    char name[128];
    snprintf(name, sizeof name, "%s.pid", role);
    publish(name, (long)getpid());
    (void)burn_until(role, counted_limit, "release");
    return 0;
}

static int run_and_wait(char *const args[]) {
    pid_t child = fork();
    if (child < 0) {
        return 70;
    }
    if (child == 0) {
        execv(args[0], args);
        _exit(74);
    }
    int status = 0;
    return waitpid(child, &status, 0) == child && WIFEXITED(status) ? WEXITSTATUS(status) : 71;
}

int main(int argc, char **argv) {
    join();
    if (argc == 2 && strcmp(argv[1], "build") == 0) {
        set_dir(getenv("ARC_ATTRIBUTION_DIR"));
        int detached = getenv("ARC_ATTRIBUTION_DETACH_CHILD") != NULL;
        publish("root.pid", (long)getpid());
        pid_t child = fork();
        if (child < 0) {
            return 70;
        }
        if (child == 0) {
            if (detached) {
                publish("child.pid", (long)getpid());
                (void)burn_until("child", 0, "child-release");
                _exit(0);
            }
            _exit(burn("child", 0));
        }
        (void)burn_until("root", 0, "release");
        if (detached) return 0;
        int status = 0;
        if (waitpid(child, &status, 0) != child || !WIFEXITED(status) || WEXITSTATUS(status) != 0) {
            return 71;
        }
        return 0;
    }
    if (argc >= 5 && strcmp(argv[1], "detach") == 0) {
        pid_t middle = fork();
        if (middle < 0) {
            return 70;
        }
        if (middle == 0) {
            if (setsid() < 0) {
                _exit(72);
            }
            pid_t detached = fork();
            if (detached == 0) {
                int null = open("/dev/null", O_RDWR);
                if (null < 0 || dup2(null, 0) < 0 || dup2(null, 1) < 0 || dup2(null, 2) < 0) {
                    _exit(73);
                }
                close(null);
                execv(argv[2], argv + 2);
                _exit(74);
            }
            _exit(detached < 0 ? 70 : 0);
        }
        int status = 0;
        if (waitpid(middle, &status, 0) != middle || !WIFEXITED(status)) {
            return 71;
        }
        return WEXITSTATUS(status);
    }
    if (argc == 4 && strcmp(argv[1], "agent") == 0) {
        set_dir(argv[2]);
        publish("agent.pid", (long)getpid());
        char *args[] = {argv[3], "burn", "agent-burner", argv[2], NULL};
        return run_and_wait(args);
    }
    if (argc == 4 && strcmp(argv[1], "respawn") == 0) {
        set_dir(argv[2]);
        return respawn(argv[3]);
    }
    if (argc == 4 && strcmp(argv[1], "sleep-observe") == 0) {
        set_dir(argv[3]);
        return sleep_observe(argv[2]);
    }
    if (argc == 4 && strcmp(argv[1], "burn") == 0) {
        set_dir(argv[3]);
        return burn(argv[2], 0);
    }
    return 64;
}
