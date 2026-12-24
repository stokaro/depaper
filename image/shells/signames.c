/* The names of the signals for dash, on Linux with musl. The source of dash makes
 * such a table with a program under the GPL, so it gets this one instead. The other
 * signals for programs have their number as the name. */
#include <signal.h>

const char *const signal_names[NSIG + 1] = {
    [0] = "EXIT",
    [SIGHUP] = "HUP", [SIGINT] = "INT", [SIGQUIT] = "QUIT", [SIGILL] = "ILL",
    [SIGTRAP] = "TRAP", [SIGABRT] = "ABRT", [SIGBUS] = "BUS",
    [SIGFPE] = "FPE", [SIGKILL] = "KILL", [SIGUSR1] = "USR1",
    [SIGSEGV] = "SEGV", [SIGUSR2] = "USR2", [SIGPIPE] = "PIPE",
    [SIGALRM] = "ALRM", [SIGTERM] = "TERM", [SIGSTKFLT] = "STKFLT",
    [SIGCHLD] = "CHLD", [SIGCONT] = "CONT", [SIGSTOP] = "STOP",
    [SIGTSTP] = "TSTP", [SIGTTIN] = "TTIN", [SIGTTOU] = "TTOU",
    [SIGURG] = "URG", [SIGXCPU] = "XCPU", [SIGXFSZ] = "XFSZ",
    [SIGVTALRM] = "VTALRM", [SIGPROF] = "PROF", [SIGWINCH] = "WINCH",
    [SIGIO] = "IO", [SIGPWR] = "PWR", [SIGSYS] = "SYS",
    [32] = "32", [33] = "33", [34] = "34", [35] = "RTMIN", [36] = "36",
    [37] = "37", [38] = "38", [39] = "39", [40] = "40", [41] = "41",
    [42] = "42", [43] = "43", [44] = "44", [45] = "45", [46] = "46",
    [47] = "47", [48] = "48", [49] = "49", [50] = "50", [51] = "51",
    [52] = "52", [53] = "53", [54] = "54", [55] = "55", [56] = "56",
    [57] = "57", [58] = "58", [59] = "59", [60] = "60", [61] = "61",
    [62] = "62", [63] = "63", [64] = "RTMAX",
    [NSIG] = 0,
};
