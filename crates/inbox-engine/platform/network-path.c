// The app's network-path helper (Contents/Helpers/inbox-network-path, and a copy beside the
// app's executable). It sleeps in Network.framework and prints one line each time the default
// path's class changes, never interfaces or addresses:
//   offline      no usable path (Wi-Fi dropped, cable out, airplane mode)
//   constrained  Low Data Mode is on for this network (it may also be expensive)
//   metered      an expensive path: a phone's hotspot, cellular, some tethering
//   unmetered    anything else
// Constrained comes before metered: a path that is both pauses as much as either. The first
// line comes as soon as the monitor starts; then only changes, at once (NWPathMonitor wakes it).
// Exit as soon as the parent is gone, however it ended: clean quit, crash or SIGKILL. Two
// independent signals: end-of-file on stdin (the parent holds the pipe's write end; the kernel
// closes it when the parent dies) and a kqueue process-exit event on the parent's PID.
// The system's sleep, only once the parent writes "power" (it has other servers to tell): then
//   sleep        the Mac is about to sleep; held until the parent writes "go", 3 s at most
//   awake        it has woken
// Idle sleep is never refused.
#include <stdio.h>
#include <string.h>

/// The line for a path: whether it is satisfied, constrained and expensive.
static const char *path_class(int satisfied, int constrained, int expensive) {
    if (!satisfied) return "offline";
    if (constrained) return "constrained";
    if (expensive) return "metered";
    return "unmetered";
}

#ifdef PATH_SELF_TEST
// cc -DPATH_SELF_TEST network-path.c -o path-self-test && ./path-self-test
// The decision and the "changes only" rule, without a network.
int main(void) {
    struct { int s, c, e; const char *want; } cases[] = {
        {0, 0, 0, "offline"}, {0, 1, 1, "offline"},
        {1, 0, 0, "unmetered"}, {1, 0, 1, "metered"},
        {1, 1, 0, "constrained"}, {1, 1, 1, "constrained"},
    };
    int bad = 0;
    for (unsigned i = 0; i < sizeof cases / sizeof *cases; i++) {
        const char *got = path_class(cases[i].s, cases[i].c, cases[i].e);
        printf("satisfied=%d constrained=%d expensive=%d -> %s%s\n", cases[i].s, cases[i].c, cases[i].e, got, strcmp(got, cases[i].want) ? "  WRONG" : "");
        bad |= strcmp(got, cases[i].want) != 0;
    }
    // A run of updates as Wi-Fi drops, comes back, then a hotspot joins: only changes print.
    int run[][3] = {{1,0,0},{1,0,0},{0,0,0},{0,0,0},{1,0,0},{1,0,1},{1,0,1},{1,1,1}};
    const char *want[] = {"unmetered", "offline", "unmetered", "metered", "constrained"};
    const char *last = ""; unsigned n = 0;
    for (unsigned i = 0; i < sizeof run / sizeof *run; i++) {
        const char *v = path_class(run[i][0], run[i][1], run[i][2]);
        if (strcmp(last, v)) { bad |= n >= 5 || strcmp(v, want[n]); n++; last = v; }
    }
    bad |= n != 5;
    printf("%d updates -> %u lines: %s\n", (int)(sizeof run / sizeof *run), n, bad ? "WRONG" : "as expected");
    return bad;
}
#else
#include <Network/Network.h>
#include <IOKit/pwr_mgt/IOPMLib.h>
#include <IOKit/IOMessage.h>
#include <dispatch/dispatch.h>
#include <stdlib.h>
#include <unistd.h>
#include <signal.h>
static io_connect_t root_port=MACH_PORT_NULL;
static intptr_t pending;
static int holding;
static unsigned held;
static void allow(void) {
    if (holding) { holding=0; IOAllowPowerChange(root_port,pending); }
}
static void power(void *ref, io_service_t service, natural_t type, void *argument) {
    (void)ref; (void)service;
    if (type==kIOMessageCanSystemSleep) IOAllowPowerChange(root_port,(intptr_t)argument);
    else if (type==kIOMessageSystemWillSleep) {
        allow();
        pending=(intptr_t)argument; holding=1;
        unsigned mine=++held;
        puts("sleep"); fflush(stdout);
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,3*NSEC_PER_SEC),dispatch_get_main_queue(),^{ if (held==mine) allow(); });
    } else if (type==kIOMessageSystemHasPoweredOn) { puts("awake"); fflush(stdout); }
}
static void watch_power(dispatch_queue_t q) {
    if (root_port!=MACH_PORT_NULL) return;
    IONotificationPortRef port=NULL; io_object_t notifier;
    root_port=IORegisterForSystemPower(NULL,&port,power,&notifier);
    if (root_port!=MACH_PORT_NULL && port) IONotificationPortSetDispatchQueue(port,q);
}
int main(void) {
    pid_t parent=getppid();
    if (parent<=1) return 0;
    signal(SIGPIPE,SIG_DFL);
    dispatch_queue_t q=dispatch_get_main_queue();
    dispatch_source_t gone=dispatch_source_create(DISPATCH_SOURCE_TYPE_PROC,(uintptr_t)parent,DISPATCH_PROC_EXIT,q);
    dispatch_source_set_event_handler(gone, ^{ _exit(0); });
    dispatch_resume(gone);
    dispatch_source_t in=dispatch_source_create(DISPATCH_SOURCE_TYPE_READ,STDIN_FILENO,0,q);
    dispatch_source_set_event_handler(in, ^{
        char b[64];
        ssize_t n=read(STDIN_FILENO,b,sizeof b);
        if (n<=0) _exit(0);
        if (memchr(b,'p',(size_t)n)) watch_power(q);
        if (memchr(b,'g',(size_t)n)) allow();
    });
    dispatch_resume(in);
    // The parent may have ended before the watch began.
    if (getppid()!=parent) return 0;
    nw_path_monitor_t m=nw_path_monitor_create();
    nw_path_monitor_set_queue(m,q);
    nw_path_monitor_set_update_handler(m, ^(nw_path_t p) {
        static const char *last="";
        const char *v=path_class(nw_path_get_status(p)==nw_path_status_satisfied,nw_path_is_constrained(p),nw_path_is_expensive(p));
        if (strcmp(last,v)) { puts(v); fflush(stdout); last=v; }
    });
    nw_path_monitor_start(m);
    dispatch_main();
}
#endif
